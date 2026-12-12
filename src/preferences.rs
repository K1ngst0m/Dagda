//! Host options are consumed outside the emulated clock. A settings edit
//! never touches the game's options, save slots or replay input stream.
use crate::{projection, Result};
use sdl3::{gamepad::Button, keyboard::Scancode as Key};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use zakuro_core::services::hid::PadState as Pad;

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub resolution: u32,
    pub aspect: String,
    pub fullscreen: bool,
    pub interpolation: bool,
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
            resolution: 2,
            aspect: "16:9".into(),
            fullscreen: false,
            interpolation: true,
            volume: 100,
            mute: false,
            keyboard: BTreeMap::new(),
            gamepad: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}
pub const RATIOS: [&str; 3] = ["5:3", "16:9", "21:9"];
impl Preferences {
    pub fn ratio(&self) -> Result<f32> {
        match self.aspect.as_str() {
            "5:3" => Ok(projection::BASE),
            "16:9" => Ok(projection::WIDE),
            "21:9" => Ok(projection::ULTRA),
            _ => Err("Invalid aspect in settings.toml".into()),
        }
    }
    pub fn load(data: &Path) -> Result<Self> {
        let path = data.join("settings.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        let mut v: Self = toml::from_str(&fs::read_to_string(&path)?)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        v.ratio()?;
        v.resolution = v.resolution.clamp(1, 4);
        v.volume = v.volume.min(100);
        Ok(v)
    }
    pub fn write(&self, data: &Path) -> Result<()> {
        fs::create_dir_all(data)?;
        let mut tmp = tempfile::NamedTempFile::new_in(data)?;
        tmp.write_all(toml::to_string_pretty(self)?.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(data.join("settings.toml"))?;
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
pub const ACTIONS: [(&str, Pad, Key, Button); 12] = [
    ("Confirm", Pad::A, Key::Return, Button::South),
    ("Back", Pad::B, Key::Escape, Button::East),
    ("Extra", Pad::X, Key::I, Button::North),
    ("Camp", Pad::Y, Key::Tab, Button::West),
    ("L", Pad::L, Key::Q, Button::LeftShoulder),
    ("R", Pad::R, Key::E, Button::RightShoulder),
    ("Start", Pad::START, Key::F, Button::Start),
    ("Select", Pad::SELECT, Key::R, Button::Back),
    ("Up", Pad::UP, Key::Up, Button::DPadUp),
    ("Down", Pad::DOWN, Key::Down, Button::DPadDown),
    ("Left", Pad::LEFT, Key::Left, Button::DPadLeft),
    ("Right", Pad::RIGHT, Key::Right, Button::DPadRight),
];
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Main,
    Keys,
    Buttons,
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
pub struct Menu {
    pub prefs: Preferences,
    pub data: PathBuf,
    pub open: bool,
    pub row: usize,
    pub page: Page,
    pub listening: bool,
    pub keys: [Key; 12],
    pub buttons: [Button; 12],
    pub dirty: bool,
    pub revision: u64,
    pub notice: String,
}
impl Menu {
    pub fn new(prefs: Preferences, data: PathBuf) -> Self {
        let keys = ACTIONS.map(|(s, _, k, _)| {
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
        }
    }
    pub fn flush(&mut self) {
        if self.dirty {
            match self.prefs.write(&self.data) {
                Ok(()) => self.dirty = false,
                Err(e) => {
                    log::warn!("Settings: {e}");
                    self.notice = "Could not write settings".into();
                }
            }
        }
    }
    pub fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.listening = false;
        self.page = Page::Main;
        self.row = 0;
        self.touch();
        self.flush()
    }
    pub fn rows(&self) -> Vec<(String, String)> {
        let p = &self.prefs;
        fn on(b: bool) -> String {
            if b { "On" } else { "Off" }.into()
        }
        match self.page {
            Page::Main => vec![
                ("Resume".into(), String::new()),
                ("Fullscreen".into(), on(p.fullscreen)),
                (
                    "Master volume".into(),
                    if p.mute {
                        "Muted".into()
                    } else {
                        format!("{}%", p.volume)
                    },
                ),
                ("Resolution".into(), format!("{}x", p.resolution)),
                ("Aspect ratio".into(), p.aspect.clone()),
                ("Frame interpolation".into(), on(p.interpolation)),
                ("Keyboard".into(), "Change keys".into()),
                ("Controller".into(), "Change buttons".into()),
                ("Quit game".into(), String::new()),
            ],
            Page::Keys | Page::Buttons => ACTIONS
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    (
                        a.0.into(),
                        if self.listening && self.row == i {
                            "...".into()
                        } else if self.page == Page::Keys {
                            self.keys[i].name().to_owned()
                        } else {
                            self.buttons[i].string()
                        },
                    )
                })
                .chain([("Reset bindings".into(), String::new())])
                .collect(),
            Page::Quit => vec![
                ("Go back".into(), String::new()),
                ("Quit without saving".into(), String::new()),
            ],
        }
    }
    pub fn remap(&mut self, key: Option<Key>, button: Option<Button>) {
        if !self.listening || self.row >= 12 {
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
                        | Key::M
                        | Key::W
                        | Key::A
                        | Key::S
                        | Key::D
                        | Key::C
                        | Key::Z
                ) {
                    self.notice = "Reserved key".into();
                    self.touch();
                    return;
                }
                if let Some(i) = self.keys.iter().position(|a| *a == k) {
                    self.keys.swap(i, self.row)
                } else {
                    self.keys[self.row] = k
                }
                for (i, (s, _, _, _)) in ACTIONS.iter().enumerate() {
                    self.prefs
                        .keyboard
                        .insert(s.to_string(), self.keys[i].name().to_owned());
                }
            }
            Page::Buttons => {
                let Some(b) = button else { return };
                if b == Button::RightStick {
                    return;
                }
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
    pub fn action(&mut self, d: Direction) -> bool {
        use Direction::*;
        self.touch();
        self.notice.clear();
        let n = self.rows().len();
        let delta = if d == Left { -1 } else { 1 };
        match d {
            Up => self.row = (self.row + n - 1) % n,
            Down => self.row = (self.row + 1) % n,
            Back => {
                if self.page == Page::Main {
                    self.toggle()
                } else {
                    self.row = match self.page {
                        Page::Keys => 6,
                        Page::Buttons => 7,
                        _ => 8,
                    };
                    self.page = Page::Main;
                }
            }
            _ => match self.page {
                Page::Main => {
                    let p = &mut self.prefs;
                    match self.row {
                        0 if d == Accept => self.toggle(),
                        1 => p.fullscreen = !p.fullscreen,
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
                            let i = RATIOS.iter().position(|x| *x == p.aspect).unwrap_or(1);
                            p.aspect = RATIOS[(i as i32 + delta).rem_euclid(3) as usize].into();
                        }
                        5 => p.interpolation = !p.interpolation,
                        6..=8 if d == Accept => {
                            self.page = [Page::Keys, Page::Buttons, Page::Quit][self.row - 6];
                            self.row = 0;
                        }
                        _ => return false,
                    }
                    if (1..=5).contains(&self.row) {
                        self.dirty = true;
                    }
                }
                Page::Quit if d == Accept => {
                    if self.row == 1 {
                        self.flush();
                        return true;
                    } else {
                        self.page = Page::Main;
                        self.row = 8;
                    }
                }
                Page::Keys | Page::Buttons if d == Accept => {
                    if self.row < 12 {
                        self.listening = true;
                    } else {
                        if self.page == Page::Keys {
                            self.keys = ACTIONS.map(|a| a.2);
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

pub fn select_game() -> Result<Option<PathBuf>> {
    use sdl3::dialog::{show_open_file_dialog, DialogFileFilter};
    let sdl = sdl3::init()?;
    let _video = sdl.video()?;
    let mut events = sdl.event_pump()?;
    let (tx, rx) = std::sync::mpsc::channel();
    show_open_file_dialog(
        &[DialogFileFilter {
            name: "SMT IV Apocalypse (USA v2)",
            pattern: "3ds;cci",
        }],
        None::<PathBuf>,
        false,
        None,
        Box::new(move |res, _| {
            let _ = tx.send(
                res.map(|paths| paths.first().cloned())
                    .map_err(|e| e.to_string()),
            );
        }),
    )
    .map_err(|e| e.to_string())?;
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
