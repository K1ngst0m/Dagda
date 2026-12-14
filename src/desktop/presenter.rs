//! SDL owns the window, swapchain and texture. Share only a Vulkan device
//! and its graphics queue, always accessed from the presentation thread.
use sdl3::{
    render::{Texture, WindowCanvas},
    sys::{properties::*, render::*},
    video::Window,
};
use std::sync::Arc;
use zakuro_gpu::{PresentImage, SharedDevice};

pub fn open(window: Window) -> crate::Result<(WindowCanvas, Arc<SharedDevice>)> {
    let device = Arc::new(SharedDevice::for_window(
        &window.vulkan_instance_extensions()?,
    )?);
    let (instance, physical, logical, family) = device.presentation_handles();
    // SAFETY: The window and the handles refer to the same Vulkan loader.
    // The desktop drops its canvas before releasing the shared device.
    unsafe {
        if !sdl3::sys::vulkan::SDL_Vulkan_GetPresentationSupport(
            instance as _,
            physical as _,
            family,
        ) {
            return Err("Vulkan graphics queue cannot present to this window".into());
        }
        let props = SDL_CreateProperties();
        if props.0 == 0 {
            return Err(sdl3::get_error().into());
        }
        let ok = SDL_SetStringProperty(
            props,
            SDL_PROP_RENDERER_CREATE_NAME_STRING,
            c"vulkan".as_ptr(),
        ) && SDL_SetPointerProperty(
            props,
            SDL_PROP_RENDERER_CREATE_WINDOW_POINTER,
            window.raw().cast(),
        ) && SDL_SetPointerProperty(
            props,
            SDL_PROP_RENDERER_CREATE_VULKAN_INSTANCE_POINTER,
            instance as _,
        ) && SDL_SetPointerProperty(
            props,
            SDL_PROP_RENDERER_CREATE_VULKAN_PHYSICAL_DEVICE_POINTER,
            physical as _,
        ) && SDL_SetPointerProperty(
            props,
            SDL_PROP_RENDERER_CREATE_VULKAN_DEVICE_POINTER,
            logical as _,
        ) && SDL_SetNumberProperty(
            props,
            SDL_PROP_RENDERER_CREATE_VULKAN_GRAPHICS_QUEUE_FAMILY_INDEX_NUMBER,
            family.into(),
        ) && SDL_SetNumberProperty(
            props,
            SDL_PROP_RENDERER_CREATE_VULKAN_PRESENT_QUEUE_FAMILY_INDEX_NUMBER,
            family.into(),
        );
        let raw = if ok {
            SDL_CreateRendererWithProperties(props)
        } else {
            std::ptr::null_mut()
        };
        SDL_DestroyProperties(props);
        if raw.is_null() {
            return Err(sdl3::get_error().into());
        }
        let canvas = WindowCanvas::from_window_and_renderer(window, raw);
        let actual = SDL_GetPointerProperty(
            SDL_GetRendererProperties(raw),
            SDL_PROP_RENDERER_VULKAN_DEVICE_POINTER,
            std::ptr::null_mut(),
        );
        if actual as u64 != logical {
            return Err("SDL did not use the shared Vulkan device".into());
        }
        Ok((canvas, device))
    }
}

/// A queued copy can outlive display_top. Drain it on texture replacement
/// or a CPU upload, including early returns and renderer shutdown.
pub struct FrameTexture<'a> {
    pub(super) texture: Texture<'a>,
    pending: std::cell::Cell<bool>,
    device: Option<Arc<SharedDevice>>,
}

impl<'a> FrameTexture<'a> {
    pub(super) fn new(texture: Texture<'a>, device: Option<Arc<SharedDevice>>) -> Self {
        Self {
            texture,
            device,
            pending: std::cell::Cell::new(false),
        }
    }
    pub(super) fn finish(&mut self) {
        if self.pending.get() {
            if let Some(device) = &self.device {
                // SAFETY: SDL rendering and submission both run on this thread.
                unsafe { device.finish_presentation() };
            }
            self.pending.set(false);
        }
    }
}
impl Drop for FrameTexture<'_> {
    fn drop(&mut self) {
        self.finish();
    }
}

impl super::Desktop {
    pub(crate) fn target<'a, 't>(
        &'a mut self,
        creator: &'t sdl3::render::TextureCreator<sdl3::video::WindowContext>,
        pictures: &'a mut super::Pictures<'t>,
        size: (u32, u32),
    ) -> crate::Result<Option<PresentImage<'a>>> {
        let Some(device) = self.shared.as_deref() else {
            return Ok(None);
        };
        if pictures.composed.as_ref().is_none_or(|frame| {
            let q = frame.texture.query();
            (q.width, q.height) != size
        }) {
            // SDL records the initial layout transition in its command buffer.
            // An ordinary one-pixel upload followed by a flush establishes
            // shader-read layout on this queue, even before the first present.
            // The compositor writes every pixel before the texture is sampled.
            let mut fresh = self.make_surface(creator, size.0, size.1)?;
            fresh
                .texture
                .update(sdl3::rect::Rect::new(0, 0, 1, 1), &[0; 4], 4)?;
            // SAFETY: the renderer is live and owned by the current thread.
            if !unsafe { SDL_FlushRenderer(self.canvas.raw()) } {
                return Err(sdl3::get_error().into());
            }
            pictures.composed = Some(fresh);
        }
        let surface = pictures.composed.as_ref().unwrap();
        if !surface
            .device
            .as_deref()
            .is_some_and(|d| std::ptr::eq(d, device))
        {
            return Ok(None);
        }
        // SAFETY: this RGBA32 texture has been initialized on SDL's own
        // graphics queue. FrameTexture drains it before upload or destruction.
        unsafe {
            let props = SDL_GetTextureProperties(surface.texture.raw());
            let image =
                SDL_GetNumberProperty(props, SDL_PROP_TEXTURE_VULKAN_TEXTURE_NUMBER, 0) as u64;
            Ok((image != 0).then(|| {
                surface.pending.set(true);
                PresentImage::queued(device, image, [size.0, size.1])
            }))
        }
    }
}
