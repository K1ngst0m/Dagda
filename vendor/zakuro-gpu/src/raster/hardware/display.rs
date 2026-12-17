//! Coverage is a sibling of the render target. Only the display path
//! reads it. Neither the guest nor the texture cache sees its pixels.
use super::*;

#[derive(Default)]
pub(super) struct Display {
    pub(super) movie: Option<Compute>,
    pub(super) reduced: Option<Buffer>,
    pub(super) playing: bool,
    pub(super) composed: bool,
    // Match the image the LCD actually selects. A later transfer can be
    // in flight by then, even to another surface for the same screen.
    pub(super) movies: VecDeque<(vk::ImageView, u64, Buffer)>,
    pub(super) grid: Option<Compute>,
    pub(super) compose: Option<Compute>,
    // Image output with and without the material-aware display effects.
    pub(super) direct: [Option<Compute>; 2],
    pub(super) output: Option<Buffer>,
    pub(super) ui: Option<Buffer>,
    uploaded: Option<(u64, [u32; 2])>,
    reader: Option<u64>,
}

pub(super) enum MovieSource {
    Queued(usize),
    Immediate,
}

fn movie_bytes(w: u32, h: u32) -> u64 {
    (w * h + w.div_ceil(8) * h.div_ceil(8)) as u64 * 4
}

impl Hardware {
    pub(crate) fn compose_transfers(&mut self) {
        self.display.composed = true;
    }

    pub(crate) fn movie_playback(&mut self, active: bool) {
        self.display.playing = active;
    }

    // A point-enlarged video contains identical RGBA texels in each
    // scale-by-scale square. Send one pixel per square plus a flag per
    // workgroup. On any discrepancy the caller reads the original instead.
    pub(super) fn queue_movie(&mut self, view: vk::ImageView) -> Result<(), String> {
        let (w, h) = (400, 240);
        if self.display.movies.len() < 3 {
            let buf = self.buffer(movie_bytes(w, h), vk::BufferUsageFlags::STORAGE_BUFFER, true)?;
            self.display.movies.push_back((view, self.batch, buf));
        } else {
            // record_movie orders writes behind earlier transfers. The host
            // can only borrow a completed buffer until the next GPU call.
            self.display.movies.rotate_left(1);
            let entry = self.display.movies.back_mut().unwrap();
            entry.0 = view;
            entry.1 = self.batch;
        }
        let dst = self.display.movies.back().unwrap().2.buffer;
        if let Err(err) = self.record_movie(view, vk::Offset3D::default(), w, h, dst) {
            self.display.movies.back_mut().unwrap().0 = vk::ImageView::null();
            return Err(err);
        }
        Ok(())
    }

    fn record_movie(&mut self, view: vk::ImageView, start: vk::Offset3D, w: u32, h: u32, output: vk::Buffer) -> Result<(), String> {
        let (gx, gy) = (w.div_ceil(8), h.div_ceil(8));
        let bytes = movie_bytes(w, h);
        if self.display.movie.is_none() {
            let bindings = [vk::DescriptorType::STORAGE_IMAGE, vk::DescriptorType::STORAGE_BUFFER];
            self.display.movie = Some(self.compute(include_bytes!("../../../shaders/movie.comp.spv"), &bindings, 20)?);
        }
        self.begin()?;
        self.end_rendering();
        self.unfenced = true;
        self.barrier();
        let movie = self.display.movie.as_ref().unwrap();
        let src = [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::GENERAL)];
        let dst = [vk::DescriptorBufferInfo::default().buffer(output).range(bytes)];
        let writes = [
            vk::WriteDescriptorSet::default().dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_IMAGE).image_info(&src),
            vk::WriteDescriptorSet::default().dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&dst),
        ];
        let args = [start.x, start.y, w as i32, h as i32, self.scale as i32];
        let constants = args.map(i32::to_le_bytes);
        let host = [vk::MemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .src_access_mask(vk::AccessFlags2::SHADER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::HOST)
            .dst_access_mask(vk::AccessFlags2::HOST_READ)];
        // The crop was checked against the upright surface. Each invocation
        // owns one output pixel and only lane zero writes its group's flag.
        unsafe {
            let bind = vk::PipelineBindPoint::COMPUTE;
            self.device.cmd_bind_pipeline(self.commands, bind, movie.pipeline);
            self.push.cmd_push_descriptor_set(self.commands, bind, movie.layout, 0, &writes);
            self.device.cmd_push_constants(self.commands, movie.layout, vk::ShaderStageFlags::COMPUTE, 0, constants.as_flattened());
            self.device.cmd_dispatch(self.commands, gx, gy, 1);
            self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().memory_barriers(&host));
        }
        Ok(())
    }

    // Return a buffer index only if no subpixel information would be lost.
    // A miss, a different crop or a twin uses the original synchronous path.
    pub(super) fn compact_movie(
        &mut self, view: vk::ImageView, batch: u64, start: vk::Offset3D, w: u32, h: u32,
    ) -> Result<Option<MovieSource>, String> {
        let slot = self.display.movies.iter().rposition(|(image, submitted, _)| {
            *image == view && *submitted == batch && start.x == 0 && start.y == 0 && w == 400 && h == 240
        });
        log::trace!(target: "zakuro_gpu::movie", "view={view:?} batch={batch} queued={} scale={} size={w}x{h} offset={},{}", slot.is_some(), self.scale, start.x, start.y);
        let (out, index) = if let Some(i) = slot {
            self.wait_for(batch)?;
            (&self.display.movies[i].2, MovieSource::Queued(i))
        } else {
            let bytes = movie_bytes(w, h);
            if self.display.reduced.as_ref().is_none_or(|b| b.size < bytes) {
                let output = self.buffer(bytes, vk::BufferUsageFlags::STORAGE_BUFFER, true)?;
                if let Some(old) = self.display.reduced.replace(output) {
                    self.destroy_buffer(&old);
                }
            }
            let dst = self.display.reduced.as_ref().unwrap().buffer;
            self.record_movie(view, start, w, h, dst)?;
            self.submit()?;
            self.wait()?;
            (self.display.reduced.as_ref().unwrap(), MovieSource::Immediate)
        };
        let (gx, gy) = (w.div_ceil(8), h.div_ceil(8));
        // Both waits cover the dispatch and the host-read barrier.
        unsafe {
            if out.incoherent {
                let range = [vk::MappedMemoryRange::default().memory(out.memory).offset(0).size(vk::WHOLE_SIZE)];
                self.device.invalidate_mapped_memory_ranges(&range).map_err(vk_error("invalidate movie"))?;
            }
            let flags = std::slice::from_raw_parts(out.mapped.add((w * h * 4) as usize), (gx * gy * 4) as usize);
            Ok(flags.iter().all(|&f| f == 0).then_some(index))
        }
    }

    // Both upright_pixels and display wait for their copy to finish. Their
    // results are owned or tied to an exclusive borrow of this device.
    pub(super) fn reserve_output(&mut self, bytes: u64) -> Result<(), String> {
        if self.display.output.as_ref().is_none_or(|b| b.size < bytes) {
            let next = self.buffer(bytes, vk::BufferUsageFlags::TRANSFER_DST, true)?;
            if let Some(old) = self.display.output.replace(next) {
                self.destroy_buffer(&old);
            }
        }
        Ok(())
    }

    pub(crate) fn set_layers(&mut self, active: bool) {
        self.end_rendering();
        self.layered = active;
        self.set = Set::default();
    }
    pub(crate) fn enable_anisotropy(&mut self) {
        self.af = self.af_limit;
        log::info!("3D anisotropy {}x", self.af);
    }
    pub(super) fn ensure_layer(&mut self, index: usize, sample: usize) -> Result<(), String> {
        if self.surfaces[index].layers[sample].is_some() {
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
        self.surfaces[index].layers[sample] = Some(image);
        // A newly cleared layer can be copied into a partner before any draw.
        self.unfenced = true;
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
        self.extra_ready = None;
        let next = self.show_extra.take();
        let second = self.second.take();
        let grid_needed = params.style != 0 && params.mask != 0;
        let filtered = grid_needed || (params.mask != 0 && (params.gain != 1. || params.sharpness > 0.));
        if filtered && !self.layered {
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
                    && (!filtered || s.layers[0].is_some())
                    && (self.direct || s.screen.as_ref().is_some_and(|c| c.batch == screen.batch && c.current))
            })?;
            Some((screen, i))
        };
        let Some((screen, index)) = previous.and_then(find).or_else(|| find(current)) else { return Ok(None) };
        let target = &self.surfaces[index];
        let twin = between && target.twinned && (target.pending_screen == Some((screen.batch, true))
            || target.twin_upright.as_ref().is_some_and(|u| u.batch == screen.batch));
        // A second sample may replace the endpoint only after its
        // matching first sample was shown. Never carry it over a cut.
        let pair = target.extra_batch.filter(|&(batch, _)| batch == screen.batch && target.twinned);
        let follow = next == Some(screen.batch) || (!between && second == Some(screen.batch));
        let sample = if follow && pair.is_some() { 2 } else { usize::from(twin) };
        let source = if sample == 2 {
            target.extra.as_ref().unwrap().view
        } else {
            self.surface_view(index, twin)
        };
        // Both bindings are read-only rgba8. With the filter off the shader
        // ignores the role value, so no coverage attachment or grid is needed.
        let tag = if filtered {
            let Some(layer) = self.surfaces[index].layers[sample].as_ref() else { return Ok(None) };
            layer.view
        } else {
            source
        };
        let [w, h] = params.size;
        let [cw, ch] = params.canvas;
        let bytes = u64::from(w) * u64::from(h) * 4;
        let ui_bytes = (params.pixels.len() as u64).max(4);
        if !filtered && (bytes > 128 << 20 || ui_bytes > 128 << 20) {
            return Ok(None);
        }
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
        if let Some((batch, third)) = pair.filter(|_| sample == 1) {
            if third {
                self.extra_ready = Some(batch);
            } else {
                self.second = Some(batch);
            }
        }
        use vk::DescriptorType as D;
        let target = params.target.as_ref().filter(|t| std::ptr::eq(t.device, &*self._shared) && t.size == [w, h]);
        let direct = target.and_then(|t| t.storage.map(|view| (t.image, view)));
        let out_type = if direct.is_some() { D::STORAGE_IMAGE } else { D::STORAGE_BUFFER };
        let bindings = [D::STORAGE_IMAGE, D::STORAGE_IMAGE, D::STORAGE_BUFFER, D::STORAGE_BUFFER, out_type];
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
            params.sharpness.to_bits(),
            params.column_gap[0].to_bits(),
            params.column_gap[1].to_bits(),
        ];
        let constants = args.map(u32::to_ne_bytes);
        let constant_bytes = std::mem::size_of_val(&constants) as u32;
        if grid_needed && self.display.grid.is_none() {
            // The grid stage has no output image. Keep its layout independent
            // of the final pass so readback and direct frames can alternate.
            self.display.grid = Some(self.compute(include_bytes!("../../../shaders/grid.comp.spv"), &bindings[..4], constant_bytes)?);
        }
        if direct.is_some() {
            if self.display.direct[filtered as usize].is_none() {
                let code: &[u8] = if filtered {
                    include_bytes!("../../../shaders/effects.comp.spv")
                } else {
                    include_bytes!("../../../shaders/direct.comp.spv")
                };
                self.display.direct[filtered as usize] = Some(self.compute(code, &bindings, constant_bytes)?);
            }
        } else if self.display.compose.is_none() {
            self.display.compose = Some(self.compute(include_bytes!("../../../shaders/display.comp.spv"), &bindings, constant_bytes)?);
        }
        // The preceding display submission is complete before these mapped
        // buffers are reused. No per-frame Vulkan allocation or guest write.
        if target.is_none() {
            self.reserve_output(bytes)?;
        }
        // A queued display reads the coherent overlay until its own fence
        // signals. The host is free to simulate and paint the next frame in
        // the meantime. Reusing the same bytes needs no host wait.
        if self.display.uploaded != Some((params.revision, params.canvas)) {
            if let Some(reader) = self.display.reader {
                self.wait_for(reader)?;
                self.display.reader = None;
            }
        }
        if self.display.ui.as_ref().is_none_or(|b| b.size < ui_bytes) {
            let next = self.buffer(ui_bytes, vk::BufferUsageFlags::STORAGE_BUFFER, false)?;
            if let Some(old) = self.display.ui.replace(next) {
                self.destroy_buffer(&old);
            }
            self.display.uploaded = None;
        }
        let grid_size = 400 * 240 * 16 * 2;
        // Scatter writes from 8x8 workgroups stay in VRAM. A single linear
        // DMA transfer to cached host memory is substantially cheaper on PCIe.
        let scratch = self.samples(if direct.is_some() { grid_size } else { grid_size + bytes })?;
        self.begin()?;
        self.end_rendering();
        self.barrier();
        self.mark(Work::Capture, false);
        let ui = self.display.ui.as_ref().unwrap();
        let images = [source, tag].map(|v| [vk::DescriptorImageInfo::default().image_view(v).image_layout(vk::ImageLayout::GENERAL)]);
        let mut buffers = [(scratch, grid_size), (ui.buffer, ui_bytes), (scratch, bytes)]
            .map(|(b, n)| [vk::DescriptorBufferInfo::default().buffer(b).range(n)]);
        buffers[2][0].offset = grid_size;
        let storage = direct.map(|(_, view)| [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::GENERAL)]);
        let writes: [_; 5] = std::array::from_fn(|i| {
            let write = vk::WriteDescriptorSet::default().dst_binding(i as u32).descriptor_type(bindings[i]);
            if i < 2 {
                write.image_info(&images[i])
            } else if let Some(dst) = storage.as_ref().filter(|_| i == 4) {
                write.image_info(dst)
            } else {
                write.buffer_info(&buffers[i - 2])
            }
        });
        // The upload is coherent. Both compute stages use the same descriptor
        // types, with the grid made visible before it is sampled.
        unsafe {
            let revision = (params.revision, params.canvas);
            if self.display.uploaded != Some(revision) {
                let previous = (params.revision.wrapping_sub(1), params.canvas);
                let patches = params.damage.filter(|rects| {
                    self.display.uploaded == Some(previous)
                        && rects.iter().all(|&[l, t, r, b]| l < r && t < b && r <= cw && b <= ch)
                });
                if let Some(patches) = patches {
                    for &[l, t, r, b] in patches {
                        for row in t..b {
                            let start = ((row * cw + l) * 4) as usize;
                            std::ptr::copy_nonoverlapping(params.pixels.as_ptr().add(start), ui.mapped.add(start), ((r-l)*4) as usize);
                        }
                    }
                } else {
                    std::ptr::copy_nonoverlapping(params.pixels.as_ptr(), ui.mapped, params.pixels.len());
                }
                self.display.uploaded = Some(revision);
            }
            self.unfenced = true;
            let grid = self.display.grid.as_ref().filter(|_| grid_needed).map(|pass| (pass, 400, 240, &writes[..4]));
            let storage_barrier = direct.map(|(image, _)| {
                let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
                vk::ImageMemoryBarrier2::default().image(image).subresource_range(range)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            });
            let read_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
            let compose = if let Some(image) = storage_barrier {
                // SDL samples the same image on the same queue. No temporary
                // RGBA output buffer or full viewport transfer is required.
                let to_write = [image.old_layout(read_layout).new_layout(vk::ImageLayout::GENERAL)
                    .src_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER | vk::PipelineStageFlags2::TRANSFER)
                    .src_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ | vk::AccessFlags2::TRANSFER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER).dst_access_mask(vk::AccessFlags2::SHADER_WRITE)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().image_memory_barriers(&to_write));
                (self.display.direct[filtered as usize].as_ref().unwrap(), w, h, &writes[..])
            } else {
                (self.display.compose.as_ref().unwrap(), w, h, &writes[..])
            };
            for (pass, x, y, descriptors) in grid.into_iter().chain([compose]) {
                let compute = vk::PipelineBindPoint::COMPUTE;
                self.device.cmd_bind_pipeline(self.commands, compute, pass.pipeline);
                self.push.cmd_push_descriptor_set(self.commands, compute, pass.layout, 0, descriptors);
                self.device.cmd_push_constants(self.commands, pass.layout, vk::ShaderStageFlags::COMPUTE, 0, constants.as_flattened());
                self.device.cmd_dispatch(self.commands, x.div_ceil(8), y.div_ceil(8), 1);
                let barrier = [vk::MemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                    .src_access_mask(vk::AccessFlags2::SHADER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER | vk::PipelineStageFlags2::TRANSFER)
                    .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::TRANSFER_READ)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().memory_barriers(&barrier));
            }
            if let Some(image) = storage_barrier {
                let to_sample = [image.old_layout(vk::ImageLayout::GENERAL).new_layout(read_layout)
                    .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER).src_access_mask(vk::AccessFlags2::SHADER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER).dst_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().image_memory_barriers(&to_sample));
            } else if let Some(target) = target {
                // SDL samples this exact image on the same queue. Order
                // against its previous draw and return it in its original
                // layout. The scratch buffer never leaves device memory.
                let color = vk::ImageAspectFlags::COLOR;
                let range = vk::ImageSubresourceRange::default().aspect_mask(color).level_count(1).layer_count(1);
                let read = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
                let write = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
                let image = vk::ImageMemoryBarrier2::default().image(target.image).subresource_range(range)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
                let to_copy = [image.old_layout(read).new_layout(write)
                    .src_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER).src_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ)
                    .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER).dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().image_memory_barriers(&to_copy));
                let copy = [vk::BufferImageCopy::default().buffer_offset(grid_size)
                    .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(color).layer_count(1))
                    .image_extent(vk::Extent3D { width: w, height: h, depth: 1 })];
                self.device.cmd_copy_buffer_to_image(self.commands, scratch, target.image, write, &copy);
                let to_sample = [image.old_layout(write).new_layout(read)
                    .src_stage_mask(vk::PipelineStageFlags2::TRANSFER).src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER).dst_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().image_memory_barriers(&to_sample));
            } else {
                let output = self.display.output.as_ref().unwrap();
                let copy = [vk::BufferCopy::default().src_offset(grid_size).size(bytes)];
                self.device.cmd_copy_buffer(self.commands, scratch, output.buffer, &copy);
                let host = [vk::MemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                    .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::HOST)
                    .dst_access_mask(vk::AccessFlags2::HOST_READ)];
                self.device.cmd_pipeline_barrier2(self.commands, &vk::DependencyInfo::default().memory_barriers(&host));
            }
        }
        let reader = self.batch;
        self.submit()?;
        if target.is_some_and(|t| t.queued) {
            // The transfer-to-sampler barrier above also orders the draw in
            // SDL's following submission. No round trip through the CPU.
            self.display.reader = Some(reader);
            return Ok(Some(&[]));
        }
        self.wait()?;
        self.display.reader = None;
        if target.is_some() {
            return Ok(Some(&[]));
        }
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
