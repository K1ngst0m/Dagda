//! SDL owns the window and swapchain. The shared queue and any imported
//! compositor texture are used only on the presentation thread.
use sdl3::{
    render::{Texture, WindowCanvas},
    sys::{properties::*, render::*},
    video::Window,
};
use std::sync::Arc;
use zakuro_gpu::{PresentImage, SharedDevice};

fn open(window: Window) -> crate::Result<(WindowCanvas, Arc<SharedDevice>)> {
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
    pub texture: Texture<'a>,
    // Drop the SDL texture and its image view before releasing the image.
    storage: Option<zakuro_gpu::DisplayTexture>,
    pending: std::cell::Cell<bool>,
    device: Option<Arc<SharedDevice>>,
}

impl<'a> FrameTexture<'a> {
    fn new(texture: Texture<'a>, device: Option<Arc<SharedDevice>>) -> Self {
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

    pub fn finish(&mut self) {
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

pub fn canvas(
    driver: &str,
    share: bool,
    window: impl Fn(bool) -> crate::Result<Window>,
) -> crate::Result<(WindowCanvas, Option<Arc<SharedDevice>>)> {
    if share
        && matches!(driver, "windows" | "wayland" | "x11")
        && std::env::var_os("SDL_RENDER_DRIVER").is_none()
    {
        match window(true).and_then(open) {
            Ok((canvas, device)) => {
                println!("presentation=shared-vulkan");
                return Ok((canvas, Some(device)));
            }
            Err(e) => log::warn!("Vulkan presentation unavailable: {e}"),
        }
    }
    println!("presentation=sdl-upload");
    Ok((window(false)?.into_canvas(), None))
}

pub fn surface<'a>(
    creator: &'a sdl3::render::TextureCreator<sdl3::video::WindowContext>,
    shared: Option<Arc<SharedDevice>>,
    (w, h): (u32, u32),
) -> crate::Result<FrameTexture<'a>> {
    let mut picture = creator.create_texture_streaming(sdl3::pixels::PixelFormat::RGBA32, w, h)?;
    picture.set_scale_mode(sdl3::render::ScaleMode::Linear);
    Ok(FrameTexture::new(picture, shared))
}

pub fn target<'a, 't>(
    canvas: &'a mut WindowCanvas,
    shared: &'a Option<Arc<SharedDevice>>,
    creator: &'t sdl3::render::TextureCreator<sdl3::video::WindowContext>,
    composed: &'a mut Option<FrameTexture<'t>>,
    size: (u32, u32),
) -> crate::Result<Option<PresentImage<'a>>> {
    let Some(device) = shared.as_ref() else {
        return Ok(None);
    };
    if composed.as_ref().is_none_or(|frame| {
        let q = frame.texture.query();
        (q.width, q.height) != size
    }) {
        // SDL records the initial layout transition in its command buffer.
        // An ordinary one-pixel upload followed by a flush establishes
        // shader-read layout on this queue, even before the first present.
        // The compositor writes every pixel before the texture is sampled.
        let mut fresh = match FrameTexture::storage(creator, device.clone(), size) {
            Some(frame) => frame,
            None => surface(creator, Some(device.clone()), size)?,
        };
        fresh
            .texture
            .update(sdl3::rect::Rect::new(0, 0, 1, 1), &[0; 4], 4)?;
        // SAFETY: the renderer is live and owned by the current thread.
        if !unsafe { SDL_FlushRenderer(canvas.raw()) } {
            return Err(sdl3::get_error().into());
        }
        *composed = Some(fresh);
    }
    let surface = composed.as_ref().unwrap();
    if !surface
        .device
        .as_deref()
        .is_some_and(|d| std::ptr::eq(d, device.as_ref()))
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
        let image = SDL_GetNumberProperty(props, SDL_PROP_TEXTURE_VULKAN_TEXTURE_NUMBER, 0) as u64;
        Ok((image != 0).then(|| {
            surface.pending.set(true);
            PresentImage::queued(device, image, [size.0, size.1])
        }))
    }
}

/// The retry window closes permanently on interaction or after startup.
/// A session owns its desktop and GPU so both drop before the next attempt.
/// The caller owns the save lock and startup backup across both attempts.
#[derive(Default)]
pub struct Startup {
    shared_boot: bool,
}

impl Startup {
    pub fn opened(&mut self, shared: bool) {
        self.shared_boot = shared;
    }
    pub fn frame(&mut self, frame: u64) {
        self.shared_boot &= frame <= 120;
    }
    pub fn interactive(&mut self) {
        self.shared_boot = false;
    }
}

pub fn run<T>(mut session: impl FnMut(bool, &mut Startup) -> crate::Result<T>) -> crate::Result<T> {
    let mut start = Startup::default();
    match session(true, &mut start) {
        Err(e) if start.shared_boot && allocation_failed(&e.to_string()) => {
            log::warn!("Shared Vulkan startup failed ({e}). Retrying with SDL upload.");
            session(false, &mut Startup::default())
        }
        result => result,
    }
}

#[test]
fn retry_is_limited_to_one_noninteractive_shared_boot() {
    for (shared, frame, menu, expected) in [
        (true, 120, false, vec![true, false]),
        (true, 121, false, vec![true]),
        (true, 1, true, vec![true]),
        (false, 1, false, vec![true]),
    ] {
        let mut attempts = Vec::new();
        let result: crate::Result<()> = run(|direct, startup| {
            attempts.push(direct);
            startup.opened(shared && direct);
            startup.frame(frame);
            if menu {
                startup.interactive();
            }
            Err("SDL error: vkAllocateMemory(): VK_ERROR_OUT_OF_DEVICE_MEMORY".into())
        });
        assert!(result.is_err());
        assert_eq!(attempts, expected);
    }
}

// Only SDL's device allocation failure is recoverable here. Device loss,
// host memory exhaustion and errors from the guest GPU must propagate.
fn allocation_failed(error: &str) -> bool {
    error.contains("vkAllocateMemory(): VK_ERROR_OUT_OF_DEVICE_MEMORY")
}

#[test]
fn only_retry_sdl_device_memory_failures() {
    assert!(allocation_failed(
        "SDL error: vkAllocateMemory(): VK_ERROR_OUT_OF_DEVICE_MEMORY"
    ));
    for other in [
        "vkAllocateMemory(): VK_ERROR_OUT_OF_HOST_MEMORY",
        "vkAllocateMemory(): VK_ERROR_DEVICE_LOST",
        "pipeline: VK_ERROR_OUT_OF_DEVICE_MEMORY",
        "vkAllocateMemory(): VK_ERROR_UNKNOWN",
    ] {
        assert!(!allocation_failed(other));
    }
}
