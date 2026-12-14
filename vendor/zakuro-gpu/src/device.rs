//! one Vulkan device for the renderer and presenter when they'd pick the same GPU,
//! so the screens the renderer draws get shown straight from its images instead of copied out to the host and back
//! up

use ash::vk::{self, Handle};

/// a device, the instance it came from and its one queue, gone once the last of the renderer and presenter lets go of it
/// both record and submit on the window's thread, so the queue needs no lock
pub struct SharedDevice {
    pub(crate) _entry: ash::Entry,
    pub(crate) instance: ash::Instance,
    pub(crate) physical: vk::PhysicalDevice,
    pub(crate) family: u32,
    pub(crate) device: ash::Device,
    pub(crate) queue: vk::Queue,
    /// does the device do logic ops, and count pipeline statistics
    pub(crate) logic_ops: bool,
    pub(crate) statistics: bool,
    /// the blend state draws set as they go
    pub(crate) dynamic: crate::raster::hardware::Dynamic,
}

impl SharedDevice {
    /// Create a presentation-capable device for an SDL Vulkan window.
    pub fn for_window(extensions: &[String]) -> Result<Self, String> {
        let names = extensions.iter().map(|e| std::ffi::CString::new(e.as_bytes())).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        let pointers = names.iter().map(|name| name.as_ptr()).collect::<Vec<_>>();
        crate::raster::hardware::make_device(&pointers, &[ash::khr::swapchain::NAME.as_ptr()])
    }

    /// Finish queued presentation before destroying or updating a borrowed image.
    ///
    /// # Safety
    /// The calling thread must have exclusive access to the presentation queue.
    pub unsafe fn finish_presentation(&self) {
        // Device loss is terminal. There is no further work to wait for.
        let _ = unsafe { self.device.queue_wait_idle(self.queue) };
    }

    pub fn presentation_handles(&self) -> (u64, u64, u64, u32) {
        (self.instance.handle().as_raw(), self.physical.as_raw(), self.device.handle().as_raw(), self.family)
    }

    /// a device on the GPU the renderer would pick, w/ no presenter, to time showing the screens straight from the GPU w/o a window
    pub fn new() -> Result<SharedDevice, String> {
        crate::raster::hardware::own_device()
    }
}

impl std::fmt::Debug for SharedDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedDevice").field("family", &self.family).finish_non_exhaustive()
    }
}

impl Drop for SharedDevice {
    fn drop(&mut self) {
        // safe bc whoever made something from the device destroyed it b4 letting go, the instance's surface went w/ the presenter
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// Borrow of a texture on the shared presentation device.
pub struct PresentImage<'a> {
    pub(crate) device: &'a SharedDevice,
    pub(crate) image: vk::Image,
    pub(crate) size: [u32; 2],
    pub(crate) queued: bool,
    pub(crate) storage: Option<vk::ImageView>,
}

impl<'a> PresentImage<'a> {
    /// # Safety
    /// The image must belong to this device, be a single-sample RGBA8
    /// TRANSFER_DST in SHADER_READ_ONLY_OPTIMAL layout, with the given
    /// dimensions. Keep it alive and use only the same queue until display
    /// returns. The copy completes before returning control to the presenter.
    pub unsafe fn borrow(device: &'a SharedDevice, image: u64, size: [u32; 2]) -> Self {
        Self { device, image: vk::Image::from_raw(image), size, queued: false, storage: None }
    }

    /// # Safety
    /// Same image requirements as [Self::borrow]. The presenter must use only
    /// the shared queue and retain the texture until [SharedDevice::finish_presentation]
    /// returns, including on resize, window closure and error paths.
    pub unsafe fn queued(device: &'a SharedDevice, image: u64, size: [u32; 2]) -> Self {
        Self { device, image: vk::Image::from_raw(image), size, queued: true, storage: None }
    }
}
