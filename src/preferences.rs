//! Host options are consumed outside the emulated clock. A settings edit
//! never touches the game's options, save slots or replay input stream.
mod import;
mod textures;
use crate::{projection, Result};
use sdl3::{gamepad::Button, keyboard::Scancode as Key};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub use textures::Screen as TextureScreen;
use zakuro_core::services::hid::PadState as Pad;

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub voice_locale: String,
    pub text_locale: String,
    pub ui_locale: String,
    pub movie_policy: String,
    pub jp_donor: Option<PathBuf>,
    pub resolution: u32,
    pub filter: Filter,
    /// Display RGB gain in tenths (10 through 13).
    pub filter_gain: u8,
    pub sharpness: u8,
    pub ui_scale: u8,
    pub filter_scene: bool,
    pub filter_actors: bool,
    pub filter_ui: bool,
    pub aspect: String,
    pub fullscreen: bool,
    pub follow_launcher: bool,
    pub interpolation: bool,
    #[serde(flatten)]
    pub camera: mido::camera::Settings,
    pub speed_tenths: u8,
    pub speed_toggle: bool,
    pub speed_trigger: bool,
    pub volume: u8,
    pub mute: bool,
    pub keyboard: BTreeMap<String, String>,
    pub gamepad: BTreeMap<String, String>,
    #[serde(flatten)]
    extra: BTreeMap<String, toml::Value>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            voice_locale: "en".into(),
            text_locale: "en".into(),
            ui_locale: "en".into(),
            movie_policy: "auto".into(),
            jp_donor: None,
            resolution: 2,
            filter: Filter::Off,
            filter_gain: 10,
            sharpness: 0,
            ui_scale: 90,
            filter_scene: true,
            filter_actors: true,
            filter_ui: false,
            aspect: "16:9".into(),
            fullscreen: false,
            follow_launcher: true,
            interpolation: true,
            camera: Default::default(),
            speed_tenths: 20,
            speed_toggle: false,
            speed_trigger: false,
            volume: 100,
            mute: false,
            keyboard: BTreeMap::new(),
            gamepad: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}
#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[repr(u32)]
pub enum Filter {
    Off = 0,
    Lcd = 1,
    Crt = 2,
}
impl Filter {
    const ALL: [Self; 3] = [Self::Off, Self::Lcd, Self::Crt];
    fn label(self) -> &'static str {
        use crate::i18n::*;
        match self {
            Self::Off => OFF,
            Self::Lcd => LCD_STYLE,
            Self::Crt => CRT_STYLE,
        }
    }
    fn preset(self) -> &'static str {
        use crate::i18n::*;
        match self {
            Self::Off => NATIVE_HD,
            Self::Lcd => HANDHELD_LCD,
            Self::Crt => RETRO_CRT,
        }
    }
}
impl Preferences {
    pub fn layers(&self) -> u32 {
        self.filter_scene as u32 | (self.filter_actors as u32) << 1 | (self.filter_ui as u32) << 2
    }
    pub fn filtered(&self) -> bool {
        (self.filter != Filter::Off || self.sharpness != 0 || self.filter_gain != 10)
            && self.layers() != 0
    }
    fn select_style(&mut self, style: Filter) {
        if style == Filter::Off {
            self.filter_gain = 10
        } else if self.filter == Filter::Off {
            self.filter_gain = 11
        }
        self.filter = style;
    }
    fn preset(&mut self, style: Filter) {
        self.filter = style;
        self.sharpness = 0;
        self.filter_gain = if style == Filter::Off { 10 } else { 11 };
        self.filter_scene = true;
        self.filter_actors = true;
        self.filter_ui = false;
    }
    fn preset_label(&self) -> &'static str {
        if self.sharpness == 0
            && ((self.filter == Filter::Off && self.filter_gain == 10)
                || (self.filter != Filter::Off && self.filter_gain == 11 && self.layers() == 3))
        {
            self.filter.preset()
        } else {
            crate::i18n::CUSTOM_FILTER
        }
    }
}
const SPEEDS: [u8; 3] = [15, 20, 30];
pub const RATIOS: [(&str, f32); 4] = [
    ("5:3", projection::BASE),
    ("16:9", projection::WIDE),
    ("21:9", projection::ULTRA),
    ("16:10", projection::TALL),
];
pub fn parse_ratio(name: &str) -> Option<f32> {
    RATIOS.iter().find_map(|&(k, v)| (k == name).then_some(v))
}
impl Preferences {
    pub fn full_screen(&self) -> bool {
        self.fullscreen
            || (self.follow_launcher
                && std::env::var("RECOMPLAUNCHER_MODE").as_deref() == Ok("bigpicture"))
    }
    pub fn set_fullscreen(&mut self, enabled: bool) {
        self.fullscreen = enabled;
        self.follow_launcher = false;
    }
    pub fn ratio(&self) -> Result<f32> {
        parse_ratio(&self.aspect).ok_or_else(|| "Invalid aspect in settings.toml".into())
    }
    pub fn load(data: &Path) -> Result<Self> {
        let path = data.join("settings.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        let source = fs::read_to_string(&path)?;
        let mut v: Self =
            toml::from_str(&source).map_err(|e| format!("{}: {e}", path.display()))?;
        v.ratio()?;
        v.resolution = v.resolution.clamp(1, 4);
        if v.filter != Filter::Off
            && !toml::from_str::<toml::Table>(&source)?.contains_key("filter_gain")
        {
            v.filter_gain = 11;
        }
        v.filter_gain = v.filter_gain.clamp(10, 13);
        v.sharpness = v.sharpness.min(100);
        v.ui_scale = v.ui_scale.clamp(70, 100);
        v.volume = v.volume.min(100);
        v.camera.mouse_sensitivity = v.camera.mouse_sensitivity.clamp(10, 300);
        if !SPEEDS.contains(&v.speed_tenths) {
            v.speed_tenths = Self::default().speed_tenths;
        }
        Ok(v)
    }
    fn stage(&self, data: &Path) -> Result<tempfile::NamedTempFile> {
        fs::create_dir_all(data)?;
        let mut tmp = tempfile::NamedTempFile::new_in(data)?;
        tmp.write_all(toml::to_string_pretty(self)?.as_bytes())?;
        tmp.as_file().sync_all()?;
        Ok(tmp)
    }
    pub fn write(&self, data: &Path) -> Result<()> {
        self.stage(data)?.persist(data.join("settings.toml"))?;
        Ok(())
    }
    pub fn gain(&self) -> f32 {
        if self.mute {
            0.
        } else {
            self.volume as f32 / 100.
        }
    }
}
pub const ACTIONS: [(&str, Pad, Key, Button); 13] = [
    ("Confirm", Pad::A, Key::Return, Button::South),
    ("Back", Pad::B, Key::Escape, Button::East),
    ("Extra", Pad::X, Key::I, Button::North),
    ("Camp", Pad::Y, Key::Tab, Button::West),
    ("L", Pad::L, Key::Q, Button::LeftShoulder),
    ("R", Pad::R, Key::E, Button::RightShoulder),
    ("Start", Pad::START, Key::F, Button::Start),
    ("Select", Pad::SELECT, Key::R, Button::Back),
    ("Mapper", Pad::ZL, Key::M, Button::RightStick),
    ("Up", Pad::UP, Key::Up, Button::DPadUp),
    ("Down", Pad::DOWN, Key::Down, Button::DPadDown),
    ("Left", Pad::LEFT, Key::Left, Button::DPadLeft),
    ("Right", Pad::RIGHT, Key::Right, Button::DPadRight),
];
// Mapper is a host-only edge event. Other bindings are polled as held buttons.
pub const MAPPER: usize = 8;
pub fn held_actions() -> impl Iterator<Item = (usize, Pad)> {
    ACTIONS
        .iter()
        .enumerate()
        .filter_map(|(i, a)| (i != MAPPER).then_some((i, a.1)))
}

const MOVEMENT: [(&str, Key); 4] = [
    ("Move forward", Key::W),
    ("Move back", Key::S),
    ("Move left", Key::A),
    ("Move right", Key::D),
];
const KEY_COUNT: usize = ACTIONS.len() + MOVEMENT.len();
fn default_key(i: usize) -> (&'static str, Key) {
    if let Some(&(s, _, key, _)) = ACTIONS.get(i) {
        (s, key)
    } else {
        MOVEMENT[i - ACTIONS.len()]
    }
}

/// Shared by SDL pointer input and the native settings overlay.
pub struct Rows {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub per_column: usize,
    pub columns: usize,
    count: usize,
}
impl Rows {
    pub fn layout(page: Page, count: usize) -> Self {
        let columns = if page == Page::Keys { 2 } else { 1 };
        let per_column = count.div_ceil(columns);
        let w = if columns == 2 { 505 } else { 668 };
        let h = if per_column > 16 {
            30
        } else if per_column > 15 {
            32
        } else if per_column > 13 {
            34
        } else if per_column > 10 {
            38
        } else {
            49
        };
        Self {
            x: 639 - w * columns as i32 / 2,
            y: 377 - per_column as i32 * h / 2
                + if matches!(page, Page::Restore | Page::Import) {
                    138
                } else {
                    0
                },
            w,
            h,
            per_column,
            columns,
            count,
        }
    }
    pub fn position(&self, i: usize) -> (i32, i32) {
        (
            self.x + (i / self.per_column) as i32 * self.w,
            self.y + (i % self.per_column) as i32 * self.h,
        )
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let col = ((x.floor() as i32 - self.x).div_euclid(self.w)) as usize;
        let row = ((y.floor() as i32 - self.y).div_euclid(self.h)) as usize;
        if col >= self.columns || row >= self.per_column {
            return None;
        }
        let i = col * self.per_column + row;
        (i < self.count).then_some(i)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Main,
    Camera,
    Speed,
    Custom,
    Style,
    Gain,
    Languages,
    Keys,
    Buttons,
    Mods,
    Textures(TextureScreen),
    ModFailure,
    ApplyMods,
    Restart,
    Backups,
    Sources,
    Import,
    Restore,
    Quit,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Restart {
    Game,
    Choose,
    Mods,
    Restore(String),
    Import(Box<crate::saves::emulator::Import>),
}

const BACKUP_PAGE: usize = 7;
fn timestamp(id: &str) -> String {
    id.split_once('-')
        .and_then(|(s, _)| s.parse::<i64>().ok())
        .map(|ns| {
            chrono::DateTime::from_timestamp_nanos(ns)
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d    %H:%M:%S%.3f")
                .to_string()
        })
        .unwrap_or_else(|| crate::i18n::UNKNOWN_DATE.into())
}
pub struct Menu {
    pub prefs: Preferences,
    pub staged: Preferences,
    pub pick_donor: bool,
    pub pick_save: bool,
    pub pick_mod: bool,
    sources: import::Sources,
    pub data: PathBuf,
    pub open: bool,
    pub row: usize,
    pub page: Page,
    pub listening: bool,
    pub keys: [Key; KEY_COUNT],
    pub buttons: [Button; ACTIONS.len()],
    pub dirty: bool,
    pub revision: u64,
    pub notice: String,
    pub restart: Option<Restart>,
    pub busy: bool,
    pub isolated: bool,
    pub replaying: bool,
    pub legends: crate::pad::Legends,
    pub pad_prompts: bool,
    pub mods: crate::mods::Selection,
    pub textures: textures::Manager,
    recovering: bool,
    backups: Vec<String>,
    pub preview: Option<[crate::saves::Preview; 5]>,
    offset: usize,
    selected: usize,
}
impl Menu {
    fn binding_count(&self) -> usize {
        if self.page == Page::Keys {
            self.keys.len()
        } else {
            self.buttons.len()
        }
    }
    pub fn movement(&self, down: impl Fn(Key) -> bool) -> (f32, f32) {
        let held = |i: usize| down(self.keys[ACTIONS.len() + i]) as i8;
        ((held(3) - held(2)) as f32, (held(0) - held(1)) as f32)
    }
    pub fn new(prefs: Preferences, data: PathBuf) -> Self {
        let keys = std::array::from_fn(|i| {
            let (s, k) = default_key(i);
            prefs
                .keyboard
                .get(s)
                .and_then(|s| Key::from_name(s))
                .unwrap_or(k)
        });
        let buttons = ACTIONS.map(|(s, _, _, b)| {
            prefs
                .gamepad
                .get(s)
                .and_then(|s| Button::from_string(s))
                .unwrap_or(b)
        });
        Self {
            staged: prefs.clone(),
            pick_donor: false,
            pick_save: false,
            pick_mod: false,
            sources: Default::default(),
            prefs,
            data,
            open: false,
            row: 0,
            page: Page::Main,
            listening: false,
            keys,
            buttons,
            dirty: false,
            revision: 1,
            notice: String::new(),
            restart: None,
            busy: false,
            isolated: false,
            replaying: false,
            legends: Default::default(),
            pad_prompts: false,
            mods: Default::default(),
            textures: Default::default(),
            recovering: false,
            backups: vec![],
            preview: None,
            offset: 0,
            selected: 0,
        }
    }
    pub fn finish_mods(&mut self, mut batch: mido::mods::transaction::Batch) -> crate::Result<()> {
        if self.dirty && !self.isolated {
            self.prefs
                .stage(&self.data)
                .and_then(|tmp| batch.publish(&self.data.join("settings.toml"), tmp))
                .map_err(|e| {
                    log::warn!("Settings: {e}");
                    crate::i18n::COULD_NOT_WRITE_SETTINGS
                })?;
        }
        batch.finish()?;
        self.dirty = false;
        Ok(())
    }

    pub fn save_pending(&mut self) -> crate::Result<()> {
        if self.dirty && !self.isolated {
            self.prefs.write(&self.data).map_err(|e| {
                log::warn!("Settings: {e}");
                crate::i18n::COULD_NOT_WRITE_SETTINGS
            })?;
            self.dirty = false;
        }
        Ok(())
    }
    pub fn flush(&mut self) {
        if let Err(e) = self.save_pending() {
            log::warn!("Settings: {e}");
            self.notice = crate::i18n::COULD_NOT_WRITE_SETTINGS.into();
        }
    }
    pub fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn install_mods(&mut self, mods: crate::mods::Selection) {
        self.mods = mods;
        if self.mods.failure().is_some() {
            self.recovering = true;
            self.toggle();
        }
    }
    pub fn toggle(&mut self) {
        if matches!(self.page, Page::Textures(_)) {
            self.close_textures()
        }
        // F1 and the left stick can back out of editing. Neither should
        // silently start a session with a different set of packages.
        if self.recovering {
            self.mods.reset();
            self.open = true;
            self.page = Page::ModFailure;
            self.row = 0;
            self.notice.clear();
            self.touch();
            return;
        }
        self.mods.reset();
        self.sources = Default::default();
        self.open = !self.open;
        self.notice.clear();
        self.listening = false;
        self.page = Page::Main;
        self.row = 0;
        self.touch();
        self.flush()
    }
    fn refresh_backups(&mut self) {
        self.backups = crate::saves::list(&self.data)
            .map(|v| v.into_iter().rev().collect())
            .unwrap_or_else(|e| {
                log::warn!("Backup list: {e}");
                self.notice = crate::i18n::CANNOT_READ_BACKUPS.into();
                vec![]
            });
        self.offset = 0;
        self.row = 0;
    }
    pub fn speed_hint(&self) -> &'static str {
        match (
            self.pad_prompts,
            self.prefs.speed_trigger,
            self.prefs.speed_toggle,
        ) {
            (true, false, _) => crate::i18n::TRIGGER_OFF,
            (true, true, false) => crate::i18n::TRIGGER_HOLD,
            (true, true, true) => crate::i18n::TRIGGER_TOGGLE,
            (false, _, _) if self.row == 2 => crate::i18n::TRIGGER_HINT,
            _ => crate::i18n::SPEED_HINT,
        }
    }
    pub fn rows(&self) -> Vec<(String, String)> {
        let p = &self.prefs;
        fn on(b: bool) -> String {
            if b { crate::i18n::ON } else { crate::i18n::OFF }.into()
        }
        let speed = || format!("{:.1}×", p.speed_tenths as f32 / 10.);
        match self.page {
            Page::Main => vec![
                (crate::i18n::RESUME.into(), String::new()),
                (crate::i18n::FULLSCREEN.into(), on(p.full_screen())),
                (
                    crate::i18n::MASTER_VOLUME.into(),
                    if p.mute {
                        crate::i18n::MUTED.into()
                    } else {
                        format!("{}%", p.volume)
                    },
                ),
                (crate::i18n::RESOLUTION.into(), format!("{}x", p.resolution)),
                (crate::i18n::ASPECT_RATIO.into(), p.aspect.clone()),
                (crate::i18n::FRAME_INTERPOLATION.into(), on(p.interpolation)),
                (
                    crate::i18n::KEYBOARD.into(),
                    crate::i18n::CHANGE_KEYS.into(),
                ),
                (
                    crate::i18n::CONTROLLER.into(),
                    crate::i18n::CHANGE_BUTTONS.into(),
                ),
                (
                    crate::i18n::MODS.into(),
                    if !self.mods.editable() && self.mods.failure().is_none() {
                        crate::i18n::TEXTURE_PACKS.into()
                    } else {
                        self.mods.summary()
                    },
                ),
                (crate::i18n::RESTART_GAME.into(), String::new()),
                (
                    crate::i18n::SAVE_BACKUPS.into(),
                    crate::i18n::IMPORT_SAVES.into(),
                ),
                (crate::i18n::QUIT_GAME.into(), String::new()),
                (
                    crate::i18n::LANGUAGES.into(),
                    crate::i18n::language(&p.ui_locale),
                ),
                (crate::i18n::CAMERA.into(), p.camera.mode().into()),
                (crate::i18n::UI_SCALE.into(), format!("{}%", p.ui_scale)),
                (crate::i18n::DISPLAY_PRESET.into(), p.preset_label().into()),
                (crate::i18n::CUSTOM_FILTER.into(), ">".into()),
                (crate::i18n::GAME_SPEED.into(), speed()),
            ],
            Page::Camera => vec![
                (crate::i18n::CAMERA.into(), p.camera.mode().into()),
                (
                    crate::i18n::CAMERA_SENSITIVITY.into(),
                    format!("{}%", p.camera.mouse_sensitivity),
                ),
                (
                    crate::i18n::CAMERA_INVERT.into(),
                    on(p.camera.invert_mouse_y),
                ),
            ],
            Page::Speed => vec![
                (crate::i18n::MULTIPLIER.into(), speed()),
                (
                    crate::i18n::SPEED_MODE.into(),
                    if p.speed_toggle {
                        crate::i18n::SPEED_TOGGLE
                    } else {
                        crate::i18n::SPEED_HOLD
                    }
                    .into(),
                ),
                (
                    crate::i18n::RIGHT_TRIGGER.into(),
                    if p.speed_trigger {
                        crate::i18n::GAME_SPEED
                    } else {
                        "ZR"
                    }
                    .into(),
                ),
            ],
            Page::Custom => vec![
                (crate::i18n::FILTER_STYLE.into(), p.filter.label().into()),
                (
                    crate::i18n::FILTER_GAIN.into(),
                    format!("{:.1}×", p.filter_gain as f32 / 10.),
                ),
                (crate::i18n::SCENE_LAYER.into(), on(p.filter_scene)),
                (crate::i18n::ACTOR_LAYER.into(), on(p.filter_actors)),
                (crate::i18n::UI_LAYER.into(), on(p.filter_ui)),
                (crate::i18n::SHARPNESS.into(), format!("{}%", p.sharpness)),
            ],
            Page::Style => Filter::ALL
                .map(|f| (f.label().into(), String::new()))
                .into(),
            Page::Gain => (10..=13)
                .map(|g| (format!("{:.1}×", g as f32 / 10.), String::new()))
                .collect(),
            Page::Languages => vec![
                (
                    crate::i18n::JAPANESE_DONOR.into(),
                    self.staged
                        .jp_donor
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| crate::i18n::CHOOSE_FILE.into()),
                ),
                (
                    crate::i18n::VOICE.into(),
                    crate::i18n::language(&self.staged.voice_locale),
                ),
                (
                    crate::i18n::MOVIES.into(),
                    crate::i18n::language(&self.staged.movie_policy),
                ),
                (
                    crate::i18n::GAME_TEXT.into(),
                    crate::i18n::language(&self.staged.text_locale),
                ),
                (
                    crate::i18n::PC_INTERFACE.into(),
                    crate::i18n::language(&self.staged.ui_locale),
                ),
                (crate::i18n::APPLY_AND_RESTART.into(), String::new()),
            ],
            Page::Keys | Page::Buttons => (0..self.binding_count())
                .map(|i| {
                    (
                        crate::i18n::binding(default_key(i).0).into(),
                        if self.listening && self.row == i {
                            "...".into()
                        } else if self.page == Page::Keys {
                            crate::i18n::binding(self.keys[i].name()).to_owned()
                        } else {
                            self.legends.name(self.buttons[i])
                        },
                    )
                })
                .chain([(crate::i18n::RESET_BINDINGS.into(), String::new())])
                .collect(),
            Page::ModFailure => vec![
                (
                    if self.mods.editable() {
                        crate::i18n::REVIEW_PACKAGES
                    } else {
                        crate::i18n::RETRY_PROFILE
                    }
                    .into(),
                    String::new(),
                ),
                (
                    crate::i18n::START_WITHOUT_MODS.into(),
                    crate::i18n::THIS_SESSION.into(),
                ),
                (crate::i18n::LANGUAGES.into(), String::new()),
                (crate::i18n::QUIT.into(), String::new()),
            ],
            Page::Mods => {
                let mut rows = self.mods.rows();
                if !self.recovering && self.mods.in_list() {
                    if !self.mods.editable()
                        && rows
                            .first()
                            .is_some_and(|v| v.0 == crate::i18n::APPLY_AND_RESTART)
                    {
                        rows.clear();
                    }
                    rows.push((crate::i18n::TEXTURE_PACKS.into(), String::new()));
                }
                rows
            }
            Page::Textures(s) => self.textures.rows(s),
            Page::ApplyMods => vec![
                (crate::i18n::GO_BACK.into(), String::new()),
                (crate::i18n::APPLY_MODS_AND_RESTART.into(), String::new()),
            ],
            Page::Restart => vec![
                (crate::i18n::GO_BACK.into(), String::new()),
                (crate::i18n::RESTART_WITHOUT_SAVING.into(), String::new()),
                (crate::i18n::CHOOSE_ANOTHER_GAME_FILE.into(), String::new()),
            ],
            Page::Backups => {
                let mut list = vec![(crate::i18n::BACK_UP_SAVE_FILES.into(), String::new())];
                let shown = self.backups.iter().skip(self.offset).take(BACKUP_PAGE);
                for id in shown {
                    let digest = id
                        .split_once('-')
                        .map(|(_, s)| &s[..10])
                        .unwrap_or_default();
                    list.push((timestamp(id), digest.into()));
                }
                if self.offset + BACKUP_PAGE < self.backups.len() {
                    list.push((crate::i18n::OLDER_BACKUPS.into(), String::new()));
                }
                if self.offset > 0 {
                    list.push((crate::i18n::NEWER_BACKUPS.into(), String::new()));
                }
                list.push((crate::i18n::IMPORT_SAVES.into(), "Citra / Azahar".into()));
                list
            }
            Page::Sources => self.source_rows(),
            Page::Import => vec![
                (crate::i18n::GO_BACK.into(), String::new()),
                (crate::i18n::IMPORT_AND_RESTART.into(), String::new()),
            ],
            Page::Restore => vec![
                (crate::i18n::GO_BACK.into(), String::new()),
                (
                    crate::i18n::RESTORE_AND_RESTART.into(),
                    timestamp(&self.backups[self.selected]),
                ),
            ],
            Page::Quit => vec![
                (crate::i18n::GO_BACK.into(), String::new()),
                (crate::i18n::QUIT_WITHOUT_SAVING.into(), String::new()),
            ],
        }
    }
    pub fn remap(&mut self, key: Option<Key>, button: Option<Button>) {
        if !self.listening || self.row >= self.binding_count() {
            return;
        }
        if key == Some(Key::Escape) || button == Some(Button::LeftStick) {
            self.listening = false;
            self.touch();
            return;
        }
        match self.page {
            Page::Keys => {
                let Some(k) = key else { return };
                if matches!(
                    k,
                    Key::F1
                        | Key::F2
                        | Key::F6
                        | Key::F9
                        | Key::F11
                        | Key::LShift
                        | Key::C
                        | Key::Z
                ) {
                    self.notice = crate::i18n::RESERVED_KEY.into();
                    self.touch();
                    return;
                }
                if let Some(i) = self.keys.iter().position(|a| *a == k) {
                    self.keys.swap(i, self.row)
                } else {
                    self.keys[self.row] = k
                }
                for i in 0..self.keys.len() {
                    let s = default_key(i).0;
                    self.prefs
                        .keyboard
                        .insert(s.to_string(), self.keys[i].name().to_owned());
                }
            }
            Page::Buttons => {
                let Some(b) = button else { return };
                if let Some(i) = self.buttons.iter().position(|a| *a == b) {
                    self.buttons.swap(i, self.row)
                } else {
                    self.buttons[self.row] = b
                }
                for (i, (s, _, _, _)) in ACTIONS.iter().enumerate() {
                    self.prefs
                        .gamepad
                        .insert(s.to_string(), self.buttons[i].string());
                }
            }
            _ => return,
        }
        self.listening = false;
        self.notice.clear();
        self.dirty = true;
        self.touch();
    }
    pub fn accept_mod_drop(&mut self, path: PathBuf) -> bool {
        if matches!(self.page, Page::Textures(_)) {
            return self.accept_texture_drop(path);
        }
        if self.busy
            || self.isolated
            || self.replaying
            || self.listening
            || self.recovering
            || !matches!(self.page, Page::Main | Page::Mods)
        {
            return false;
        }
        if !self.open {
            self.toggle();
        }
        self.page = Page::Mods;
        self.touch();
        self.notice.clear();
        self.row = 0;
        let result = self.mods.import_file(&self.data, path);
        self.package_result(result);
        true
    }
    pub fn poll_file(&mut self) {
        if self.open && self.page == Page::Mods {
            if let Some(result) = self.mods.poll_file() {
                self.touch();
                self.package_result(result);
            }
        }
    }

    fn package_result(&mut self, result: crate::Result<crate::mods::PackageAction>) {
        use crate::mods::PackageAction::*;
        match result {
            Ok(Focus(i)) => self.row = i,
            Ok(Apply) => {
                self.page = Page::ApplyMods;
                self.row = 0;
            }
            Ok(Picker) => self.pick_mod = true,
            Ok(Other(_)) if self.mods.changed() => self.notice = crate::i18n::PACK_PENDING.into(),
            Ok(Other(path)) => {
                if self.open_textures() {
                    self.import_textures(path);
                }
            }
            Ok(Extra(())) => self.notice = crate::i18n::PACK_NO_FILES.into(),
            Ok(Back) => {}
            Err(e) => self.notice = e.to_string(),
        }
    }

    pub fn action(&mut self, d: Direction) -> bool {
        use Direction::*;
        self.touch();
        self.notice.clear();
        let n = self.rows().len();
        if let Page::Textures(s) = self.page {
            if !matches!(d, Up | Down) {
                return self.texture_action(s, d);
            }
        }
        if self.page == Page::Mods && !matches!(d, Up | Down) {
            if d == Back && self.mods.in_list() {
                self.mods.reset();
            } else if self.mods.in_list() && !self.recovering && self.row + 1 == n {
                if d == Accept {
                    self.open_textures();
                }
                return false;
            } else {
                let result = self
                    .mods
                    .command(&self.data, self.row, d == Back, d == Accept);
                self.package_result(result);
                return false;
            }
        }
        let delta = if d == Left { -1 } else { 1 };
        match d {
            Up => self.row = (self.row + n - 1) % n,
            Down => self.row = (self.row + 1) % n,
            Left | Right if self.page == Page::Keys => {
                self.row = (self.row + Rows::layout(self.page, n).per_column) % n;
            }
            Back => {
                if self.page == Page::Main || (self.recovering && self.page != Page::ApplyMods) {
                    self.toggle()
                } else if matches!(self.page, Page::Style | Page::Gain) {
                    self.row = usize::from(self.page == Page::Gain);
                    self.page = Page::Custom;
                } else if self.page == Page::ApplyMods {
                    self.page = Page::Mods;
                    self.row = 0;
                } else if self.page == Page::Import {
                    self.page = Page::Sources;
                    self.row = 0;
                } else if self.page == Page::Sources {
                    self.page = Page::Backups;
                    self.sources = Default::default();
                    self.row = self.rows().len() - 1;
                } else if self.page == Page::Restore {
                    self.page = Page::Backups;
                    self.row = self.selected - self.offset + 1;
                } else {
                    self.row = match self.page {
                        Page::Camera => 13,
                        Page::Speed => 17,
                        Page::Custom => 16,
                        Page::Languages => 12,
                        Page::Keys => 6,
                        Page::Buttons => 7,
                        Page::Mods => 8,
                        Page::Restart => 9,
                        Page::Backups => 10,
                        _ => 11,
                    };
                    self.page = Page::Main;
                }
            }
            _ => match self.page {
                Page::Main => {
                    let p = &mut self.prefs;
                    match self.row {
                        0 if d == Accept => self.toggle(),
                        1 => p.set_fullscreen(!p.full_screen()),
                        2 => {
                            if d == Accept {
                                p.mute = !p.mute
                            } else {
                                p.mute = false;
                                p.volume = (i32::from(p.volume) + delta * 5).clamp(0, 100) as u8;
                            }
                        }
                        3 => {
                            p.resolution =
                                1 + (p.resolution as i32 - 1 + delta).rem_euclid(4) as u32
                        }
                        4 => {
                            let i = RATIOS.iter().position(|x| x.0 == p.aspect).unwrap_or(1);
                            p.aspect = RATIOS
                                [(i as i32 + delta).rem_euclid(RATIOS.len() as i32) as usize]
                                .0
                                .into();
                        }
                        5 => p.interpolation = !p.interpolation,
                        15 => {
                            p.preset(Filter::ALL[(p.filter as i32 + delta).rem_euclid(3) as usize]);
                            self.dirty = true;
                        }
                        14 => {
                            p.ui_scale = if d == Accept && p.ui_scale == 100 {
                                70
                            } else {
                                (p.ui_scale as i32 + delta * 5).clamp(70, 100) as u8
                            };
                            self.dirty = true;
                        }
                        13 if d == Accept => {
                            self.page = Page::Camera;
                            self.row = 0;
                        }
                        17 if d == Accept => {
                            self.page = Page::Speed;
                            self.row = 0;
                        }
                        16 if d == Accept => {
                            self.page = Page::Custom;
                            self.row = 0;
                        }
                        6..=12 if d == Accept => {
                            if self.isolated && matches!(self.row, 8 | 12) {
                                self.notice = crate::i18n::SAFE_MODE.into();
                                return false;
                            }
                            if matches!(self.row, 8..=10 | 12) && self.replaying {
                                self.notice = crate::i18n::UNAVAILABLE_DURING_REPLAY.into();
                                return false;
                            }
                            if self.row >= 8 && self.busy {
                                self.notice = crate::i18n::WAIT_UNTIL_FILE_ACCESS_FINISHES.into();
                                return false;
                            }
                            self.page = [
                                Page::Keys,
                                Page::Buttons,
                                Page::Mods,
                                Page::Restart,
                                Page::Backups,
                                Page::Quit,
                                Page::Languages,
                            ][self.row - 6];
                            if self.page == Page::Languages {
                                self.staged = self.prefs.clone();
                            }
                            self.row = 0;
                            if self.page == Page::Mods {
                                self.mods.reset();
                            }
                            if self.page == Page::Backups {
                                self.refresh_backups();
                            }
                        }
                        _ => return false,
                    }
                    if (1..=5).contains(&self.row) {
                        self.dirty = true;
                    }
                }
                Page::Camera => {
                    self.dirty = true;
                    match self.row {
                        0 => self.prefs.camera.free_camera = !self.prefs.camera.free_camera,
                        1 => self.prefs.camera.adjust(delta),
                        2 => self.prefs.camera.invert_mouse_y = !self.prefs.camera.invert_mouse_y,
                        _ => {}
                    }
                }
                Page::Speed => {
                    let p = &mut self.prefs;
                    match self.row {
                        0 => {
                            let i = SPEEDS
                                .iter()
                                .position(|v| *v == p.speed_tenths)
                                .unwrap_or(1);
                            p.speed_tenths =
                                SPEEDS[(i as i32 + delta).rem_euclid(SPEEDS.len() as i32) as usize];
                        }
                        1 => p.speed_toggle = !p.speed_toggle,
                        _ => p.speed_trigger = !p.speed_trigger,
                    }
                    self.dirty = true;
                }
                Page::Custom => {
                    let p = &mut self.prefs;
                    match self.row {
                        0 if d == Accept => {
                            self.page = Page::Style;
                            self.row = p.filter as usize;
                            return false;
                        }
                        1 if d == Accept => {
                            self.page = Page::Gain;
                            self.row = (p.filter_gain - 10) as usize;
                            return false;
                        }
                        0 => {
                            let next =
                                Filter::ALL[(p.filter as i32 + delta).rem_euclid(3) as usize];
                            p.select_style(next);
                        }
                        1 => {
                            p.filter_gain =
                                10 + (p.filter_gain as i32 - 10 + delta).rem_euclid(4) as u8
                        }
                        2 => p.filter_scene = !p.filter_scene,
                        3 => p.filter_actors = !p.filter_actors,
                        4 => p.filter_ui = !p.filter_ui,
                        5 => {
                            p.sharpness = if d == Accept && p.sharpness == 100 {
                                0
                            } else {
                                (p.sharpness as i32 + delta * 5).clamp(0, 100) as u8
                            }
                        }
                        _ => return false,
                    }
                    self.dirty = true;
                }
                Page::Style | Page::Gain if d == Accept => {
                    if self.page == Page::Style {
                        self.prefs.select_style(Filter::ALL[self.row]);
                        self.row = 0;
                    } else {
                        self.prefs.filter_gain = 10 + self.row as u8;
                        self.row = 1;
                    }
                    self.page = Page::Custom;
                    self.dirty = true;
                }
                Page::Style | Page::Gain => {}
                Page::Languages => {
                    if self.replaying || self.busy {
                        self.notice = crate::i18n::UNAVAILABLE_DURING_FILE_ACCESS_OR.into();
                        return false;
                    }
                    let (field, choices): (&mut String, &[&str]) = match self.row {
                        0 => {
                            self.pick_donor = d == Accept;
                            return false;
                        }
                        1 => (&mut self.staged.voice_locale, &["en", "ja"]),
                        2 => (&mut self.staged.movie_policy, &["auto", "en", "ja"]),
                        3 => (
                            &mut self.staged.text_locale,
                            &["en", "ja", "zh-Hans", "ko", "fr", "de", "es", "it"],
                        ),
                        4 => (&mut self.staged.ui_locale, &["en", "ja", "zh-Hans"]),
                        5 if d == Accept => {
                            if let Err(e) = self.staged.write(&self.data) {
                                self.notice = e.to_string();
                                return false;
                            }
                            self.prefs = self.staged.clone();
                            self.dirty = false;
                            self.restart = Some(Restart::Game);
                            return true;
                        }
                        _ => return false,
                    };
                    let i = choices.iter().position(|v| v == field).unwrap_or(0);
                    *field = choices[(i as i32 + delta).rem_euclid(choices.len() as i32) as usize]
                        .into();
                }
                Page::ModFailure if d == Accept => match self.row {
                    0 if self.mods.editable() => {
                        self.mods.reset();
                        self.page = Page::Mods;
                    }
                    0 => {
                        self.restart = Some(Restart::Game);
                        return true;
                    }
                    1 => {
                        self.recovering = false;
                        self.toggle();
                    }
                    2 => {
                        self.staged = self.prefs.clone();
                        self.page = Page::Languages;
                        self.row = 0;
                    }
                    _ => return true,
                },
                Page::Sources => self.source_action(d),
                Page::Import if d == Accept => {
                    return if self.row == 0 {
                        self.action(Back)
                    } else {
                        self.confirm_import()
                    };
                }
                Page::Backups if self.row + 1 == n && d == Accept => self.open_sources(),
                Page::Backups if d == Accept => {
                    let index = self.offset + self.row.saturating_sub(1);
                    if self.row == 0 {
                        match crate::saves::backup(&self.data) {
                            Ok(Some(_)) => {
                                self.notice = crate::i18n::SAVED_FILES_BACKED_UP.into();
                                self.refresh_backups();
                            }
                            Ok(None) => self.notice = crate::i18n::NO_SAVES_TO_BACK_UP_YET.into(),
                            Err(e) => {
                                log::warn!("Backup: {e}");
                                self.notice = crate::i18n::COULD_NOT_BACK_UP_SAVES.into();
                            }
                        }
                    } else if self.row <= BACKUP_PAGE && index < self.backups.len() {
                        self.preview = match crate::saves::preview(&self.data, &self.backups[index])
                        {
                            Ok(preview) => Some(preview),
                            Err(e) => {
                                log::warn!("Cannot preview backup: {e}");
                                None
                            }
                        };
                        self.selected = index;
                        self.page = Page::Restore;
                        self.row = 0;
                    } else {
                        if self.row == BACKUP_PAGE + 1
                            && self.offset + BACKUP_PAGE < self.backups.len()
                        {
                            self.offset += BACKUP_PAGE;
                        } else {
                            self.offset = self.offset.saturating_sub(BACKUP_PAGE);
                        }
                        self.row = 1;
                    }
                }
                Page::Quit | Page::Restart | Page::Restore | Page::ApplyMods if d == Accept => {
                    if self.row == 0 {
                        return self.action(Back);
                    }
                    if self.page == Page::Restore {
                        let name = &self.backups[self.selected];
                        if let Err(e) = crate::saves::check(&self.data, name) {
                            log::warn!("Backup: {e}");
                            self.notice = crate::i18n::BACKUP_IS_MISSING_OR_DAMAGED.into();
                            return false;
                        }
                        self.restart = Some(Restart::Restore(name.clone()));
                    } else if self.page == Page::Restart {
                        self.restart = Some(if self.row == 2 {
                            Restart::Choose
                        } else {
                            Restart::Game
                        });
                    } else if self.page == Page::ApplyMods {
                        self.restart = Some(Restart::Mods);
                        return true;
                    }
                    self.flush();
                    return true;
                }
                Page::Keys | Page::Buttons if d == Accept => {
                    if self.row < self.binding_count() {
                        self.listening = true;
                    } else {
                        if self.page == Page::Keys {
                            self.keys = std::array::from_fn(|i| default_key(i).1);
                            self.prefs.keyboard.clear();
                        } else {
                            self.buttons = ACTIONS.map(|a| a.3);
                            self.prefs.gamepad.clear();
                        }
                        self.dirty = true;
                    }
                }
                _ => {}
            },
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_is_confirmed_paged_and_checked_before_restart() -> Result<()> {
        use Direction::*;
        let tmp = tempfile::tempdir()?;
        let mut m = Menu::new(Preferences::default(), tmp.path().to_owned());
        let folder = tmp.path().join("user");
        fs::create_dir(&folder)?;
        for i in 0..9 {
            fs::write(folder.join("save"), [i])?;
            crate::saves::backup(tmp.path())?;
        }
        m.toggle();
        m.row = 10;
        m.busy = true;
        assert!(!m.action(Accept));
        assert_eq!(m.page, Page::Main);
        m.busy = false;
        m.action(Accept);
        assert_eq!(m.page, Page::Backups);
        m.row = 8;
        m.action(Accept);
        assert_eq!(m.offset, 7);
        m.action(Accept);
        assert_eq!(m.page, Page::Restore);
        assert!(!m.action(Accept));
        assert_eq!(m.page, Page::Backups);
        assert_eq!(m.row, 1);
        let first = m.backups[7].clone();
        fs::write(tmp.path().join("backups").join(&first).join("save"), [240])?;
        m.action(Accept);
        m.action(Down);
        assert!(!m.action(Accept));
        assert!(m.restart.is_none());
        m.action(Back);
        m.action(Down);
        m.action(Accept);
        m.action(Down);
        assert!(m.action(Accept));
        assert_eq!(m.restart, Some(Restart::Restore(m.backups[8].clone())));
        assert_eq!(fs::read(folder.join("save"))?, [8]);
        Ok(())
    }
    #[test]
    fn aspect_cycle_covers_the_launchers_options() -> Result<()> {
        let data = tempfile::tempdir()?;
        let mut menu = Menu::new(Preferences::default(), data.path().to_owned());
        menu.toggle();
        menu.row = 4;
        for (name, ratio) in RATIOS.iter().cycle().skip(2).take(RATIOS.len()) {
            menu.action(Direction::Right);
            menu.flush();
            let loaded = Preferences::load(data.path())?;
            assert_eq!(loaded.aspect, *name);
            assert_eq!(loaded.ratio()?, *ratio);
        }
        Ok(())
    }
    #[test]
    fn movement_can_swap_with_commands_and_reset_without_duplicates() -> Result<()> {
        use Direction::*;
        let tmp = tempfile::tempdir()?;
        let mut m = Menu::new(Preferences::default(), tmp.path().into());
        m.toggle();
        m.page = Page::Keys;
        m.action(Accept);
        m.remap(Some(Key::W), None);
        assert_eq!(m.movement(|k| k == Key::W), (0., 0.));
        assert_eq!(m.movement(|k| matches!(k, Key::Return | Key::D)), (1., 1.));
        assert_eq!(m.movement(|k| matches!(k, Key::Return | Key::S)), (0., 0.));
        m.toggle();
        let mut m = Menu::new(Preferences::load(tmp.path())?, tmp.path().into());
        assert_eq!(m.movement(|k| k == Key::Return), (0., 1.));
        m.toggle();
        m.page = Page::Keys;
        m.row = m.rows().len() - 1;
        m.action(Accept);
        assert!(m.prefs.keyboard.is_empty());
        assert_eq!(m.keys[0], Key::Return);
        assert_eq!(m.movement(|k| k == Key::W), (0., 1.));
        Ok(())
    }

    #[test]
    fn every_binding_has_a_distinct_on_screen_hit_region() {
        for (page, count) in [
            (Page::Keys, KEY_COUNT + 1),
            (Page::Buttons, ACTIONS.len() + 1),
        ] {
            let rows = Rows::layout(page, count);
            assert_eq!(rows.hit(rows.x as f32 - 1., rows.y as f32), None);
            for i in 0..count {
                let (x, y) = rows.position(i);
                assert!(x >= 0 && y >= 0 && x + rows.w <= 1280 && y + rows.h <= 720);
                assert_eq!(
                    rows.hit((x + rows.w / 2) as f32, (y + rows.h / 2) as f32),
                    Some(i)
                );
            }
        }
        assert_eq!(held_actions().count(), ACTIONS.len() - 1);
        assert!(held_actions().all(|(_, key)| key != Pad::ZL));
    }

    #[test]
    fn mapper_can_swap_keys_and_stick_clicks() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut menu = Menu::new(Preferences::default(), tmp.path().to_owned());
        menu.toggle();
        assert_eq!(ACTIONS[MAPPER].1, Pad::ZL);
        for page in [Page::Keys, Page::Buttons] {
            menu.page = page;
            menu.row = MAPPER;
            menu.action(Direction::Accept);
            menu.remap(Some(Key::I), Some(Button::North));
        }
        menu.toggle();
        let m = Menu::new(Preferences::load(tmp.path())?, tmp.path().to_owned());
        assert_eq!((m.keys[MAPPER], m.buttons[MAPPER]), (Key::I, Button::North));
        assert_eq!((m.keys[2], m.buttons[2]), (Key::M, Button::RightStick));
        Ok(())
    }
    #[test]
    fn game_picker_rejects_stale_paths_and_can_cancel_restart() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("missing.3ds");
        remember(tmp.path(), &path)?;
        assert!(recalled(tmp.path()).is_none());
        fs::write(&path, b"invalid")?;
        assert!(recalled(tmp.path()).is_none());
        if let Some(real) = crate::developer_env("TEST_GAME") {
            remember(tmp.path(), Path::new(&real))?;
            assert_eq!(recalled(tmp.path()), Some(std::path::absolute(real)?));
        }
        let mut menu = Menu::new(Preferences::default(), tmp.path().to_owned());
        menu.toggle();
        menu.row = 9;
        menu.action(Direction::Accept);
        menu.action(Direction::Up);
        assert!(menu.action(Direction::Accept));
        assert_eq!(menu.restart.take(), Some(Restart::Choose));
        assert!(menu.open);
        assert!(!menu.action(Direction::Back));
        assert_eq!(menu.page, Page::Main);
        Ok(())
    }
    #[test]
    fn persists_swap_and_preserves_extra_fields() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        fs::write(
            tmp.path().join("settings.toml"),
            "volume = 35\ncustom = 'abc'\n",
        )?;
        let mut menu = Menu::new(Preferences::load(tmp.path())?, tmp.path().to_owned());
        menu.toggle();
        menu.row = 6;
        menu.action(Direction::Accept);
        menu.action(Direction::Accept);
        menu.remap(Some(Key::I), None);
        menu.toggle();
        let v = Preferences::load(tmp.path())?;
        assert_eq!(v.keyboard["Confirm"], "I");
        assert_eq!(v.keyboard["Extra"], "Return");
        assert_eq!(v.volume, 35);
        assert_eq!(v.extra["custom"].as_str(), Some("abc"));
        Ok(())
    }
}

// Paths chosen in the interactive picker belong to the local machine.
// Keep them separate from portable settings, saves and mod profiles.
#[derive(Deserialize, Serialize)]
struct LocalGame {
    path: PathBuf,
}
pub fn remember(data: &Path, game: &Path) -> Result<()> {
    remember_path(data, "game.toml", game)
}
pub fn remember_dlc(data: &Path, path: Option<&Path>) -> Result<()> {
    if let Some(path) = path {
        return remember_path(data, "dlc.toml", path);
    }
    match fs::remove_file(data.join("dlc.toml")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub fn recalled_dlc(data: &Path) -> Result<Option<PathBuf>> {
    match fs::read_to_string(data.join("dlc.toml")) {
        Ok(s) => Ok(Some(toml::from_str::<LocalGame>(&s)?.path)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn remember_path(data: &Path, key: &str, game: &Path) -> Result<()> {
    let choice = LocalGame {
        path: std::path::absolute(game)?,
    };
    let mut tmp = tempfile::NamedTempFile::new_in(data)?;
    tmp.write_all(toml::to_string(&choice)?.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(data.join(key))?;
    Ok(())
}
pub fn recalled(data: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(data.join("game.toml")).ok()?;
    let game = toml::from_str::<LocalGame>(&raw).ok()?.path;
    (game.is_absolute() && game.is_file() && crate::engine::verify(&game).is_ok()).then_some(game)
}
pub fn select_game(locale: &str) -> Result<Option<PathBuf>> {
    let sdl = sdl3::init()?;
    let _video = sdl.video()?;
    let mut events = sdl.event_pump()?;
    picker(&mut events, None, Picker::Game, locale)
}
#[derive(Clone, Copy)]
pub enum Picker {
    Dlc,
    Game,
    Donor,
    Textures,
    Folder,
}
pub fn picker(
    events: &mut sdl3::EventPump,
    window: Option<&sdl3::video::Window>,
    kind: Picker,
    locale: &str,
) -> Result<Option<PathBuf>> {
    let dict = crate::i18n::Catalog::new(locale, Default::default());
    let donor_label = dict.get(crate::i18n::JAPANESE_DONOR);
    let zip_label = dict.get(crate::i18n::PACK_ZIP);
    let all = dict.get(crate::i18n::ALL_FILES);
    use sdl3::dialog::{show_open_file_dialog, DialogError, DialogFileFilter};
    let (tx, rx) = std::sync::mpsc::channel();
    let callback: sdl3::dialog::DialogCallback = Box::new(move |res, _| {
        let _ = tx.send(match res {
            Ok(paths) => Ok(paths.first().filter(|p| !p.as_os_str().is_empty()).cloned()),
            Err(DialogError::Canceled) => Ok(None),
            Err(e) => Err(e.to_string()),
        });
    });
    if matches!(kind, Picker::Folder) {
        sdl3::dialog::show_open_folder_dialog(None::<PathBuf>, false, window, callback);
    } else {
        let (name, pattern) = match kind {
            Picker::Dlc => ("USA DLC", "cia"),
            Picker::Game => ("SMT IV: Apocalypse (USA v2)", "3ds;cci"),
            Picker::Donor => (donor_label.as_ref(), "cia;3ds;cci"),
            Picker::Textures => (zip_label.as_ref(), "zip"),
            Picker::Folder => unreachable!(),
        };
        show_open_file_dialog(
            &[
                DialogFileFilter { name, pattern },
                DialogFileFilter {
                    name: &all,
                    pattern: "*",
                },
            ],
            None::<PathBuf>,
            false,
            window,
            callback,
        )
        .map_err(|e| e.to_string())?;
    }
    loop {
        events.pump_events();
        match rx.recv_timeout(std::time::Duration::from_millis(25)) {
            Ok(result) => return Ok(result?),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err("File picker disconnected".into())
            }
            Err(_) => {}
        }
    }
}

#[test]
fn languages_are_staged_and_require_idle_restart() {
    use Direction::*;
    let dir = tempfile::tempdir().unwrap();
    let mut menu = Menu::new(Preferences::default(), dir.path().into());
    menu.toggle();
    menu.row = 12;
    menu.replaying = true;
    assert!(!menu.action(Accept));
    assert_eq!(menu.page, Page::Main);
    menu.replaying = false;
    menu.action(Accept);
    menu.row = 1;
    menu.action(Right);
    assert_eq!(menu.prefs.voice_locale, "en");
    menu.row = 5;
    menu.busy = true;
    assert!(!menu.action(Accept));
    menu.busy = false;
    assert!(menu.action(Accept));
    assert_eq!(menu.restart, Some(Restart::Game));
    assert_eq!(Preferences::load(dir.path()).unwrap().voice_locale, "ja");
}

#[test]
fn menu_ui_scale_round_trips_independently_of_render_resolution() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut m = Menu::new(Preferences::load(dir.path())?, dir.path().to_owned());
    m.toggle();
    for _ in 0..4 {
        m.action(Direction::Up);
    }
    assert_eq!(m.rows()[m.row].1, "90%");
    m.action(Direction::Left);
    m.action(Direction::Left);
    m.flush();
    let saved = Preferences::load(dir.path())?;
    assert_eq!(saved.ui_scale, 80);
    assert_eq!(saved.resolution, 2);
    for _ in 0..6 {
        m.action(Direction::Right);
    }
    assert_eq!(m.prefs.ui_scale, 100);
    m.action(Direction::Accept);
    assert_eq!(m.prefs.ui_scale, 70);
    Ok(())
}
#[test]
fn independent_display_layers_and_legacy_settings() -> Result<()> {
    let old: Preferences = toml::from_str("volume=85")?;
    assert_eq!(old.filter, Filter::Off);
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("settings.toml"), "filter='crt'")?;
    assert_eq!(Preferences::load(dir.path())?.filter_gain, 11);
    let mut m = Menu::new(old, dir.path().to_owned());
    assert_eq!(m.rows().len(), 18);
    for style in Filter::ALL {
        m.prefs.preset(style);
        assert_eq!(m.prefs.layers(), 3);
        assert_eq!(
            m.prefs.filter_gain,
            if style == Filter::Off { 10 } else { 11 }
        );
        m.page = Page::Custom;
        for mask in 0..8 {
            m.prefs.filter_scene = mask & 1 != 0;
            m.prefs.filter_actors = mask & 2 != 0;
            m.prefs.filter_ui = mask & 4 != 0;
            for i in 0..3 {
                m.row = 2 + i;
                m.action(Direction::Accept);
                assert_eq!(m.prefs.layers(), mask ^ (1 << i));
                m.action(Direction::Accept);
                assert_eq!(m.prefs.layers(), mask);
            }
            m.prefs.write(dir.path())?;
            assert_eq!(Preferences::load(dir.path())?, m.prefs);
        }
    }
    for (locale, label) in [
        ("en", "UI and text"),
        ("ja", "UI と文字"),
        ("zh-Hans", "UI 与文字"),
    ] {
        let cat = crate::i18n::Catalog::new(locale, Default::default());
        assert_eq!(m.rows().len(), 6);
        assert_eq!(cat.get(crate::i18n::UI_LAYER), label);
        for (k, v) in m.rows() {
            for s in [k, v] {
                let t = cat.get(&s);
                assert!(!t.is_empty() && !t.contains('\x1f'));
            }
        }
    }
    Ok(())
}

#[test]
fn custom_dropdowns_preserve_layers_and_allow_empty_selection() -> Result<()> {
    use Direction::*;
    let dir = tempfile::tempdir()?;
    let mut m = Menu::new(Preferences::default(), dir.path().to_owned());
    m.toggle();
    m.action(Up);
    m.action(Up);
    m.action(Accept);
    assert_eq!(m.page, Page::Custom);
    for row in [2, 3] {
        m.row = row;
        m.action(Accept);
    }
    m.row = 0;
    m.action(Accept);
    assert_eq!(m.page, Page::Style);
    assert_eq!(m.rows().len(), 3);
    m.action(Down);
    m.action(Accept);
    assert_eq!(m.prefs.filter, Filter::Lcd);
    assert_eq!(m.prefs.filter_gain, 11);
    assert_eq!(m.prefs.layers(), 0);
    assert!(!m.prefs.filtered());
    m.action(Down);
    m.action(Accept);
    assert_eq!(m.page, Page::Gain);
    assert_eq!(m.rows().len(), 4);
    m.action(Down);
    m.action(Down);
    m.action(Accept);
    assert_eq!(m.prefs.filter_gain, 13);
    m.action(Up);
    m.action(Right);
    assert_eq!(m.prefs.filter, Filter::Crt);
    assert_eq!(m.prefs.filter_gain, 13);
    m.row = 4;
    m.action(Accept);
    assert_eq!(m.prefs.layers(), 4);
    assert!(m.prefs.filtered());
    m.action(Back);
    m.toggle();
    assert_eq!(Preferences::load(dir.path())?, m.prefs);
    Ok(())
}

#[test]
fn launcher_keys_round_trip_through_the_pc_menu() -> Result<()> {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../recomplauncher.json"))?;
    let path = tempfile::tempdir()?;
    let defaults = &manifest["config"][0]["new"];
    let prefs = Preferences::default();
    let base = toml::to_string_pretty(&prefs)?;
    for (key, value) in defaults.as_object().unwrap() {
        assert!(
            base.lines()
                .any(|line| line == format!("{key} = {}", value.as_str().unwrap())),
            "{key}"
        );
    }
    for setting in manifest["settings"].as_array().unwrap() {
        if setting["in"] == "args" {
            continue;
        }
        for (k, v) in setting["defaults"].as_object().unwrap() {
            assert_eq!(v, &defaults[k]);
        }
        for c in setting["choices"].as_array().into_iter().flatten() {
            let values = c["set"].as_object().unwrap();
            let mut raw = String::from("future_version = 3\n");
            for (k, v) in values {
                assert!(!defaults[k].is_null());
                raw += &format!("{k} = {}\n", v.as_str().unwrap());
            }
            fs::write(path.path().join("settings.toml"), raw)?;
            let mut menu = Menu::new(Preferences::load(path.path())?, path.path().into());
            menu.toggle();
            menu.row = 2;
            menu.action(Direction::Right);
            menu.toggle();
            let text = fs::read_to_string(path.path().join("settings.toml"))?;
            assert!(text.contains("future_version = 3"));
            for (k, v) in values {
                if k != "mute" {
                    assert!(
                        text.lines()
                            .any(|l| l == format!("{k} = {}", v.as_str().unwrap())),
                        "{k}: {text}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn camera_defaults_and_profile_round_trip() -> Result<()> {
    use Direction::*;
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("settings.toml"), "custom='keep'\n")?;
    let mut m = Menu::new(Preferences::load(dir.path())?, dir.path().to_owned());
    assert!(m.prefs.camera.free_camera);
    m.toggle();
    for _ in 0..5 {
        m.action(Up);
    }
    m.action(Accept);
    assert_eq!(m.page, Page::Camera);
    m.action(Accept);
    m.action(Down);
    m.action(Left);
    m.action(Down);
    m.action(Right);
    m.action(Back);
    assert_eq!(m.rows()[m.row].1, crate::i18n::CAMERA_CLASSIC);
    m.flush();
    let p = Preferences::load(dir.path())?;
    assert_eq!(p.extra["custom"].as_str(), Some("keep"));
    assert!(!p.camera.free_camera && p.camera.invert_mouse_y);
    assert_eq!(p.camera.mouse_sensitivity, 90);
    Ok(())
}
