mod speed;
use crate::{
    preferences::{held_actions, Direction, Menu},
    Result,
};
use sdl3::{
    event::{Event, WindowEvent},
    gamepad::{Axis, Button, Gamepad},
    keyboard::{Keycode, Scancode as Key},
    mouse::MouseButton,
    pixels::{Color, PixelFormat},
    render::FRect,
    render::{Texture, TextureCreator, WindowCanvas},
    video::{FullscreenType, WindowContext},
    EventPump, GamepadSubsystem, VideoSubsystem,
};
use std::time::{Duration, Instant};
use zakuro_core::services::{
    hid::{InputState, PadState as Pad},
    keyboard::Request,
};

#[cfg(test)]
use mido::pacing::after_present;
use mido::pacing::{configure, set_frequency, Cadence, Playback, PREBUFFER, STEP};

// Apocalypse keeps a two-tick reserve after a blocked presentation.
fn spare_time(reserve: Option<Duration>) -> Duration {
    reserve.map_or(Duration::MAX, |time| time.saturating_sub(STEP * 2))
}

fn stick(x: f32, y: f32) -> (f32, f32) {
    let len = x.hypot(y);
    if len <= 0.18 {
        return (0., 0.);
    }
    let gain = ((len.min(1.) - 0.18) / 0.82) / len;
    (x * gain, y * gain)
}

// The title samples digital buttons on alternate VBlanks. Keep a new edge
// for one more poll, including taps released before the first state query.
// Device removal must not clear a pending keyboard press, or vice versa.
#[derive(Default)]
struct Taps {
    keyboard: Pad,
    controller: Pad,
}
impl Taps {
    fn sample(&mut self, pressed: Self, held: Pad) -> Pad {
        let previous = std::mem::replace(self, pressed);
        let current = held | self.keyboard | self.controller;
        let mut tail = previous.keyboard | previous.controller;
        for (a, b) in [(Pad::UP, Pad::DOWN), (Pad::LEFT, Pad::RIGHT)] {
            if current.intersects(a | b) {
                tail.remove(a | b);
            }
        }
        current | tail
    }
}

use mido::presenter::{self, viewport};

/// Keep the full-window render target resident through movie playback.
/// The F1 overlay always uses the most recently displayed picture.
#[derive(Default)]
pub(crate) struct Pictures<'a> {
    normal: Option<presenter::FrameTexture<'a>>,
    composed: Option<presenter::FrameTexture<'a>>,
    last_composed: bool,
}

impl Pictures<'_> {
    pub(crate) fn has_movie_surface(&self) -> bool {
        self.normal.is_some() && !self.last_composed
    }
}
pub struct Desktop {
    pub canvas: WindowCanvas,
    pub shared: Option<std::sync::Arc<zakuro_gpu::SharedDevice>>,
    pub menu: Menu,
    pub peek: bool,
    pub typed: String,
    naming: bool,
    neutral: bool,
    events: EventPump,
    video: VideoSubsystem,
    controllers: Option<GamepadSubsystem>,
    pad: Option<Gamepad>,
    sound: Option<::mido::pacing::Output>,
    pub(crate) playback: Playback,
    unpaced: bool,
    ramp_play: bool,
    fifo: bool,
    cadence: Cadence,
    deadline: Instant,
    focus: bool,
    input_focus: mido::input::Focus,
    pub pointer: Option<(f32, f32)>,
    pub clicked: bool,
    dragging: bool,
    turning: bool,
    turn: f32,
    drag: (f32, f32),
    pub text: Option<String>,
    pub confirm_text: Option<usize>,
    pub muted: bool,
    speed: speed::Speed,
    pub toggle_map: bool,
    pub local_minimap: bool,
    pub scale_tap: bool,
    scale_button: bool,
    pub audio_frames: u64,
    pub presented: u64,
    pub input: InputState,
    #[cfg(test)]
    hold_forward: bool,
    bounded: bool,
    taps: Taps,
    mouse_pulse: (Pad, u8),
    // A window manager can apply a request later or keep a game-sized
    // window without reporting fullscreen. Repeating the pending request
    // blocks SDL's X11 backend waiting for a state change.
    pending_fullscreen: Option<bool>,
    overlay_revision: u64,
    overlay_aspect: f32,
    overlay_edges: bool,
    overlay_fit: crate::ui::layout::Fit,
    pub field_camera: bool,
    capture: mido::camera::Capture,
    pub motion: mido::camera::Motion,
    pub field_keys: crate::map::FieldKeys,
    compact_field: bool,
    _sdl: sdl3::Sdl,
}
impl Desktop {
    pub fn open_game(
        prefs: &crate::preferences::Preferences,
        data: &std::path::Path,
        bounded: bool,
        renderer: presenter::Renderer,
        share: bool,
    ) -> Result<Self> {
        let fullscreen = prefs.full_screen();
        let sdl = sdl3::init()?;
        let video = sdl.video()?;
        ::mido::support::backend("video", video.current_video_driver());
        let ratio = prefs.ratio()?;
        let height = if ratio == crate::projection::TALL {
            800
        } else {
            720
        };
        let height = if bounded && std::env::var("SDL_VIDEO_DRIVER").as_deref() == Ok("offscreen") {
            crate::dump_height().unwrap_or(height)
        } else {
            height
        };
        let width = (height as f32 * ratio).round() as u32;
        let window = |vulkan: bool| -> Result<_> {
            let mut builder = video.window("Dagda — SMT IV: Apocalypse / FINAL", width, height);
            builder.resizable().high_pixel_density().position_centered();
            if vulkan {
                builder.vulkan();
            }
            // Wayland can acknowledge the initial size after Vulkan
            // has already created a windowed swapchain. Request the
            // final extent before the first surface configuration.
            let initial_fullscreen = fullscreen && video.current_video_driver() == "wayland";
            if initial_fullscreen {
                builder.fullscreen();
            }
            let mut window = builder.build()?;
            window.set_minimum_size(640, 360)?;
            if fullscreen && !initial_fullscreen {
                window.set_fullscreen(true)?
            }
            Ok(window)
        };
        let (canvas, shared) = renderer.canvas(
            video.current_video_driver(),
            share && std::env::var_os("DAGDA_READBACK").is_none(),
            window,
        )?;
        let mut playback = Playback::default();
        let sound = playback
            .open_audio(&sdl)
            .map_err(|e| log::warn!("Audio unavailable: {e}"))
            .ok();
        if let Some(stream) = &sound {
            stream.set_gain(prefs.gain())?;
        }
        let controllers = sdl.gamepad().ok();
        let pending_fullscreen = (fullscreen
            && canvas.window().fullscreen_state() == FullscreenType::Off)
            .then_some(true);
        let events = sdl.event_pump()?;
        let mut desktop = Self {
            canvas,
            shared,
            menu: Menu::new(prefs.clone(), data.to_owned()),
            peek: false,
            typed: String::new(),
            naming: false,
            neutral: false,
            events,
            video,
            controllers,
            pad: None,
            sound,
            playback,
            unpaced: false,
            ramp_play: share && !bounded && mido::pacing::prefer_ramp(),
            fifo: false,
            cadence: Cadence::default(),
            deadline: Instant::now(),
            focus: true,
            input_focus: Default::default(),
            pointer: None,
            clicked: false,
            dragging: false,
            turning: false,
            turn: 0.,
            drag: (0., 0.),
            text: None,
            confirm_text: None,
            muted: prefs.mute,
            speed: Default::default(),
            toggle_map: false,
            local_minimap: false,
            scale_tap: false,
            scale_button: false,
            audio_frames: 0,
            presented: 0,
            input: InputState::default(),
            #[cfg(test)]
            hold_forward: false,
            bounded,
            taps: Taps::default(),
            mouse_pulse: (Pad::empty(), 0),
            pending_fullscreen,
            overlay_revision: 0,
            overlay_aspect: 16. / 9.,
            overlay_edges: false,
            overlay_fit: Default::default(),
            field_keys: crate::map::FieldKeys::Walking,
            field_camera: false,
            capture: Default::default(),
            motion: Default::default(),
            compact_field: false,
            _sdl: sdl,
        };
        desktop.reconnect();
        println!(
            "desktop audio={} controller={} tick_hz={:.4}",
            desktop.sound.is_some(),
            desktop.pad.is_some(),
            1. / STEP.as_secs_f64()
        );
        Ok(desktop)
    }
    pub fn configure_pacing(&mut self, unpaced: bool) {
        self.unpaced = unpaced;
        if self.shared.is_none() {
            return;
        }
        self.cadence = configure(
            &mut self.canvas,
            self.video.current_video_driver(),
            &mut self.fifo,
            unpaced,
        );
        self.cadence.sampling(
            std::env::var_os("DAGDA_SAMPLING").as_deref(),
            self.ramp_play && self.menu.prefs.interpolation,
        );
    }

    pub fn request_sample(&mut self, gpu: &mut zakuro_gpu::Gpu) {
        self.cadence.request_sample(gpu, self.speed.boosted());
    }

    pub fn sampling(&self) -> bool {
        self.cadence.period.is_some() && !self.speed.boosted()
    }

    pub fn sample_due(&self) -> bool {
        self.cadence.pending != 0 && self.sampling()
    }

    pub fn additional_sample(&mut self) {
        self.deadline += self.cadence.consume();
        log::debug!("additional motion sample at picture {}", self.presented + 1);
    }

    fn fullscreen(&self) -> bool {
        self.canvas.window().fullscreen_state() != FullscreenType::Off
    }
    fn request_fullscreen(&mut self, target: bool) -> Result<()> {
        if self.pending_fullscreen.is_none() && self.fullscreen() != target {
            self.canvas.window_mut().set_fullscreen(target)?;
            if self.fullscreen() != target {
                self.pending_fullscreen = Some(target);
            }
        }
        Ok(())
    }

    // Apply the latest choice if another toggle arrived before the
    // compositor acknowledged the previous one. F1 and F11 share the queue.
    fn sync_fullscreen(&mut self) -> Result<()> {
        if self
            .pending_fullscreen
            .is_some_and(|target| self.fullscreen() == target)
        {
            self.pending_fullscreen = None;
            self.request_fullscreen(self.menu.prefs.full_screen())?;
        }
        Ok(())
    }
    fn reconnect(&mut self) {
        if !mido::input::reconnect(self.controllers.as_ref(), &mut self.pad) {
            return;
        }
        // The launcher reports Xbox even when no pad is attached.
        self.menu.pad_prompts = std::env::var("RECOMPLAUNCHER_MODE").as_deref() == Ok("bigpicture")
            || self.pad.is_some();
        self.refresh_legends();
    }
    fn refresh_legends(&mut self) {
        self.menu.legends = self
            .pad
            .as_ref()
            .map(crate::pad::Legends::read)
            .or_else(crate::pad::Legends::launcher)
            .unwrap_or_default();
        self.menu.touch();
    }
    pub fn turn_delta(&mut self) -> f32 {
        std::mem::take(&mut self.turn)
    }
    pub fn stop_turning(&mut self) {
        self.turning = false;
        self.turn = 0.;
    }
    pub fn map_drag(&mut self, open: bool) -> (f32, f32) {
        if !open {
            self.dragging = false;
            self.drag = (0., 0.);
        }
        std::mem::take(&mut self.drag)
    }
    pub fn map_input(&mut self, map: Option<&crate::map::Map>) -> bool {
        if map.is_some_and(|m| {
            m.scanning.is_some() || (!m.open && !m.keys.exploration() && !self.clicked)
        }) {
            return false;
        }
        if !self.clicked {
            return self.toggle_map;
        }
        let Some((x, y)) = self.pointer else {
            return self.toggle_map;
        };
        let Some(map) = map else {
            return false;
        };
        if !map.open {
            if let Some(key) = map.keys.visible_hit(x, y, self.compact_field) {
                if key == Pad::ZL {
                    return true;
                }
                // A trap needs discrete edges. Span one logic poll (two
                // display ticks including this one) and leave room to release.
                let remaining = if map.keys.trapped() { 1 } else { 3 };
                self.mouse_pulse = (key, remaining);
                self.input.buttons |= key;
            }
            return self.toggle_map && map.keys.exploration();
        }
        if map.world.is_some() && (735.0..891.0).contains(&x) && (65.0..105.0).contains(&y) {
            self.mouse_pulse = (Pad::R, 3);
            self.input.buttons |= Pad::R;
        }
        if (588.0..648.0).contains(&y) {
            for (left, width, key) in
                crate::map::mapper_slots(map.world.is_some(), map.unknown_goal)
            {
                if (left as f32..(left + width) as f32).contains(&x) && map.floors.allows(key) {
                    self.mouse_pulse = (key, 3);
                    self.input.buttons |= key;
                    break;
                }
            }
        }
        self.toggle_map
    }
    // Inspection is local to the HUD. Do not feed a synthetic stick movement
    // into the guest, or steal a key that already has a player binding.
    pub fn inspect_controls(&self) -> bool {
        self.focus
            && !self.neutral
            && !self.menu.open
            && (self.events.mouse_state().middle()
                || (!self.menu.keys.contains(&Key::F3)
                    && self.events.keyboard_state().is_scancode_pressed(Key::F3)))
    }
    fn keyboard_buttons(&self, down: impl Fn(Key) -> bool) -> Pad {
        let mut buttons = Pad::empty();
        for (i, action) in held_actions() {
            if down(self.menu.keys[i]) && !(self.menu.keys[i] == Key::E && self.capture.owns_e()) {
                buttons |= action
            }
        }
        for (key, button) in [
            (Key::Space, Pad::A),
            (Key::J, Pad::A),
            (Key::Backspace, Pad::B),
            (Key::K, Pad::B),
            (Key::U, Pad::Y),
            (Key::Z, Pad::ZL),
            (Key::C, Pad::ZR),
        ] {
            if !self.menu.keys.contains(&key) && down(key) {
                buttons |= button;
            }
        }
        buttons
    }
    fn gamepad_buttons(&self, down: impl Fn(Button) -> bool) -> Pad {
        let mut buttons = Pad::empty();
        for (i, action) in held_actions() {
            if down(self.menu.buttons[i]) {
                buttons |= action;
            }
        }
        buttons
    }
    fn read_pad(&self) -> InputState {
        let keyboard = self.events.keyboard_state();
        let down = |key| {
            #[cfg(test)]
            if self.hold_forward && key == Key::W {
                return true;
            }
            keyboard.is_scancode_pressed(key)
                && !(key == Key::Tab
                    && (keyboard.is_scancode_pressed(Key::LAlt)
                        || keyboard.is_scancode_pressed(Key::RAlt)))
                && (!self.naming
                    || matches!(
                        key,
                        Key::Up | Key::Down | Key::Left | Key::Right | Key::Escape | Key::Backspace
                    ))
        };
        let mut buttons = self.keyboard_buttons(down);
        let (x, y) = self.menu.movement(down);
        let mut left = stick(x, y);
        let mut right = (0., 0.);
        if let Some(p) = &self.pad {
            buttons |= self.gamepad_buttons(|button| p.button(button));
            let axis = |a| p.axis(a) as f32 / 32768.;
            if axis(Axis::TriggerLeft) > 0.5 {
                buttons |= Pad::ZL
            }
            if !self.menu.prefs.speed_trigger && axis(Axis::TriggerRight) > 0.5 {
                buttons |= Pad::ZR
            }
            if left == (0., 0.) {
                left = stick(axis(Axis::LeftX), -axis(Axis::LeftY))
            }
            let axes = (axis(Axis::RightX), -axis(Axis::RightY));
            // Mido applies the radial dead zone itself during free look.
            right = if self.field_camera && self.menu.prefs.camera.free_camera {
                axes
            } else {
                stick(axes.0, axes.1)
            };
        }
        InputState {
            buttons,
            circle_x: left.0,
            circle_y: left.1,
            c_stick_x: right.0,
            c_stick_y: right.1,
            ..Default::default()
        }
    }
    fn menu_event(&mut self, event: &Event) -> Result<bool> {
        use Direction::*;
        let (key, button) = match *event {
            Event::KeyDown {
                scancode,
                repeat: false,
                ..
            } => (scancode, None),
            Event::GamepadButtonDown { button, .. } => (None, Some(button)),
            _ => (None, None),
        };
        if self.menu.listening {
            self.menu.remap(key, button);
            return Ok(false);
        }
        if matches!(key, Some(Key::F1 | Key::F6)) || button == Some(Button::LeftStick) {
            if !self.menu.open {
                self.speed.cancel();
            }
            self.menu.toggle();
            self.mouse_pulse = (Pad::empty(), 0);
            self.neutral = true;
            return Ok(false);
        }
        let mut direction = match (key, button) {
            (Some(Key::Up), _) | (_, Some(Button::DPadUp)) => Some(Up),
            (Some(Key::Down), _) | (_, Some(Button::DPadDown)) => Some(Down),
            (Some(Key::Left), _) | (_, Some(Button::DPadLeft)) => Some(Left),
            (Some(Key::Right), _) | (_, Some(Button::DPadRight)) => Some(Right),
            (Some(Key::Return), _) | (_, Some(Button::South)) => Some(Accept),
            (Some(Key::Escape), _) | (_, Some(Button::East)) => Some(Back),
            _ => None,
        };
        match *event {
            Event::MouseWheel { y, .. } => direction = Some(if y > 0. { Up } else { Down }),
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Right,
                ..
            } => direction = Some(Back),
            // Fullscreen map/focus events can position an idle mouse on a row.
            Event::MouseMotion { xrel, yrel, .. }
                if self.menu.pad_prompts || (xrel == 0. && yrel == 0.) =>
            {
                ()
            }
            Event::MouseMotion { x, y, .. }
            | Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } => {
                let area = viewport(self.canvas.window().size(), 16. / 9.);
                let x = (x - area.x) * 1280. / area.w;
                let y = (y - area.y) * 720. / area.h;
                let layout =
                    crate::preferences::Rows::layout(self.menu.page, self.menu.rows().len());
                if let Some(idx) = layout.hit(x, y) {
                    if self.menu.row != idx {
                        self.menu.row = idx;
                        self.menu.touch();
                    }
                    if matches!(event, Event::MouseButtonDown { .. }) {
                        direction = Some(
                            if self.menu.page == crate::preferences::Page::Main
                                && (2..=4).contains(&idx)
                                || (self.menu.page == crate::preferences::Page::Custom && idx == 5)
                            {
                                if x < 810. {
                                    Left
                                } else {
                                    Right
                                }
                            } else {
                                Accept
                            },
                        )
                    }
                }
            }
            _ => {}
        }
        if let Some(d) = direction {
            let old = self.menu.prefs.full_screen();
            if self.menu.action(d) {
                return Ok(true);
            }
            if std::mem::take(&mut self.menu.pick_donor) {
                match crate::preferences::picker(
                    &mut self.events,
                    Some(self.canvas.window()),
                    crate::preferences::Picker::Donor,
                    &self.menu.prefs.ui_locale,
                ) {
                    Ok(Some(path)) => self.menu.staged.jp_donor = Some(path),
                    Ok(None) => {}
                    Err(e) => self.menu.notice = e.to_string(),
                }
                self.menu.touch();
            }
            if std::mem::take(&mut self.menu.pick_save) {
                match crate::preferences::picker(
                    &mut self.events,
                    Some(self.canvas.window()),
                    crate::preferences::Picker::Folder,
                    &self.menu.prefs.ui_locale,
                ) {
                    Ok(Some(path)) => self.menu.choose_source(path),
                    Ok(None) => (),
                    Err(e) => {
                        log::warn!("Save folder picker: {e}");
                        self.menu.notice = crate::i18n::PICK_SDMC.into();
                    }
                }
                self.menu.touch();
            }
            if std::mem::take(&mut self.menu.pick_mod) {
                match crate::preferences::picker(
                    &mut self.events,
                    Some(self.canvas.window()),
                    crate::preferences::Picker::Textures,
                    &self.menu.prefs.ui_locale,
                ) {
                    Ok(Some(path)) => {
                        self.menu.accept_mod_drop(path);
                    }
                    Ok(None) => (),
                    Err(e) => self.menu.notice = e.to_string(),
                }
                self.menu.touch();
            }
            if let Some(kind) = self.menu.textures.picker.take() {
                match crate::preferences::picker(
                    &mut self.events,
                    Some(self.canvas.window()),
                    kind,
                    &self.menu.prefs.ui_locale,
                ) {
                    Ok(Some(path)) => self.menu.import_textures(path),
                    Ok(None) => (),
                    Err(e) => self.menu.notice = e.to_string(),
                }
                self.menu.touch();
            }
            if old != self.menu.prefs.full_screen() {
                self.request_fullscreen(!old)?;
            }
            self.muted = self.menu.prefs.mute;
            if let Some(stream) = &self.sound {
                stream.set_gain(self.menu.prefs.gain())?;
            }
        }
        Ok(false)
    }
    pub fn naming(&mut self, enabled: bool) {
        if self.naming != enabled {
            self.naming = enabled;
            let text_input = self.video.text_input();
            if enabled {
                text_input.start(self.canvas.window())
            } else {
                text_input.stop(self.canvas.window())
            }
        }
        self.typed.clear();
    }
    pub fn change_dlc(
        &mut self,
        data: &std::path::Path,
        change: crate::dlc::Change,
    ) -> Result<Option<crate::dlc::Package>> {
        self.pause_audio()?;
        let locale = self.menu.prefs.ui_locale.clone();
        Ok(crate::content::change(
            data,
            "dlc.toml",
            change == crate::dlc::Change::Remove,
            || {
                crate::preferences::picker(
                    &mut self.events,
                    Some(self.canvas.window()),
                    crate::preferences::Picker::Dlc,
                    &locale,
                )
            },
            |path| crate::dlc::check(path, &locale),
        )?
        .flatten())
    }
    pub fn choose_game(&mut self) -> Result<Option<std::path::PathBuf>> {
        let path = crate::preferences::picker(
            &mut self.events,
            Some(self.canvas.window()),
            crate::preferences::Picker::Game,
            &self.menu.prefs.ui_locale,
        )?;
        if let Some(game) = path.as_ref() {
            crate::engine::verify(game)?;
        }
        Ok(path)
    }
    pub fn poll(&mut self, request: Option<&Request>) -> Result<bool> {
        // A click can itself change the active input device. Hit-test the
        // HUD the player saw before that event, including camera drags.
        self.compact_field = !self.inspect_controls();
        self.menu.poll_file();
        self.menu.poll_textures();
        if let Some(r) = request {
            if self.text.is_none() {
                self.text = Some(r.text.clone());
                self.video.text_input().start(self.canvas.window())
            }
        } else if self.text.take().is_some() {
            self.video.text_input().stop(self.canvas.window())
        }
        self.confirm_text = None;
        self.clicked = false;
        self.toggle_map = false;
        self.scale_tap = false;
        let mut extra = Pad::empty();
        let mut taps = Taps::default();
        loop {
            while let Some(event) = self.events.poll_event() {
                self.sync_fullscreen()?;
                if let Event::DropFile { filename, .. } = event {
                    if request.is_none()
                        && !self.naming
                        && self.menu.accept_mod_drop(filename.into())
                    {
                        self.stop_turning();
                        self.map_drag(false);
                        self.mouse_pulse = Default::default();
                        self.neutral = true;
                        extra = Pad::empty();
                        taps = Taps::default();
                    }
                    continue;
                }
                if !self.input_focus.accepts(self.canvas.window(), &event) {
                    continue;
                }
                let previous_source = self.menu.pad_prompts;
                match event {
                    // Polling and event-driven shortcuts must belong to the
                    // same device, even when two controllers are attached.
                    Event::GamepadButtonDown { which, .. }
                    | Event::GamepadAxisMotion { which, .. }
                        if self.pad.as_ref().and_then(|p| p.id().ok()) != Some(which) =>
                    {
                        continue
                    }
                    Event::GamepadButtonDown { .. } => self.menu.pad_prompts = true,
                    Event::GamepadAxisMotion { value, .. } if value.unsigned_abs() > 8192 => {
                        self.menu.pad_prompts = true
                    }
                    Event::MouseMotion { xrel, yrel, .. }
                        if !self.menu.open && xrel.abs() + yrel.abs() > 2. =>
                    {
                        self.menu.pad_prompts = false
                    }
                    Event::KeyDown { .. } | Event::MouseButtonDown { .. } => {
                        self.menu.pad_prompts = false
                    }
                    _ => (),
                }
                let interact = self.field_camera
                    && !self.menu.open
                    && !self.neutral
                    && self.focus
                    && request.is_none()
                    && self.menu.prefs.camera.free_camera
                    && mido::camera::Capture::default_interact(
                        self.menu.keys[0],
                        self.menu.keys[5],
                    );
                if self.capture.event(&event, interact) {
                    continue;
                }
                if self.menu.open && self.menu.pad_prompts != previous_source {
                    self.menu.touch();
                }
                // Alt+Tab changes applications, even if both keys come
                // through SDL before FocusLost. Tab alone still opens Camp.
                if matches!(event,Event::KeyDown{scancode:Some(Key::Tab),keymod,..}
                    if keymod.intersects(sdl3::keyboard::Mod::LALTMOD|sdl3::keyboard::Mod::RALTMOD))
                {
                    continue;
                }
                let toggle = matches!(
                    event,
                    Event::KeyDown {
                        scancode: Some(Key::F1 | Key::F6),
                        repeat: false,
                        ..
                    } | Event::GamepadButtonDown {
                        button: Button::LeftStick,
                        ..
                    }
                );
                if request.is_none()
                    && (self.menu.open || toggle)
                    && matches!(
                        event,
                        Event::KeyDown { .. }
                            | Event::GamepadButtonDown { .. }
                            | Event::MouseWheel { .. }
                            | Event::MouseMotion { .. }
                            | Event::MouseButtonDown { .. }
                    )
                {
                    self.capture
                        .release(self.canvas.window(), &self._sdl.mouse());
                    self.stop_turning();
                    self.map_drag(false);
                    // A wheel or right-click from the same poll as pause must
                    // not queue a four-tick command for the resumed game.
                    extra = Pad::empty();
                    if self.menu_event(&event)? {
                        if self.menu.restart.is_none() {
                            stop_reason("menu");
                        }
                        return Ok(false);
                    }
                    continue;
                }
                if self.focus
                    && !self.naming
                    && request.is_none()
                    && !self.menu.open
                    && !self.menu.replaying
                {
                    self.speed.input(&event, &self.menu.prefs);
                }
                if self.focus && !self.naming && request.is_none() && !self.neutral {
                    match event {
                        Event::KeyDown {
                            scancode: Some(key),
                            repeat: false,
                            ..
                        } => {
                            if self.local_minimap && key == Key::N && !self.menu.keys.contains(&key)
                            {
                                self.scale_tap = true;
                            }
                            taps.keyboard |= self.keyboard_buttons(|k| k == key);
                        }
                        Event::GamepadButtonDown { button, .. } => {
                            let action = self.gamepad_buttons(|b| b == button);
                            if self.local_minimap && action.contains(Pad::SELECT) {
                                self.scale_tap = true;
                                self.scale_button = true;
                            } else {
                                taps.controller |= action;
                            }
                        }
                        _ => {}
                    }
                }
                match event {
                    Event::Window {
                        win_event: WindowEvent::DisplayChanged(_),
                        ..
                    } => self.configure_pacing(self.unpaced),
                    Event::GamepadButtonDown { button, .. }
                        if button == self.menu.buttons[crate::preferences::MAPPER] =>
                    {
                        self.toggle_map = true
                    }
                    Event::KeyDown {
                        scancode: Some(k),
                        repeat: false,
                        ..
                    } if k == self.menu.keys[crate::preferences::MAPPER]
                        && self.text.is_none()
                        && !self.naming =>
                    {
                        self.toggle_map = true
                    }
                    Event::Quit { .. }
                    | Event::Window {
                        win_event: WindowEvent::CloseRequested,
                        ..
                    } => {
                        if !self.menu.busy {
                            stop_reason(if matches!(event, Event::Quit { .. }) {
                                "sdl-quit"
                            } else {
                                "window-close"
                            });
                            return Ok(false);
                        }
                        if !self.menu.open {
                            self.menu.toggle();
                        }
                        self.menu.notice = crate::i18n::RESUME_TO_FINISH_FILE_ACCESS.into();
                        self.menu.touch();
                        self.neutral = true;
                        self.mouse_pulse = Default::default();
                        extra = Pad::empty();
                    }
                    Event::Window {
                        win_event: WindowEvent::FocusLost,
                        ..
                    } => {
                        self.capture
                            .release(self.canvas.window(), &self._sdl.mouse());
                        self.focus = false;
                        self.neutral = true;
                        self.speed.cancel();
                        self.taps = Taps::default();
                        taps = Taps::default();
                        self.mouse_pulse = Default::default();
                        extra = Pad::empty();
                        self.clicked = false;
                        self.toggle_map = false;
                        self.stop_turning();
                        self.map_drag(false);
                    }
                    Event::Window {
                        win_event: WindowEvent::FocusGained,
                        ..
                    } => self.focus = true,
                    Event::GamepadRemapped { which, .. }
                        if self.pad.as_ref().and_then(|p| p.id().ok()) == Some(which) =>
                    {
                        self.refresh_legends()
                    }
                    Event::GamepadAdded { .. } | Event::GamepadRemoved { .. } => {
                        if !self.pad.as_ref().is_some_and(Gamepad::connected) {
                            self.speed.cancel();
                            taps.controller = Pad::empty();
                            self.taps.controller = Pad::empty();
                        }
                        self.reconnect();
                    }
                    Event::KeyDown {
                        keycode: Some(key),
                        repeat: false,
                        ..
                    } => match key {
                        Keycode::Return if self.naming => self.typed.push('\n'),
                        Keycode::F11 => {
                            let target = if self.pending_fullscreen.is_some() {
                                !self.menu.prefs.full_screen()
                            } else {
                                !self.fullscreen()
                            };
                            self.request_fullscreen(target)?;
                            self.menu.prefs.set_fullscreen(target);
                            self.menu.dirty = true;
                            self.menu.flush();
                        }
                        Keycode::F9 => {
                            self.muted = !self.muted;
                            self.menu.prefs.mute = self.muted;
                            self.menu.dirty = true;
                            self.menu.flush();
                            if let Some(stream) = &self.sound {
                                stream.set_gain(self.menu.prefs.gain())?
                            }
                        }
                        _ => {
                            if let (Some(s), Some(req)) = (&mut self.text, request) {
                                match key {
                                    Keycode::Backspace => {
                                        s.pop();
                                    }
                                    Keycode::Return if req.accepts(s) => {
                                        self.confirm_text = req.buttons.len().checked_sub(1)
                                    }
                                    Keycode::Escape if req.buttons.len() > 1 => {
                                        self.confirm_text = Some(0)
                                    }
                                    _ => {}
                                }
                            }
                        }
                    },
                    Event::TextInput { text, .. } if self.naming && !self.menu.open => self
                        .typed
                        .extend(text.chars().filter(|v| !v.is_control()).take(8)),
                    Event::TextInput { text, .. } => {
                        if let (Some(s), Some(req)) = (&mut self.text, request) {
                            for c in text.chars().filter(|c| !c.is_control()) {
                                if s.encode_utf16().count() + c.len_utf16() <= req.max_length {
                                    s.push(c)
                                }
                            }
                        }
                    }
                    Event::MouseMotion { x, y, .. }
                    | Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x,
                        y,
                        ..
                    } => {
                        let last = self.pointer;
                        self.pointer = self
                            .overlay_fit
                            .layout(
                                self.canvas.window().size(),
                                self.overlay_aspect,
                                self.overlay_edges,
                            )
                            .point(x, y);
                        if matches!(event, Event::MouseButtonDown { .. }) {
                            self.clicked = true;
                            self.turning = self.pointer.is_some_and(|(x, y)| {
                                self.field_keys
                                    .visible_hit(x, y, self.compact_field)
                                    .is_none()
                            });
                            self.dragging = self.pointer.is_some_and(|(x, y)| {
                                (192.0..1088.0).contains(&x) && (110.0..588.0).contains(&y)
                            });
                        } else if let (Some((x, y)), Some((px, py))) = (self.pointer, last) {
                            if self.dragging {
                                self.drag.0 += x - px;
                                self.drag.1 += y - py;
                            }
                            if self.turning {
                                self.turn += x - px;
                            }
                        }
                    }
                    Event::MouseButtonUp {
                        mouse_btn: MouseButton::Left,
                        ..
                    } => {
                        self.dragging = false;
                        self.turning = false;
                    }
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Right,
                        ..
                    } => extra |= Pad::B,
                    Event::MouseWheel { y, .. } if y.abs() > 0.01 => {
                        extra |= if y > 0. { Pad::UP } else { Pad::DOWN }
                    }
                    _ => {}
                }
            }
            self.sync_fullscreen()?;
            if self.focus || self.bounded {
                break;
            }
            self.pause_audio()?;
            std::thread::sleep(Duration::from_millis(30));
            self.deadline = Instant::now();
        }
        self.input = if request.is_some() || !self.input_focus.ready(self.canvas.window()) {
            InputState::default()
        } else {
            self.read_pad()
        };
        // Don't emit a guest Select or a second tap when the HUD changes.
        if self.scale_button {
            self.scale_button = self.input.buttons.contains(Pad::SELECT);
            self.input.buttons.remove(Pad::SELECT);
        }
        if self.neutral || !self.focus || self.naming || request.is_some() {
            self.scale_tap = false;
            self.taps = Taps::default();
        } else {
            self.input.buttons = self.taps.sample(taps, self.input.buttons);
        }
        if !extra.is_empty() {
            self.mouse_pulse = (extra, 4)
        }
        if self.mouse_pulse.1 > 0 && request.is_none() {
            self.input.buttons |= self.mouse_pulse.0;
            self.mouse_pulse.1 -= 1;
        }
        let keys = self.events.keyboard_state();
        let available = self.field_camera
            && self.focus
            && !self.neutral
            && !self.menu.open
            && !self.menu.replaying
            && !self.naming
            && request.is_none()
            && !self.menu.pad_prompts
            && self.input.c_stick_x.hypot(self.input.c_stick_y) <= 0.18
            && !self.toggle_map
            && !self.inspect_controls()
            && !self.input.buttons.contains(Pad::Y)
            && !keys.is_scancode_pressed(Key::F2)
            && !keys.is_scancode_pressed(Key::LAlt)
            && !keys.is_scancode_pressed(Key::RAlt);
        let (motion, pressed) = self.capture.finish(
            self.canvas.window(),
            &self._sdl.mouse(),
            self.menu.prefs.camera,
            available,
            self.field_keys == crate::map::FieldKeys::Walking,
        );
        self.motion = motion;
        self.input.buttons |= pressed;
        if motion.captured {
            self.pointer = None;
            self.clicked = false;
            self.stop_turning();
            self.map_drag(false);
        }
        if self.neutral {
            self.neutral = self.menu.open || !self.input.buttons.is_empty();
            self.input = InputState::default();
            self.clicked = false;
            self.stop_turning();
            self.map_drag(false);
            self.toggle_map = false;
        }
        self.peek = self.events.keyboard_state().is_scancode_pressed(Key::F2);
        if self.menu.open || self.naming || request.is_some() || !self.focus || self.menu.replaying
        {
            self.speed.cancel();
            self.speed.block_trigger(
                self.pad
                    .as_ref()
                    .is_some_and(|p| p.axis(Axis::TriggerRight) > 13107),
            );
        }
        if self.speed.update(&self.menu.prefs) {
            self.deadline = Instant::now();
            self.pause_audio()?;
            if let Some(stream) = &self.sound {
                stream.clear()?;
                set_frequency(stream, self.speed.ratio())?;
            }
        }
        Ok(true)
    }
    pub fn interpolate(&self) -> bool {
        // At 2x the title already supplies a fresh image every 1/60 s.
        self.speed.ratio() < 2.
    }
    pub fn pause_audio(&mut self) -> Result<()> {
        self.playback.reset_clock();
        self.cadence.recovery = Duration::ZERO;
        if self.playback.playing {
            if let Some(stream) = &self.sound {
                stream.pause()?;
            }
            self.playback.playing = false;
        }
        Ok(())
    }
    pub fn push_audio(&mut self, samples: &[[i16; 2]]) -> Result<()> {
        let Some(stream) = &self.sound else {
            return Ok(());
        };
        // Apocalypse can consume up to three times the guest sample
        // rate. Keep the extra headroom only while fast-forwarding.
        let extra = if self.speed.boosted() { PREBUFFER } else { 0 };
        self.audio_frames +=
            self.playback
                .push_audio(stream, samples, self.speed.ratio(), extra, false)?;
        Ok(())
    }
    pub fn draw_frame(&mut self, _frame: u64, dump: bool, movie: bool, started: Instant) -> bool {
        self.playback.films += movie as u64;
        let draw = if self.speed.boosted() {
            self.speed.draw(self.deadline, dump)
        } else {
            self.playback.draw(
                started.saturating_duration_since(self.deadline - self.playback.lead),
                dump || self.presented == 0,
            )
        };
        if draw {
            self.playback.movie = movie;
            self.playback.started = (!self.speed.boosted()).then_some(started);
        }
        draw
    }
    pub fn playback_summary(&self) {
        let p = &self.playback;
        println!(
            "playback movie_ticks={} late_skips={} audio_refills={} audio_dropped_samples={}",
            p.films, p.skipped, p.starved, p.discarded
        );
    }
    pub fn game_size(&self, aspect: f32) -> Result<(u32, u32)> {
        Ok(presenter::pixel_size(viewport(
            self.canvas.output_size()?,
            aspect,
        )))
    }
    pub(crate) fn target<'a, 't>(
        &'a mut self,
        creator: &'t TextureCreator<WindowContext>,
        pictures: &'a mut Pictures<'t>,
        size: (u32, u32),
    ) -> Result<Option<zakuro_gpu::PresentImage<'a>>> {
        presenter::target(
            &mut self.canvas,
            &self.shared,
            creator,
            &mut pictures.composed,
            size,
        )
    }
    pub fn present<'a>(
        &mut self,
        creator: &'a TextureCreator<WindowContext>,
        pictures: &mut Pictures<'a>,
        overlay: &mut Option<Texture<'a>>,
        ui: &crate::ui::Ui,
        composited: bool,
        rgba: &[u8],
        w: u32,
        h: u32,
        aspect: f32,
    ) -> Result<()> {
        if composited || !rgba.is_empty() {
            pictures.last_composed = composited && self.shared.is_some();
        }
        self.canvas.set_draw_color(Color::RGB(5, 9, 11));
        self.canvas.clear();
        let surface = if pictures.last_composed {
            &mut pictures.composed
        } else {
            &mut pictures.normal
        };
        if !rgba.is_empty() {
            if surface.as_ref().is_none_or(|t| {
                let q = t.texture.query();
                q.width != w || q.height != h
            }) {
                *surface = Some(presenter::surface(creator, self.shared.clone(), (w, h))?);
            }
            let image = surface.as_mut().unwrap();
            image.finish();
            image.texture.update(None, rgba, w as usize * 4)?;
        }
        let out = self.canvas.output_size()?;
        self.overlay_aspect = if self.menu.open { 16. / 9. } else { aspect };
        self.overlay_edges = ui.edges;
        self.overlay_fit = ui.fit;
        let (canvas, layout, kx) = ui.output(out, self.overlay_aspect);
        if let Some(t) = surface.as_ref().map(|frame| &frame.texture) {
            let size = t.query();
            let main = viewport(out, aspect);
            let crop = self.playback.movie.then(|| {
                let [x, y, w, h] = crate::film::crop(size.width, size.height, aspect);
                FRect::new(x, y, w, h)
            });
            self.canvas.copy(t, crop, main)?;
        }
        if ui.active && !composited {
            let (cw, ch) = (canvas.width(), canvas.height());
            let replace = overlay.as_ref().is_none_or(|tex| {
                let q = tex.query();
                q.width != cw || q.height != ch
            });
            if replace {
                self.overlay_revision = ui.generation.wrapping_sub(1);
                let layer = creator.create_texture_streaming(PixelFormat::RGBA32, cw, ch)?;
                // tiny-skia stores premultiplied RGBA. SDL's ordinary Blend would darken translucent edges twice.
                let blended = unsafe {
                    sdl3::sys::render::SDL_SetTextureBlendMode(
                        layer.raw(),
                        sdl3::sys::blendmode::SDL_BLENDMODE_BLEND_PREMULTIPLIED,
                    )
                };
                if !blended {
                    return Err(sdl3::get_error().into());
                }
                *overlay = Some(layer);
            }
            let layer = overlay.as_mut().unwrap();
            if self.overlay_revision != ui.generation {
                let pitch = cw as usize * 4;
                if let Some(regions) = ui
                    .damage()
                    .filter(|_| !replace && self.overlay_revision.wrapping_add(1) == ui.generation)
                {
                    for [l, t, r, b] in regions {
                        let rect = sdl3::rect::Rect::new(l as i32, t as i32, r - l, b - t);
                        let start = t as usize * pitch + l as usize * 4;
                        layer.update(rect, &canvas.data()[start..], pitch)?;
                    }
                } else {
                    layer.update(None, canvas.data(), pitch)?;
                }
                self.overlay_revision = ui.generation;
            }
            let (alpha, dy) = ui.presentation();
            let a = (alpha * 255.).round() as u8;
            layer.set_alpha_mod(a);
            layer.set_color_mod(a, a, a);
            let k = layout.scale;
            for (start, rows, top) in layout.bands() {
                let y0 = start * ch / crate::ui::H;
                let y1 = (start + rows) * ch / crate::ui::H;
                if y1 <= y0 {
                    continue;
                }
                for (col, width, left) in layout.columns() {
                    let x0 = col * cw / crate::ui::W;
                    let x1 = (col + width) * cw / crate::ui::W;
                    let src = FRect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32);
                    let dst = FRect::new(left, top + dy * k, width as f32 * kx, rows as f32 * k);
                    self.canvas.copy(layer, src, dst)?;
                }
            }
        }
        self.speed.indicator(&mut self.canvas, out.1)?;
        // Phase the submit, not just the start of each emulated VBlank.
        // The real and intermediate pictures have very different costs.
        let ready = Instant::now();
        if self.presented == 0 {
            self.deadline = ready;
        }
        if !self.unpaced && !self.speed.boosted() && ready < self.deadline {
            std::thread::sleep(self.deadline - ready);
        }
        let submit = Instant::now();
        self.canvas.present();
        #[cfg(target_os = "linux")]
        if !self.speed.boosted() {
            self.cadence.align_submit(
                &self.canvas,
                &mut self.deadline,
                self.presented < 24,
                Duration::MAX,
            );
        }
        let done = Instant::now();
        self.playback.record_present(ready, submit, done);
        if let Some(started) = self.playback.started.take() {
            if self.fifo {
                self.deadline = self.cadence.fifo_deadline(
                    &self.playback,
                    self.deadline,
                    started,
                    submit,
                    done,
                );
            }
            let work = ready.duration_since(started);
            self.playback.observe(work + done.duration_since(submit));
            self.playback.prepare(work);
        }
        self.presented += 1;
        Ok(())
    }
    // A confirmation can repaint the file list on the input tick,
    // navigation can rebuild the preview a logic tick later.
    pub fn expect_navigation(&mut self, input: &InputState, files: bool) {
        if !self.fifo || self.speed.boosted() {
            return;
        }
        if !input.buttons.is_empty()
            || input.touch.is_some()
            || input.circle_x.abs().max(input.circle_y.abs()) > 0.4
        {
            self.playback.navigating = 4;
        }
        // File previews can change asynchronously as a slot is read.
        // Keep idle inventory and Camp on their measured input latency.
        if files
            && self
                .canvas
                .output_size()
                .is_ok_and(|(w, h)| u64::from(w) * u64::from(h) >= 6_000_000)
        {
            self.playback.lead = self.playback.lead.max(Duration::from_millis(11));
        }
    }

    pub fn ready_for_art(&self) -> bool {
        self.sampling()
            && !self.playback.low
            && self.deadline.saturating_duration_since(Instant::now()) > Duration::from_millis(11)
    }
    pub fn spare_time(&self) -> Duration {
        if self.unpaced || self.speed.boosted() || self.playback.low {
            Duration::ZERO
        } else {
            (self.deadline + STEP - self.playback.lead).saturating_duration_since(Instant::now())
        }
    }
    pub fn pace(&mut self, transition: bool) {
        // The first visible picture after a load often needs a new set
        // of textures and a full overlay upload. Allow a tick of work
        // through that transition, then return to the measured lead.
        if transition && self.fifo && !self.speed.boosted() {
            self.playback.lead = STEP;
        }
        let step = if self.speed.boosted() {
            self.cadence.pending = 0;
            self.speed.step()
        } else {
            self.cadence.advance() + self.cadence.recover(spare_time(self.playback.reserve))
        };
        self.deadline += step;
        let now = Instant::now();
        if now.saturating_duration_since(self.deadline) > step * 3 {
            self.cadence.recovery = Duration::ZERO;
            self.deadline = now
        } else {
            let lead = if self.playback.navigating > 0 && !self.speed.boosted() {
                self.playback.navigating -= 1;
                STEP
            } else {
                self.playback.lead
            };
            let poll = self.deadline - lead;
            if now < poll {
                std::thread::sleep(poll - now);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_recovery_is_bounded_by_time_and_audio() {
        let mut cadence = Cadence::new(60.);
        cadence.recovery = STEP;
        assert_eq!(cadence.recover(spare_time(Some(STEP * 2))), Duration::ZERO);
        let mut recovered = Duration::ZERO;
        for _ in 0..100 {
            let amount = cadence.recover(spare_time(Some(STEP * 3)));
            assert!(amount <= Duration::from_micros(250));
            recovered += amount;
        }
        assert_eq!(recovered, STEP);
        assert_eq!(cadence.recovery, Duration::ZERO);
    }

    #[test]
    fn fifo_stall_does_not_build_a_queue_of_late_input() {
        let due = Instant::now();
        let late = due + STEP * 3;
        assert_eq!(after_present(due, late, late + STEP, spare_time(None)), due);
        assert_eq!(after_present(due, due, due + STEP, spare_time(None)), due);
        assert_eq!(after_present(due, due, late, spare_time(None)) + STEP, late);
        assert_eq!(
            after_present(due, due, late, spare_time(Some(STEP * 3))),
            due + STEP
        );
        assert_eq!(after_present(due, due, late, spare_time(Some(STEP))), due);
    }
    #[test]
    fn analog_deadzone_and_diagonal() {
        assert_eq!(stick(0.12, -0.09), (0., 0.));
        let (x, y) = stick(1., -1.);
        assert!((x.hypot(y) - 1.).abs() < 1e-6);
        assert_eq!(x, -y)
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.menu.flush();
    }
}

#[cfg(test)]
#[test]
fn desktop_options_round_trip() -> crate::Result<()> {
    let Some(path) = crate::developer_env("TEST_GAME") else {
        return Ok(());
    };
    let data = tempfile::tempdir()?;
    let mut prefs = crate::preferences::Preferences::default();
    prefs.ui_locale = crate::developer_env("TEST_LOCALE")
        .unwrap_or_else(|| "en".into())
        .into_string()
        .map_err(|_| "Invalid test locale")?;
    let mut host = Desktop::open_game(
        &prefs,
        data.path(),
        true,
        presenter::Renderer::Upload,
        false,
    )?;
    let title = zakuro_fs::Title::load(std::path::Path::new(&path))?;
    let mut ui = crate::ui::Ui::new(
        data.path(),
        &title,
        &Default::default(),
        false,
        &Default::default(),
        &prefs.ui_locale,
    )?;
    let memory = zakuro_core::memory::Memory::new(false, 0x4000);
    if let Some(out) = crate::developer_env("TEST_CAPTURES") {
        use crate::preferences::{Direction::*, Page};
        let mut m = Menu::new(prefs.clone(), data.path().to_owned());
        let root = std::path::Path::new(&out);
        m.toggle();
        for _ in 0..4 {
            m.action(Up);
        }
        ui.options(&m, &memory);
        ui.canvas.save_png(root.join("ui-scale.png"))?;
        m.action(Down);
        m.action(Right);
        assert_eq!(m.prefs.filter, crate::preferences::Filter::Lcd);
        m.action(Right);
        assert_eq!(m.prefs.filter, crate::preferences::Filter::Crt);
        ui.resize((1920, 1080), 16. / 9.);
        ui.options(&m, &memory);
        ui.canvas.save_png(root.join("presets.png"))?;
        m.action(Down);
        m.action(Accept);
        assert_eq!(m.page, Page::Custom);
        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
            ui.resize((w, h), 16. / 9.);
            ui.options(&m, &memory);
            assert_eq!((ui.canvas.width(), ui.canvas.height()), (w, h));
            let first = ui.canvas.data().to_owned();
            ui.invalidate();
            ui.options(&m, &memory);
            assert!(ui.canvas.data() == first);
            ui.canvas.save_png(root.join(format!("custom-{h}.png")))?;
        }
        ui.resize((1280, 720), 16. / 9.);
        m.action(Back);
        m.action(Up);
        m.action(Up);
        m.action(Up);
        m.action(Accept);
        assert_eq!(m.page, Page::Languages);
        ui.options(&m, &memory);
        ui.canvas.save_png(root.join("languages.png"))?;
        m.action(Back);
        if let Some(seed) = crate::developer_env("TEST_G2_USER") {
            let name = crate::saves::slot_file(0);
            let dest = data.path().join("user").join(&name);
            std::fs::create_dir_all(dest.parent().unwrap())?;
            std::fs::copy(std::path::Path::new(&seed).join(&name), dest)?;
            crate::saves::backup(data.path())?;
            m.row = 10;
            m.action(Accept);
            m.action(Down);
            m.action(Accept);
            assert_eq!(m.page, Page::Restore);
            ui.options(&m, &memory);
            ui.canvas.save_png(root.join("preview.png"))?;
        }
        ui.invalidate();
    }
    let queue = host._sdl.event()?;
    let creator = host.canvas.texture_creator();
    let mut surface = Pictures::default();
    let mut overlay = None;
    let key = |k| {
        queue.push_event(Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Keycode::from_scancode(k, sdl3::keyboard::Mod::empty(), true),
            scancode: Some(k),
            keymod: sdl3::keyboard::Mod::empty(),
            repeat: false,
            which: 0,
            raw: 0,
        })
    };
    for (i, keys) in [
        vec![Key::F1, Key::Down, Key::Down, Key::Left],
        vec![
            Key::Down,
            Key::Down,
            Key::Down,
            Key::Down,
            Key::Return,
            Key::Return,
            Key::H,
        ],
        vec![
            Key::Right,
            Key::Down,
            Key::Down,
            Key::Down,
            Key::Down,
            Key::Return,
            Key::Z,
            Key::T,
        ],
    ]
    .into_iter()
    .enumerate()
    {
        for k in keys {
            key(k)?;
        }
        assert!(host.poll(None)?);
        assert!(host.menu.open);
        ui.options(&host.menu, &memory);
        let first = ui.canvas.data().to_owned();
        ui.invalidate();
        ui.options(&host.menu, &memory);
        assert!(ui.canvas.data() == first, "warm repaint changed page {i}");
        host.present(
            &creator,
            &mut surface,
            &mut overlay,
            &ui,
            false,
            &[],
            0,
            0,
            16. / 9.,
        )?;
        if let Some(out) = crate::developer_env("TEST_CAPTURES") {
            ui.canvas
                .save_png(std::path::Path::new(&out).join(format!("options-{i}.png")))?;
        }
    }
    key(Key::F1)?;
    assert!(host.poll(None)?);
    assert!(!host.menu.open);
    // Synthetic SDL events carry a press without changing the live
    // keyboard array. The new binding must survive either guest phase.
    key(Key::H)?;
    for down in [true, true, false] {
        assert!(host.poll(None)?);
        assert_eq!(host.input.buttons.contains(Pad::A), down);
    }
    key(Key::Down)?;
    assert!(host.poll(None)?);
    key(Key::Up)?;
    assert!(host.poll(None)?);
    assert_eq!(host.input.buttons, Pad::UP);
    key(Key::F1)?;
    assert!(host.poll(None)?);
    assert!(host.menu.open && host.input.buttons.is_empty());
    key(Key::F1)?;
    assert!(host.poll(None)?);
    assert!(!host.menu.open && host.input.buttons.is_empty());
    // The pause shortcut uses the same visible Resume action as F1.
    queue.push_event(Event::MouseButtonDown {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mouse_btn: MouseButton::Right,
        clicks: 1,
        x: 0.,
        y: 0.,
    })?;
    key(Key::F6)?;
    assert!(host.poll(None)?);
    assert!(host.menu.open && host.menu.row == 0);
    key(Key::Return)?;
    for _ in 0..5 {
        assert!(host.poll(None)?);
        assert!(!host.menu.open && host.input.buttons.is_empty());
    }
    for open in [true, false] {
        key(Key::F6)?;
        assert!(host.poll(None)?);
        assert_eq!(host.menu.open, open);
    }
    let loaded = crate::preferences::Preferences::load(data.path())?;
    assert_eq!(loaded.volume, 95);
    assert_eq!(loaded.keyboard["Confirm"], "H");
    assert_eq!(loaded.keyboard["Move forward"], "T");
    assert_eq!(host.menu.movement(|k| k == Key::T), (0., 1.));
    let layout =
        crate::ui::layout::Layout::new(host.canvas.window().size(), host.overlay_aspect, false);
    let (x, y) = (
        layout.left + 640. * layout.scale,
        layout.top + 360. * layout.scale,
    );
    let (dx, dy) = (42. * layout.scale, -13. * layout.scale);
    queue.push_event(Event::MouseButtonDown {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x,
        y,
    })?;
    let motion = || Event::MouseMotion {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mousestate: sdl3::mouse::MouseState::from_sdl_state(1),
        x: x + dx,
        y: y + dy,
        xrel: dx,
        yrel: dy,
    };
    queue.push_event(motion())?;
    assert!(host.poll(None)?);
    assert!((host.turn_delta() - 42.).abs() < 0.01);
    let delta = host.map_drag(true);
    assert!(
        (delta.0 - 42.).abs() < 0.01 && (delta.1 + 13.).abs() < 0.01,
        "{delta:?}"
    );
    assert_eq!(host.map_drag(true), (0., 0.));
    queue.push_event(Event::MouseButtonUp {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: x + dx,
        y: y + dy,
    })?;
    assert!(host.poll(None)?);
    assert!(!host.dragging);
    if let Some(source) = crate::developer_env("TEST_SAVES") {
        for path in (0..5).map(crate::saves::slot_file) {
            let target = data.path().join("user").join(&path);
            std::fs::create_dir_all(target.parent().unwrap())?;
            std::fs::copy(std::path::Path::new(&source).join(&path), target)?;
        }
        crate::saves::backup(data.path())?;
        key(Key::F1)?;
        for _ in 0..10 {
            key(Key::Down)?;
        }
        for k in [Key::Return, Key::Down, Key::Return] {
            key(k)?;
        }
        assert!(host.poll(None)?);
        assert_eq!(host.menu.page, crate::preferences::Page::Restore);
        assert_eq!(host.menu.row, 0);
        assert!(host.menu.preview.as_ref().unwrap().iter().all(|e|matches!(e,crate::saves::Preview::Header(h) if crate::data::Slot::read(&memory,h).valid)));
        ui.options(&host.menu, &memory);
        if let Some(out) = crate::developer_env("TEST_CAPTURES") {
            ui.canvas
                .save_png(std::path::Path::new(&out).join("restore.png"))?;
        }
        key(Key::F1)?;
        assert!(host.poll(None)?);
    }
    if host.pad.is_none() {
        let mut menu = Menu::new(Default::default(), data.path().to_owned());
        menu.toggle();
        menu.page = crate::preferences::Page::Buttons;
        menu.pad_prompts = true;
        crate::pad::check_labels(
            host.controllers.as_ref().unwrap(),
            &mut menu,
            &mut ui,
            &memory,
        )?;
        if let Some(out) = crate::developer_env("TEST_CAPTURES") {
            use crate::preferences::Direction::*;
            menu.page = crate::preferences::Page::Speed;
            menu.row = 2;
            menu.touch();
            ui.resize((1280, 720), 16. / 9.);
            for name in ["trigger-off", "trigger-hold", "trigger-toggle"] {
                ui.options(&menu, &memory);
                ui.canvas
                    .save_png(std::path::Path::new(&out).join(format!("{name}.png")))?;
                menu.action(Accept);
                menu.action(Up);
            }
        }
        virtual_pad_round_trip(&mut host)?;
    }
    host.menu.busy = true;
    queue.push_event(Event::Window {
        timestamp: 0,
        window_id: host.canvas.window().id(),
        win_event: WindowEvent::CloseRequested,
    })?;
    queue.push_event(Event::Quit { timestamp: 0 })?;
    assert!(host.poll(None)?);
    assert!(host.menu.open && host.menu.notice == crate::i18n::RESUME_TO_FINISH_FILE_ACCESS);
    key(Key::Return)?;
    assert!(host.poll(None)?);
    assert!(!host.menu.open);
    host.menu.busy = false;
    queue.push_event(Event::Quit { timestamp: 0 })?;
    assert!(!host.poll(None)?);
    Ok(())
}

#[cfg(test)]
fn virtual_pad_round_trip(host: &mut Desktop) -> crate::Result<()> {
    use sdl3::joystick::{JoystickType, VirtualJoystickDescription};
    let hub = host._sdl.joystick()?;
    let connect = || {
        hub.attach_virtual_joystick(
            VirtualJoystickDescription::new()
                .joystick_type(JoystickType::Gamepad)
                .with_axis(Axis::LeftX)
                .with_axis(Axis::LeftY)
                .with_axis(Axis::RightX)
                .with_axis(Axis::RightY)
                .with_axis(Axis::TriggerLeft)
                .with_axis(Axis::TriggerRight)
                .with_button(Button::North)
                .with_button(Button::West)
                .with_button(Button::Back)
                .with_button(Button::Guide)
                .with_button(Button::Start)
                .with_button(Button::LeftStick)
                .with_button(Button::South)
                .with_button(Button::East)
                .with_button(Button::RightStick),
        )
    };
    let first = connect()?;
    let stick = hub.open(first.id())?;
    assert!(host.poll(None)?);
    assert_eq!(host.pad.as_ref().unwrap().id()?, first.id());
    stick.set_virtual_axis(0, 26000)?;
    assert!(host.poll(None)?);
    assert!(host.input.circle_x > 0.65, "axis={}", host.input.circle_x);
    assert!(host.menu.pad_prompts);
    stick.set_virtual_button(0, true)?;
    assert!(host.poll(None)?);
    assert!(host.input.buttons.contains(Pad::A));
    stick.set_virtual_button(0, false)?;
    assert!(host.poll(None)?);
    assert!(host.input.buttons.contains(Pad::A));
    assert!(host.poll(None)?);
    assert!(!host.input.buttons.contains(Pad::A));
    let rt = Axis::TriggerRight as u32;
    stick.set_virtual_axis(rt, 32767)?;
    assert!(host.poll(None)?);
    assert!(
        host.input.buttons.contains(Pad::ZR) && !host.speed.boosted(),
        "axis={} buttons={:?}",
        host.pad.as_ref().unwrap().axis(Axis::TriggerRight),
        host.input.buttons
    );
    stick.set_virtual_axis(rt, -32768)?;
    assert!(host.poll(None)?);
    host.menu.prefs.speed_trigger = true;
    for toggle in [false, true] {
        host.menu.prefs.speed_toggle = toggle;
        for (value, active) in [
            (32767, true),
            (20000, true),
            (-32768, toggle),
            (32767, !toggle),
            (-32768, false),
        ] {
            stick.set_virtual_axis(rt, value)?;
            assert!(host.poll(None)?);
            assert_eq!(host.speed.boosted(), active);
            assert!(!host.input.buttons.contains(Pad::ZR));
        }
    }
    stick.set_virtual_axis(rt, 32767)?;
    assert!(host.poll(None)? && host.speed.boosted());
    for open in [true, false] {
        stick.set_virtual_button(Button::LeftStick as u32, true)?;
        assert!(host.poll(None)?);
        assert_eq!(host.menu.open, open);
        assert!(!host.speed.boosted());
        stick.set_virtual_button(Button::LeftStick as u32, false)?;
        assert!(host.poll(None)?);
    }
    stick.set_virtual_axis(rt, 30000)?;
    assert!(host.poll(None)? && !host.speed.boosted());
    stick.set_virtual_axis(rt, -32768)?;
    assert!(host.poll(None)?);
    let second = connect()?;
    let spare = hub.open(second.id())?;
    assert!(host.poll(None)?);
    spare.set_virtual_button(Button::Back as u32, true)?;
    assert!(host.poll(None)?);
    assert!(!host.toggle_map);
    drop(stick);
    drop(first);
    assert!(host.poll(None)?);
    assert_eq!(host.pad.as_ref().unwrap().id()?, second.id());
    assert_eq!(host.input.circle_x, 0.);
    assert!(!host.input.buttons.contains(Pad::A));
    spare.set_virtual_button(1, true)?;
    assert!(host.poll(None)?);
    assert!(host.input.buttons.contains(Pad::B));
    spare.set_virtual_button(1, false)?;
    assert!(host.poll(None)?);
    host.menu.page = crate::preferences::Page::Buttons;
    host.menu.row = 0;
    host.menu.listening = true;
    host.menu.remap(None, Some(Button::East));
    assert_eq!(host.menu.buttons[0], Button::East);
    host.menu.prefs.write(&host.menu.data)?;
    let restored = Menu::new(crate::preferences::Preferences::load(&host.menu.data)?, host.menu.data.clone());
    assert_eq!(restored.buttons, host.menu.buttons);
    spare.set_virtual_button(1, true)?;
    assert!(host.poll(None)?);
    assert!(host.input.buttons.contains(Pad::A));
    assert!(!host.input.buttons.contains(Pad::B));
    spare.set_virtual_button(1, false)?;
    assert!(host.poll(None)?);
    // A tap spans the next poll, just like the default South binding.
    assert!(host.input.buttons.contains(Pad::A));
    assert!(host.poll(None)?);
    assert!(!host.input.buttons.contains(Pad::A));
    drop(spare);
    drop(second);
    assert!(host.poll(None)?);
    assert!(host.input.buttons.is_empty() && host.pad.is_none() && !host.menu.pad_prompts);
    Ok(())
}

#[cfg(test)]
const TEST_USER_FILES: [&str; 6] = [
    "savedata/000400000019A200/sdds4game1.sav",
    "savedata/000400000019A200/sdds4game98.sav",
    "savedata/000400000019A200.format",
    "extdata/00000000000019A2.format",
    "extdata/shared/00000000F000000B/gamecoin.dat",
    "extdata/shared/00000000F000000B.format",
];

#[cfg(test)]
fn guest_test_options(
    dir: &tempfile::TempDir,
    seed: &std::path::Path,
) -> crate::Result<crate::Options> {
    use crate::preferences::Preferences;
    std::fs::create_dir_all(dir.path().join("user/extdata/00000000000019A2"))?;
    for path in TEST_USER_FILES {
        let dest = dir.path().join("user").join(&path);
        std::fs::create_dir_all(dest.parent().unwrap())?;
        std::fs::copy(seed.join(&path), dest)?;
    }
    let mut prefs = Preferences::default();
    prefs.jp_donor = Some(
        crate::developer_env("TEST_DONOR")
            .ok_or("Missing DAGDA_TEST_DONOR")?
            .into(),
    );
    prefs.resolution = 1;
    prefs.interpolation = false;
    let options = crate::Options {
        game: crate::developer_env("TEST_GAME")
            .ok_or("Missing DAGDA_TEST_GAME")?
            .into(),
        dlc: None,
        dlc_error: None,
        remember_game: false,
        data: dir.path().to_owned(),
        resolution: 1,
        interpolate: false,
        aspect: prefs.ratio()?,
        console: false,
        headless: false,
        replay: None,
        record: None,
        raw_replay: false,
        clock: Some(4002434418345),
        frames: Some(1840),
        dump: Default::default(),
        profile: None,
        safe_mode: false,
        manage_mods: false,
        verify: false,
        trace: true,
        prefs,
    };
    Ok(options)
}

#[cfg(test)]
fn steps_up_to_languages(menu: &Menu) -> usize {
    let rows = menu.rows();
    let index = rows
        .iter()
        .position(|(label, _)| label == crate::i18n::LANGUAGES)
        .expect("Languages in the F1 menu");
    rows.len() - index
}

/// Real SDL events, guest playback and in-process reboots. Run explicitly with
/// DAGDA_TEST_GAME, DAGDA_TEST_DONOR and DAGDA_TEST_G2_USER. Never open a live user profile.
#[test]
#[ignore = "requires both original games and SDL video"]
fn language_restart_cycle() -> crate::Result<()> {
    use crate::preferences::{Page, Preferences};
    let dir = tempfile::tempdir()?;
    let seed = std::path::PathBuf::from(
        crate::developer_env("TEST_G2_USER").ok_or("Missing DAGDA_TEST_G2_USER")?,
    );
    let options = guest_test_options(&dir, &seed)?;
    let mut pass = 0;
    let mut step = 0;
    let mut clips = Vec::new();
    let read = || std::fs::read_to_string(dir.path().join("audio.tsv"));
    crate::run_with(options, |frame, host, options, _| {
        if frame == 1 {
            assert_eq!(options.prefs.voice_locale, ["en", "ja", "en"][pass]);
        }
        host.hold_forward = (1354..1451).contains(&frame);
        if [396, 742, 769, 823, 853, 915, 1025, 1055].contains(&frame) {
            let k = if frame == 396 {
                Key::Escape
            } else {
                Key::Return
            };
            host._sdl.event()?.push_event(Event::KeyDown {
                timestamp: 0,
                window_id: 0,
                keycode: sdl3::keyboard::Keycode::from_scancode(
                    k,
                    sdl3::keyboard::Mod::empty(),
                    true,
                ),
                scancode: Some(k),
                keymod: sdl3::keyboard::Mod::empty(),
                repeat: false,
                which: 0,
                raw: 0,
            })?;
        }
        if frame != 1800 || pass == 2 {
            return Ok(());
        }
        let mut open;
        let keys: &[Key] = match step {
            0 => {
                open = vec![Key::F1];
                open.resize(1 + steps_up_to_languages(&host.menu), Key::Up);
                open.extend([Key::Return, Key::Down]);
                &open
            }
            1 => {
                assert_eq!(host.menu.page, Page::Languages);
                assert_eq!(host.menu.row, 1);
                &[Key::Right, Key::Up, Key::Up]
            }
            2 => {
                assert_eq!(host.menu.row, 5);
                assert_eq!(host.menu.staged.voice_locale, ["ja", "en"][pass]);
                clips.push(read()?);
                if let Some(out) = crate::developer_env("TEST_CAPTURES") {
                    std::fs::write(
                        std::path::Path::new(&out).join(format!("switch-{pass}.tsv")),
                        &clips[pass],
                    )?;
                }
                pass += 1;
                &[Key::Return]
            }
            _ => unreachable!(),
        };
        let queue = host._sdl.event()?;
        for &k in keys {
            queue.push_event(Event::KeyDown {
                timestamp: 0,
                window_id: 0,
                keycode: sdl3::keyboard::Keycode::from_scancode(
                    k,
                    sdl3::keyboard::Mod::empty(),
                    true,
                ),
                scancode: Some(k),
                keymod: sdl3::keyboard::Mod::empty(),
                repeat: false,
                which: 0,
                raw: 0,
            })?;
        }
        step = (step + 1) % 3;
        Ok(())
    })?;
    assert_eq!(pass, 2);
    assert_eq!(Preferences::load(dir.path())?.voice_locale, "en");
    let last = read()?;
    let samples = |s: &str| s.lines().take(1670).map(str::to_owned).collect::<Vec<_>>();
    let a = samples(&clips[0]);
    assert_eq!(a.len(), 1670);
    let delta = a
        .iter()
        .zip(samples(&last))
        .filter(|(x, y)| **x != *y)
        .count();
    println!("english_delta={delta}");

    println!(
        "movie_frames={}",
        a.iter()
            .filter(|x| x.split_whitespace().nth(1) == Some("1"))
            .count()
    );
    let changed = a
        .iter()
        .zip(samples(&clips[1]))
        .filter(|(x, y)| **x != *y)
        .count();
    println!("restart_audio_frames={} changed={changed}", a.len());
    if let Some(out) = crate::developer_env("TEST_CAPTURES") {
        for (i, trace) in [&clips[0], &clips[1], &last].into_iter().enumerate() {
            std::fs::write(
                std::path::Path::new(&out).join(format!("switch-{i}.tsv")),
                trace,
            )?;
        }
    }
    assert_eq!(delta, 0);
    assert!(changed > 0);
    for path in TEST_USER_FILES {
        assert!(
            std::fs::read(seed.join(path))? == std::fs::read(dir.path().join("user").join(path))?,
            "save changed: {path}"
        );
    }
    Ok(())
}

/// Capture menus from the active title and its loaded tables, including
/// failure before the first guest instruction. No live profile is touched.
#[test]
#[ignore = "requires original games, G2 seed, SDL video and a capture directory"]
fn localized_guest_menus() -> crate::Result<()> {
    use crate::preferences::{Direction::*, Page};
    let env_path = |key| crate::developer_env(key).map(std::path::PathBuf::from);
    let dir = tempfile::tempdir()?;
    let seed = env_path("TEST_G2_USER").ok_or("Missing test seed")?;
    let out = env_path("TEST_CAPTURES").ok_or("Missing output path")?;
    let mut options = guest_test_options(&dir, &seed)?;
    let locale = crate::developer_env("TEST_LOCALE")
        .ok_or("Missing test locale")?
        .into_string()
        .map_err(|_| "Invalid test locale")?;
    options.prefs.ui_locale = locale.clone();
    options.prefs.text_locale = locale.clone();
    if locale == "ja" {
        options.prefs.voice_locale = locale;
    } else {
        options.profile = env_path("TEST_PROFILE");
    }
    let broken = crate::developer_env("TEST_BROKEN").is_some();
    if broken {
        let invalid = dir.path().join("broken.cia");
        std::fs::write(&invalid, [0; 512])?;
        options.prefs.jp_donor = Some(invalid);
        options.prefs.voice_locale = "ja".into();
        options.frames = None;
    } else {
        options.frames = Some(801);
    }
    let mut stage = 0;
    crate::run_with(options, |frame, host, _, ui| {
        if !broken && frame == 396 {
            host._sdl.event()?.push_event(Event::KeyDown {
                timestamp: 0,
                window_id: 0,
                keycode: Some(sdl3::keyboard::Keycode::Escape),
                scancode: Some(Key::Escape),
                keymod: sdl3::keyboard::Mod::empty(),
                repeat: false,
                which: 0,
                raw: 0,
            })?;
        }
        if !broken && frame != 800 {
            return Ok(());
        }
        let m = &mut host.menu;
        if broken {
            assert_eq!(frame, 1);
            match stage {
                0 => assert_eq!(m.page, Page::ModFailure),
                1 => {
                    ui.canvas.save_png(out.join("recovery.png"))?;
                    m.action(Down);
                    m.action(Down);
                    m.action(Accept);
                    assert_eq!(m.page, Page::Languages);
                }
                2 => {
                    host._sdl
                        .event()?
                        .push_event(Event::Quit { timestamp: 0 })?;
                }
                _ => unreachable!(),
            }
        } else {
            match stage {
                0 => {
                    m.toggle();
                    for _ in 0..steps_up_to_languages(m) {
                        m.action(Up);
                    }
                    m.action(Accept);
                    assert_eq!(m.page, Page::Languages);
                }
                1 => {
                    ui.canvas.save_png(out.join("active-languages.png"))?;
                    m.action(Back);
                    m.row = 10;
                    m.action(Accept);
                    m.action(Down);
                    m.action(Accept);
                    assert_eq!(m.page, Page::Restore);
                }
                2 => {
                    ui.canvas.save_png(out.join("active-preview.png"))?;
                    m.toggle();
                }
                _ => unreachable!(),
            }
        }
        stage += 1;
        Ok(())
    })?;
    assert_eq!(stage, 3);
    for name in TEST_USER_FILES {
        assert!(
            std::fs::read(seed.join(name))? == std::fs::read(dir.path().join("user").join(name))?
        );
    }
    Ok(())
}

// Record an accepted request only. Save I/O can defer a close, and a
// settings restart returns through the same polling interface as a quit.
fn stop_reason(reason: &'static str) {
    eprintln!("desktop_stop={reason}");
    ::mido::support::backend("desktop-stop", reason);
}
