//! SDL owns the window and swapchain. The shared queue and any imported
//! compositor texture are used only on the presentation thread.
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
    // Drop the SDL texture and its image view before releasing the image.
    storage: Option<zakuro_gpu::DisplayTexture>,
    pending: std::cell::Cell<bool>,
    device: Option<Arc<SharedDevice>>,
}

impl<'a> FrameTexture<'a> {
    pub(super) fn new(texture: Texture<'a>, device: Option<Arc<SharedDevice>>) -> Self {
        Self {
            texture,
            device,
            storage: None,
            pending: std::cell::Cell::new(false),
        }
    }
    fn storage(
        creator: &'a sdl3::render::TextureCreator<sdl3::video::WindowContext>,
        device: Arc<SharedDevice>,
        (w, h): (u32, u32),
    ) -> Option<Self> {
        // SAFETY: the renderer and external image share this device. SDL
        // borrows the handle, creates its own view and performs the initial
        // layout transition on the first update. Keep older SDL versions on
        // their normal streaming texture path.
        unsafe {
            if sdl3::sys::version::SDL_GetVersion() < 3_004_000 {
                return None;
            }
            // Linear renderer output requires an sRGB view, which cannot
            // be used interchangeably with the RGBA8 storage image.
            let output = SDL_GetNumberProperty(
                SDL_GetRendererProperties(creator.raw()),
                SDL_PROP_RENDERER_OUTPUT_COLORSPACE_NUMBER,
                0,
            );
            if output != sdl3::sys::pixels::SDL_COLORSPACE_SRGB.0 as i64 {
                return None;
            }
            let storage = zakuro_gpu::DisplayTexture::new(device.clone(), [w, h]).ok()?;
            let props = SDL_CreateProperties();
            if props.0 == 0 {
                return None;
            }
            let settings = [
                (
                    SDL_PROP_TEXTURE_CREATE_FORMAT_NUMBER,
                    sdl3::sys::pixels::SDL_PIXELFORMAT_RGBA32.0 as i64,
                ),
                (
                    SDL_PROP_TEXTURE_CREATE_ACCESS_NUMBER,
                    SDL_TEXTUREACCESS_STREAMING.0 as i64,
                ),
                (SDL_PROP_TEXTURE_CREATE_WIDTH_NUMBER, i64::from(w)),
                (SDL_PROP_TEXTURE_CREATE_HEIGHT_NUMBER, i64::from(h)),
                (
                    SDL_PROP_TEXTURE_CREATE_VULKAN_TEXTURE_NUMBER,
                    storage.handle() as i64,
                ),
                (SDL_PROP_TEXTURE_CREATE_VULKAN_LAYOUT_NUMBER, 0),
            ];
            let set = settings
                .into_iter()
                .all(|(k, v)| SDL_SetNumberProperty(props, k, v));
            let raw = set.then(|| SDL_CreateTextureWithProperties(creator.raw(), props));
            SDL_DestroyProperties(props);
            let raw = raw.filter(|p| !p.is_null())?;
            let mut texture = creator.raw_create_texture(raw);
            let props = SDL_GetTextureProperties(raw);
            if SDL_GetNumberProperty(props, SDL_PROP_TEXTURE_VULKAN_TEXTURE_NUMBER, 0) as u64
                != storage.handle()
            {
                return None;
            }
            texture.set_scale_mode(sdl3::render::ScaleMode::Linear);
            log::debug!("Shared Vulkan storage texture {w}x{h}");
            let mut frame = Self::new(texture, Some(device));
            frame.storage = Some(storage);
            Some(frame)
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
            let mut fresh = match FrameTexture::storage(creator, self.shared.clone().unwrap(), size)
            {
                Some(frame) => frame,
                None => self.make_surface(creator, size.0, size.1)?,
            };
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
            if let Some(storage) = &surface.storage {
                surface.pending.set(true);
                return Ok(Some(storage.queued()));
            }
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
