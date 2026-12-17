//! Some drivers cannot blit depth-stencil images. Transfer only native
//! samples over the host bus and do exact integer replication/selection
//! between the two Vulkan buffer copies.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct DepthPass {
    scratch: vk::Buffer,
    width: u32,
    height: u32,
    scale: u32,
    tail: u64,
}

impl DepthPass {
    pub(super) fn scratch(self) -> vk::Buffer {
        self.scratch
    }
}

impl Hardware {
    pub(super) fn prepare_depth_scaling(&mut self) {
        if self.depth_blits || self.scale < 2 || self.depth_scale.is_some() {
            return;
        }
        let bindings = [vk::DescriptorType::STORAGE_BUFFER; 2];
        let shader = include_bytes!("../../../shaders/depth_scale.comp.spv");
        let Ok(compute) = self.compute(shader, &bindings, 24) else {
            return;
        };
        self.depth_scale = Some(compute);
        // The display and depth-sampling paths use this same scratch
        // buffer at different times. Cover the common padded 3DS target.
        // A smaller buffer or an oversized transfer keeps the CPU path.
        if self.samples.is_none() {
            let n = u64::from(self.scale);
            // A square off-screen depth target otherwise has to be
            // expanded on the CPU on first use. Stay within the same
            // descriptor limit as depth_pass on high scaling factors.
            let rows = if 512 * 512 * 5 * n * n <= 128 << 20 { 512 } else { 256 };
            let size = 512 * rows * 5 * (n * n + 1);
            if let Err(error) = self.samples(size) {
                log::warn!("could not reserve depth scaling storage: {error}");
            }
        }
    }

    pub(super) fn depth_pass(&self, s: &Surface) -> Option<DepthPass> {
        if self.depth_scale.is_none()
            || self.scale < 2
            || s.native.is_some()
            || !matches!(s.kind, Kind::Depth(_))
            || s.width % 4 != 0
            || s.width == 0
            || s.height == 0
        {
            return None;
        }
        let samples = self.samples.as_ref()?;
        let bytes = 5 * u64::from(s.width) * u64::from(s.height);
        let expanded = bytes * u64::from(self.scale).pow(2);
        let tail = expanded.next_multiple_of(self.storage_alignment);
        if tail + bytes > samples.size || expanded > 128 << 20 {
            return None;
        }
        Some(DepthPass {
            scratch: samples.buffer,
            width: s.width,
            height: s.height,
            scale: self.scale,
            tail,
        })
    }

    pub(super) fn expand_depth(&mut self, pass: DepthPass, offset: u64) {
        self.dispatch_depth(pass, false, self.ring.buffer, offset);
    }

    pub(super) fn reduce_depth(&mut self, pass: DepthPass, target: vk::Buffer, offset: u64) {
        self.dispatch_depth(pass, true, pass.scratch, 0);
        let size = u64::from(pass.width) * u64::from(pass.height) * 5;
        let copy = [vk::BufferCopy::default()
            .src_offset(pass.tail)
            .dst_offset(offset)
            .size(size)];
        // The reduced output fits the scratch tail and the caller reserved
        // the native range in the readback buffer.
        unsafe {
            self.device
                .cmd_copy_buffer(self.commands, pass.scratch, target, &copy);
        }
        self.unfenced = true;
        self.barrier();
    }

    fn dispatch_depth(&mut self, pass: DepthPass, reduce: bool, input: vk::Buffer, offset: u64) {
        self.barrier();
        let compute = self.depth_scale.as_ref().unwrap();
        let (w, h, n) = (pass.width, pass.height, pass.scale);
        let (src, dst) = if reduce {
            ([w * n, h * n], [w, h])
        } else {
            ([w, h], [w * n, h * n])
        };
        let bytes = |[x, y]: [u32; 2]| 5 * u64::from(x) * u64::from(y);
        let input = [vk::DescriptorBufferInfo::default()
            .buffer(input)
            .offset(offset)
            .range(bytes(src))];
        let output = [vk::DescriptorBufferInfo::default()
            .buffer(pass.scratch)
            .offset(if reduce { pass.tail } else { 0 })
            .range(bytes(dst))];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&input),
            vk::WriteDescriptorSet::default()
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&output),
        ];
        let constants = [src[0], src[1], dst[0], dst[1], n, reduce as u32].map(u32::to_ne_bytes);
        // Each invocation writes one aligned stencil word and the four
        // associated depth words. Both descriptor ranges are disjoint.
        unsafe {
            self.device.cmd_bind_pipeline(
                self.commands,
                vk::PipelineBindPoint::COMPUTE,
                compute.pipeline,
            );
            self.push.cmd_push_descriptor_set(
                self.commands,
                vk::PipelineBindPoint::COMPUTE,
                compute.layout,
                0,
                &writes,
            );
            self.device.cmd_push_constants(
                self.commands,
                compute.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                constants.as_flattened(),
            );
            self.device
                .cmd_dispatch(self.commands, dst[0].div_ceil(32), dst[1].div_ceil(8), 1);
        }
        self.unfenced = true;
        self.barrier();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transfer(gpu: &mut Hardware, pass: DepthPass, input: &[u8], reduce: bool) -> Vec<u8> {
        let count = u64::from(pass.width) * u64::from(pass.height);
        let size = count
            * 5
            * if reduce {
                1
            } else {
                u64::from(pass.scale).pow(2)
            };
        let dst = gpu
            .buffer(size, vk::BufferUsageFlags::TRANSFER_DST, true)
            .unwrap();
        gpu.begin().unwrap();
        let offset = gpu
            .stage(input.len() as u64, gpu.storage_alignment)
            .unwrap();
        gpu.ring(offset, input.len() as u64).copy_from_slice(input);
        if reduce {
            let copy = [vk::BufferCopy::default()
                .src_offset(offset)
                .size(input.len() as u64)];
            unsafe {
                gpu.device
                    .cmd_copy_buffer(gpu.commands, gpu.ring.buffer, pass.scratch, &copy);
            }
            gpu.unfenced = true;
            gpu.reduce_depth(pass, dst.buffer, 0);
        } else {
            gpu.expand_depth(pass, offset);
            let copy = [vk::BufferCopy::default().size(size)];
            unsafe {
                gpu.device
                    .cmd_copy_buffer(gpu.commands, pass.scratch, dst.buffer, &copy);
            }
            gpu.unfenced = true;
        }
        gpu.barrier();
        gpu.submit().unwrap();
        gpu.wait().unwrap();
        // SAFETY: the copy into this host-visible buffer is complete.
        let result = unsafe {
            if dst.incoherent {
                let range = [vk::MappedMemoryRange::default()
                    .memory(dst.memory)
                    .size(vk::WHOLE_SIZE)];
                gpu.device.invalidate_mapped_memory_ranges(&range).unwrap();
            }
            std::slice::from_raw_parts(dst.mapped, size as usize).to_vec()
        };
        gpu.destroy_buffer(&dst);
        result
    }

    #[test]
    fn depth_planes_preserve_every_bit_and_select_the_centre_sample() {
        let Ok(mut gpu) = Hardware::new() else { return };
        gpu.depth_blits = false;
        let (width, height) = (68u32, 15u32);
        let mut seed = 0x1234abcd_u32;
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        };
        for scale in 2..=8 {
            gpu.set_scale(scale);
            if gpu.scale() != scale {
                continue;
            }
            let count = width * height;
            let bytes = 5 * u64::from(count) * u64::from(scale).pow(2);
            let pass = DepthPass {
                scratch: gpu.samples.as_ref().unwrap().buffer,
                width,
                height,
                scale,
                tail: bytes.next_multiple_of(gpu.storage_alignment),
            };
            let values: Vec<_> = (0..count).map(|_| random() & 0xff_ffff).collect();
            let stencil: Vec<_> = (0..count).map(|_| (random() >> 24) as u8).collect();
            for floats in [false, true] {
                let mut native = vec![0; count as usize * 5];
                let mut expanded = vec![0; bytes as usize];
                stage_depth(&mut native, &values, &stencil, width as usize, 1, floats);
                stage_depth(
                    &mut expanded,
                    &values,
                    &stencil,
                    width as usize,
                    scale as usize,
                    floats,
                );
                assert!(transfer(&mut gpu, pass, &native, false) == expanded);
                for b in &mut expanded {
                    *b = (random() >> 24) as u8;
                }
                let expected = scale_down_depth(&expanded, width, height, scale);
                assert!(transfer(&mut gpu, pass, &expanded, true) == expected);
            }
        }
    }
}
