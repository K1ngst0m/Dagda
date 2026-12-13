//! Coverage is a sibling of the render target. Only the display path
//! reads it. Neither the guest nor the texture cache sees its pixels.
use super::*;

#[derive(Default)]
pub(super) struct Display {
    pub(super) grid: Option<Compute>,
    pub(super) compose: Option<Compute>,
    pub(super) output: Option<Buffer>,
    pub(super) ui: Option<Buffer>,
    uploaded: Option<(u64, [u32; 2])>,
}

impl Hardware {
    pub(crate) fn set_layers(&mut self, active: bool) {
        self.end_rendering();
        self.layered = active;
        self.set = Set::default();
    }
    pub(crate) fn enable_anisotropy(&mut self) {
        self.af = self.af_limit;
        log::info!("3D anisotropy {}x", self.af);
    }
    pub(super) fn ensure_layer(&mut self, index: usize, twin: bool) -> Result<(), String> {
        if self.surfaces[index].layers[twin as usize].is_some() {
            return Ok(());
        }
        self.end_rendering();
        let surface = &self.surfaces[index];
        let (_, usage, aspect) = surface_image(surface.kind, self.depth_format);
        let image = self.image(surface.width * self.scale, surface.height * self.scale, COLOR_FORMAT, usage, aspect)?;
        let range = vk::ImageSubresourceRange::default().aspect_mask(aspect).level_count(1).layer_count(1);
        // The image was just transitioned to GENERAL by image().
        unsafe {
            self.device.cmd_clear_color_image(
                self.commands,
                image.image,
                vk::ImageLayout::GENERAL,
                &vk::ClearColorValue { float32: [1., 0., 0., 1.] },
                &[range],
            );
        }
        self.surfaces[index].layers[twin as usize] = Some(image);
        self.uploads = true;
        Ok(())
    }

    pub(crate) fn display(
        &mut self,
        current: ScreenRef,
        previous: Option<ScreenRef>,
        between: bool,
        params: &crate::DisplayParams<'_>,
    ) -> Result<Option<&[u8]>, String> {
        if !self.layered {
            return Ok(None);
        }
        // A newer transfer may already have reused the previous buffer.
        let find = |screen: ScreenRef| {
            if (screen.rows.1, screen.columns) != (400, 240) {
                return None;
            }
            let i = self.surfaces.iter().position(|s| {
                s.addr == screen.addr
                    && (s.width, s.height) == screen.size
                    && s.kind == Kind::Color(screen.format)
                    && !s.tiled
                    && s.layers[0].is_some()
                    && (self.direct || s.screen.as_ref().is_some_and(|c| c.batch == screen.batch && c.current))
            })?;
            Some((screen, i))
        };
        let Some((screen, index)) = previous.and_then(find).or_else(|| find(current)) else { return Ok(None) };
        let twin =
            between && self.surfaces[index].twinned && self.surfaces[index].twin_upright.as_ref().is_some_and(|u| u.batch == screen.batch);
        let source = self.surface_view(index, twin);
        let Some(tag) = self.surfaces[index].layers[twin as usize].as_ref().map(|i| i.view) else { return Ok(None) };
        let [w, h] = params.size;
        let [cw, ch] = params.canvas;
        let bytes = u64::from(w) * u64::from(h) * 4;
        let ui_bytes = (params.pixels.len() as u64).max(4);
        if w == 0
            || h == 0
            || w > 16384
            || h > 16384
            || cw > 16384
            || ch > 16384
            || u64::from(cw) * u64::from(ch) * 4 != params.pixels.len() as u64
            || bytes > 128 << 20
            || ui_bytes > 128 << 20
        {
            return Err("invalid display size".into());
        }
        use vk::DescriptorType as D;
        let bindings = [D::STORAGE_IMAGE, D::STORAGE_IMAGE, D::STORAGE_BUFFER, D::STORAGE_BUFFER, D::STORAGE_BUFFER];
        let args = [
            w,
            h,
            screen.columns * self.scale - 1,
            (screen.size.1 - screen.rows.0) * self.scale - 1,
            self.scale,
            params.style,
            params.mask,
            params.gain.to_bits(),
            cw,
            ch,
            params.offset[0].to_bits(),
            params.offset[1].to_bits(),
            params.gap.to_bits(),
            params.opacity.to_bits(),
        ];
        let constants = args.map(u32::to_ne_bytes);
        if self.display.grid.is_none() {
            self.display.grid = Some(self.compute(include_bytes!("../../../shaders/grid.comp.spv"), &bindings, 56)?);
        }
        if self.display.compose.is_none() {
            self.display.compose = Some(self.compute(include_bytes!("../../../shaders/display.comp.spv"), &bindings, 56)?);
        }
        // The preceding display submission is complete before these mapped
        // buffers are reused. No per-frame Vulkan allocation or guest write.
        for (size, read) in [(bytes, true), (ui_bytes, false)] {
            let slot = if read { &self.display.output } else { &self.display.ui };
            if slot.as_ref().is_none_or(|b| b.size < size) {
                let usage = if read { vk::BufferUsageFlags::TRANSFER_DST } else { vk::BufferUsageFlags::STORAGE_BUFFER };
                let next = self.buffer(size, usage, read)?;
                let slot = if read { &mut self.display.output } else { &mut self.display.ui };
                if let Some(old) = slot.replace(next) {
                    self.destroy_buffer(&old);
                }
            }
        }
        let grid_size = 400 * 240 * 16 * 2;
        // Scatter writes from 8x8 workgroups stay in VRAM. A single linear
        // DMA transfer to cached host memory is substantially cheaper on PCIe.
        let scratch = self.samples(grid_size + bytes)?;
        self.begin()?;
        self.end_rendering();
        self.barrier();
        self.mark(Work::Capture, false);
        let output = self.display.output.as_ref().unwrap();
        let ui = self.display.ui.as_ref().unwrap();
        let images = [source, tag].map(|v| [vk::DescriptorImageInfo::default().image_view(v).image_layout(vk::ImageLayout::GENERAL)]);
        let mut buffers = [(scratch, grid_size), (ui.buffer, ui_bytes), (scratch, bytes)]
            .map(|(b, n)| [vk::DescriptorBufferInfo::default().buffer(b).range(n)]);
        buffers[2][0].offset = grid_size;
        let writes: [_; 5] = std::array::from_fn(|i| {
            let write = vk::WriteDescriptorSet::default().dst_binding(i as u32).descriptor_type(bindings[i]);
            if i < 2 {
                write.image_info(&images[i])
            } else {
                write.buffer_info(&buffers[i - 2])
            }
        });
        // The upload is coherent. Both compute stages use the same descriptor
        // types, with the grid made visible before it is sampled.
        unsafe {
            let revision = (params.revision, params.canvas);
            if self.display.uploaded != Some(revision) {
                std::ptr::copy_nonoverlapping(params.pixels.as_ptr(), ui.mapped, params.pixels.len());
                self.display.uploaded = Some(revision);
            }
            self.unfenced = true;
            for (pass, x, y) in [(self.display.grid.as_ref().unwrap(), 400, 240), (self.display.compose.as_ref().unwrap(), w, h)] {
                let compute = vk::PipelineBindPoint::COMPUTE;
                self.device.cmd_bind_pipeline(self.commands, compute, pass.pipeline);
                self.push.cmd_push_descriptor_set(self.commands, compute, pass.layout, 0, &writes);
                self.device.cmd_push_constants(self.commands, pass.layout, vk::ShaderStageFlags::COMPUTE, 0, constants.as_flattened());
                self.device.cmd_dispatch(self.commands, x.div_ceil(8), y.div_ceil(8), 1);
                let barrier = [vk::MemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                    .src_access_mask(vk::AccessFlags2::SHADER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER | vk::PipelineStageFlags2::TRANSFER)
                    .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::TRANSFER_READ)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().memory_barriers(&barrier));
            }
            let copy = [vk::BufferCopy::default().src_offset(grid_size).size(bytes)];
            self.device.cmd_copy_buffer(self.commands, scratch, output.buffer, &copy);
            let host = [vk::MemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::HOST)
                .dst_access_mask(vk::AccessFlags2::HOST_READ)];
            self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().memory_barriers(&host));
        }
        self.submit()?;
        self.wait()?;
        let out = self.display.output.as_ref().unwrap();
        // Wait above covers the dispatch and host-read barrier.
        unsafe {
            if out.incoherent {
                let range = [vk::MappedMemoryRange::default().memory(out.memory).size(vk::WHOLE_SIZE)];
                self.device.invalidate_mapped_memory_ranges(&range).map_err(vk_error("display readback"))?;
            }
            // The borrow of the device prevents a second dispatch or resize until
            // the caller has presented this frame. No extra 32 MiB copy at 4K.
            Ok(Some(std::slice::from_raw_parts(out.mapped, bytes as usize)))
        }
    }
}
