//! Large replacement textures can arrive together on the first draw of a
//! menu. Fill a private transfer buffer off-thread once a PNG is ready.
//! No command buffer sees them until the ordinary first-use upload.
use super::{Buffer, Hardware, RING_PICTURE, vk};
use crate::pack::{Pack, Picture};
use std::sync::{Arc, Weak, mpsc};

pub(super) struct Pending {
    source: Weak<Picture>,
    buffer: Buffer,
}

impl Pending {
    fn fill(buffer: Buffer, picture: &Arc<Picture>) -> Self {
        let bytes = &picture.texels;
        assert_eq!(bytes.len() as u64, buffer.size);
        // SAFETY: This mapping is coherent and spans the whole picture.
        // The pending buffer has never been referenced by GPU commands.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer.mapped, bytes.len()) };
        Self { source: Arc::downgrade(picture), buffer }
    }

    fn matches(&self, picture: &Arc<Picture>) -> bool {
        std::ptr::eq(self.source.as_ptr(), Arc::as_ptr(picture))
    }
}

// SAFETY: A pending buffer owns a unique coherent mapping. The worker
// transfers ownership via a channel before any CPU or GPU use on the host.
unsafe impl Send for Pending {}

pub(super) struct Worker {
    request: mpsc::Sender<Weak<Picture>>,
    result: mpsc::Receiver<Option<Pending>>,
    task: std::thread::JoinHandle<()>,
    busy: bool,
}

impl Worker {
    fn start(hw: &Hardware) -> Option<Self> {
        let shared = hw._shared.clone();
        let memory_types = hw.memory_types;
        let (request, jobs) = mpsc::channel::<Weak<Picture>>();
        let (done, result) = mpsc::channel();
        let task = std::thread::Builder::new().name("texture-staging".into()).spawn(move || {
            // No command pool, queue, or SDL objects are shared. Allocation
            // and initial page faults can take longer than a display frame.
            let allocator = super::Allocator { device: &shared.device, memory_types: &memory_types };
            for source in jobs {
                let ready = source.upgrade().and_then(|picture| {
                    let size = picture.texels.len() as u64;
                    let buffer = allocator.buffer(size, vk::BufferUsageFlags::TRANSFER_SRC, false).ok()?;
                    Some(Pending::fill(buffer, &picture))
                });
                // clear_staging joins with the receiver still live.
                if done.send(ready).is_err() { break; }
            }
        }).ok()?;
        Some(Self { request, result, task, busy: false })
    }
}

impl Hardware {
    pub(crate) fn clear_staging(&mut self) {
        if let Some(worker) = self.uploader.take() {
            drop(worker.request);
            let _ = worker.task.join();
            if let Ok(Some(pending)) = worker.result.try_recv() {
                self.destroy_buffer(&pending.buffer);
            }
        }
        while let Some(pending) = self.preparing.pop() {
            self.destroy_buffer(&pending.buffer);
        }
    }

    fn collect_staging(&mut self) {
        if let Some(worker) = self.uploader.as_mut().filter(|w| w.busy) {
            let Ok(result) = worker.result.try_recv() else { return };
            worker.busy = false;
            if let Some(buffer) = result {
                self.preparing.push(buffer);
            }
        }
        let mut i = 0;
        while i < self.preparing.len() {
            if self.preparing[i].source.strong_count() == 0 {
                let old = self.preparing.swap_remove(i);
                self.destroy_buffer(&old.buffer);
            } else {
                i += 1;
            }
        }
    }

    pub(crate) fn stage_replacements(&mut self, pack: &Pack) {
        self.collect_staging();
        if self.uploader.as_ref().is_some_and(|w| w.busy) {
            return;
        }
        let Some(picture) = pack.next_upload() else { return };
        let size = picture.texels.len() as u64;
        let used: u64 = self.preparing.iter().map(|p| p.buffer.size).sum();
        if size <= RING_PICTURE || used + size > (self.replaced_budget / 8).min(128 << 20) || self.crowded() {
            return;
        }
        if self.uploader.is_none() {
            self.uploader = Worker::start(self);
        }
        if let Some(worker) = &mut self.uploader {
            worker.busy = worker.request.send(Arc::downgrade(&picture)).is_ok();
        }
    }

    pub(super) fn take_staged(&mut self, picture: &Arc<Picture>) -> Option<Buffer> {
        // A weak reference keeps the allocation identity unique even when
        // the same hash has since been decoded at a different scale.
        self.collect_staging();
        let index = self.preparing.iter().position(|p| p.matches(picture))?;
        Some(self.preparing.swap_remove(index).buffer)
    }
}

#[test]
fn staged_bytes_belong_to_a_single_decode() {
    let picture = Arc::new(Picture {
        width: 2048,
        height: 257,
        levels: vec![],
        texels: (0..2048*257*4).map(|i| (i * 83) as u8).collect(),
    });
    let mut output = vec![0; picture.texels.len() + 8];
    let buffer = Buffer {
        buffer: vk::Buffer::null(),
        memory: vk::DeviceMemory::null(),
        size: picture.texels.len() as u64,
        mapped: output.as_mut_ptr(),
        incoherent: false,
    };
    let pending = Pending::fill(buffer, &picture);
    assert_eq!(output[..picture.texels.len()], picture.texels);
    assert_eq!(output[picture.texels.len()..], [0; 8]);
    assert!(pending.matches(&picture.clone()));
    let other = Arc::new(Picture { width: picture.width, height: picture.height, levels: vec![], texels: picture.texels.clone() });
    drop(picture);
    assert!(!pending.matches(&other));
    assert!(pending.source.upgrade().is_none());
}
