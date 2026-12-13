//! One PC canvas. The only image supplied by the game is the main view.
//! Labels and hit regions are laid out from typed scene data in logical pixels.
mod anim;
mod assets;
mod battle;
mod database;
mod field;
mod fusion;
mod hints;
mod inventory;
pub mod layout;
mod name;
mod preferences;
mod results;
mod settings;
mod theme;
mod whisper;
use crate::{
    controls::{hit_test, list_geometry, Intent},
    game::{Game, Page},
    Result,
};
use ab_glyph::{point, Font, FontArc, ScaleFont};
use std::path::Path;
use tiny_skia::{FilterQuality, Paint, Pixmap, PixmapPaint, PixmapRef, Rect, Transform};
use zakuro_core::services::keyboard::Request;

pub const W: u32 = 1280;
pub const H: u32 = 720;
const BG: u32 = 0x03070e;
const LIGHT: u32 = 0xeaf3ef;
const PALE: u32 = 0xb4c6d0;
const MUTED: u32 = 0x899ca8;
const AQUA: u32 = 0x76e7ff;

const RULE: u32 = 0x2c4445;

fn font(data: &Path, bold: bool) -> Result<FontArc> {
    let weight = if bold { "Bold" } else { "Regular" };
    let file = if bold {
        "DejaVuSans-Bold"
    } else {
        "DejaVuSans"
    };
    let win = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/Windows".into());
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|p| {
            let dir = p.parent()?;
            if cfg!(target_os = "macos") && dir.ends_with("MacOS") {
                Some(dir.parent()?.join("Resources/fonts"))
            } else {
                Some(dir.join("fonts"))
            }
        })
        .unwrap_or_default();
    let paths = [
        data.join(format!("fonts/{weight}.ttf")),
        bundled.join(format!("{weight}.ttf")),
        format!("/usr/share/fonts/noto/NotoSans-{weight}.ttf").into(),
        format!("/usr/share/fonts/dejavu/{file}.ttf").into(),
        format!("/usr/share/fonts/truetype/dejavu/{file}.ttf").into(),
        win.join(if bold {
            "Fonts/arialbd.ttf"
        } else {
            "Fonts/arial.ttf"
        }),
        format!(
            "/System/Library/Fonts/Supplemental/Arial{}.ttf",
            if bold { " Bold" } else { "" }
        )
        .into(),
        data.join("fonts/Regular.ttf"),
    ];
    for p in paths {
        if let Some(f) = std::fs::read(p)
            .ok()
            .and_then(|b| FontArc::try_from_vec(b).ok())
        {
            return Ok(f);
        }
    }
    Err(format!(
        "Install a TrueType font in {}/fonts/Regular.ttf",
        data.display()
    )
    .into())
}
fn color(value: u32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8((value >> 16) as u8, (value >> 8) as u8, value as u8, 255)
}
pub struct Ui {
    pub edges: bool,
    pub canvas: Pixmap,
    fonts: [FontArc; 2],
    art: assets::Art,
    hints: hints::Hints,
    camera: field::Camera,
    fallback: Option<FontArc>,
    strings: std::collections::HashMap<String, String>,
    key: Option<(u64, Option<u8>, Option<String>, u64)>,
    pub motion: anim::Motion,
    pub generation: u64,
    pub active: bool,
}
impl Ui {
    pub fn new(
        data: &Path,
        title: &zakuro_fs::Title,
        overrides: &std::collections::BTreeMap<String, String>,
        safe_mode: bool,
    ) -> Result<Self> {
        let fallback = [
            data.join("fonts/Fallback.ttf"),
            "/usr/share/fonts/wqy-microhei/wqy-microhei.ttc".into(),
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".into(),
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
            "C:/Windows/Fonts/msyh.ttc".into(),
            "/System/Library/Fonts/PingFang.ttc".into(),
        ]
        .into_iter()
        .find_map(|path| FontArc::try_from_vec(std::fs::read(path).ok()?).ok());
        let mut strings = std::collections::HashMap::<String, String>::new();
        if !safe_mode {
            strings = match std::fs::read_to_string(data.join("ui.toml")) {
                Ok(src) => toml::from_str(&src)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
                Err(e) => return Err(e.into()),
            };
            strings.extend(overrides.clone());
        }
        Ok(Self {
            edges: false,
            art: assets::Art::new(title),
            hints: Default::default(),
            camera: Default::default(),
            fallback,
            strings,
            key: None,
            motion: Default::default(),
            generation: 0,
            active: false,
            canvas: Pixmap::new(W, H).unwrap(),
            fonts: [font(data, false)?, font(data, true)?],
        })
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut paint = Paint::default();
            paint.set_color(color(col));
            self.canvas
                .fill_rect(r, &paint, Transform::identity(), None)
        }
    }
    fn label(&mut self, x: i32, baseline: i32, px: f32, col: u32, bold: bool, s: &str, max: i32) {
        let s = self.strings.get(s).map(String::as_str).unwrap_or(s);
        if self
            .art
            .font
            .as_ref()
            .is_some_and(|f| f.draw(&mut self.canvas, x, baseline, px, col, s, max))
        {
            return;
        }
        let primary = &self.fonts[bold as usize];
        let select = |ch| {
            if primary.glyph_id(ch).0 == 0 {
                self.fallback.as_ref().unwrap_or(primary)
            } else {
                primary
            }
        };
        let advance = s
            .chars()
            .map(|c| {
                let f = select(c);
                f.as_scaled(px).h_advance(f.glyph_id(c))
            })
            .sum::<f32>();
        let size = if advance > max as f32 {
            px * max as f32 / advance
        } else {
            px
        };

        let mut pen = point(x as f32, baseline as f32);
        let pixels = self.canvas.data_mut();
        for c in s.chars() {
            let font = select(c);
            let scale = font.as_scaled(size);
            let id = scale.glyph_id(c);
            if let Some(outline) = font.outline_glyph(id.with_scale_and_position(size, pen)) {
                let b = outline.px_bounds();
                outline.draw(|i, j, coverage| {
                    let (x, y) = (b.min.x as i32 + i as i32, b.min.y as i32 + j as i32);
                    if !(0..W as i32).contains(&x) || !(0..H as i32).contains(&y) {
                        return;
                    }
                    let at = (y as usize * W as usize + x as usize) * 4;
                    let a = pixels[at + 3] as f32;
                    pixels[at + 3] = (a + (255. - a) * coverage) as u8;
                    for k in 0..3 {
                        let old = pixels[at + k] as f32;
                        let next = ((col >> (16 - 8 * k)) & 255) as f32;
                        pixels[at + k] = (old + (next - old) * coverage) as u8;
                    }
                });
            }
            pen.x += scale.h_advance(id)
        }
    }
    fn footer(&mut self, back: bool, can: bool) {
        self.command_strip(back.then_some("Back"), can);
    }
    fn command_strip(&mut self, back: Option<&str>, can: bool) {
        self.art(
            "panel",
            [0, 10, 410, 108],
            [840, 627, 422, 93],
            0xffffff,
            0.95,
        );
        use zakuro_core::services::hid::PadState as Pad;
        if let Some(label) = back {
            self.hint(877, 682, 155, Pad::B, label, true);
        }
        self.hint(1050, 682, 180, Pad::A, "OK", can);
    }
    fn title(&mut self, game: &Game, hover: Option<u8>) {
        let items = [
            "New Game",
            "Load Game",
            "Audio Settings",
            "Add-On Content",
            "Import SMTIV Save",
        ];
        let (x, t, w, h) = list_geometry(Page::Title);
        self.art(
            "panel",
            [0, 10, 410, 108],
            [-50, 530, 1380, 193],
            0xffffff,
            1.,
        );
        self.art("title", [0, 0, 320, 54], [0, 570, 1280, 150], 0x9dac85, 0.6);
        for (i, &name) in items.iter().enumerate() {
            let l = x + i as i32 * w;
            let selected = i == game.view.row as usize;
            if selected {
                let lift = self.motion.lift(i as u8, true);
                let margin = (6. + 10. * lift) as i32;
                self.brush(
                    l - margin,
                    t,
                    w + 2 * margin,
                    h,
                    if self.motion.flash() > 0.5 {
                        0xd0ff61
                    } else {
                        0x92db27
                    },
                );
            }
            if hover == Some(i as u8) {
                self.rect(l + 16, t + h + 2, w - 32, 2, LIGHT);
            }
            self.center(
                l + 10,
                t + 39,
                w - 20,
                32.,
                if selected { 0x020700 } else { LIGHT },
                name,
            );
        }
    }
    fn offline(&mut self, row: u8) {
        use zakuro_core::services::hid::PadState as Pad;
        let (title, reason, detail) = if row == 3 {
            (
                "Add-On Content",
                "The Nintendo 3DS shop is unavailable in this port.",
                "The base game is playable offline.",
            )
        } else {
            (
                "Import SMTIV Save",
                "SMT IV save bonuses require the original 3DS transfer.",
                "This port cannot read a second Game Card.",
            )
        };
        self.panel(226, 220, 828, 276);
        self.rect(227, 220, 826, 3, AQUA);
        self.center(246, 273, 788, 36., AQUA, title);
        self.center(246, 333, 788, 27., LIGHT, reason);
        self.center(246, 374, 788, 24., PALE, detail);
        self.cursor(508, 413, 264, 59);
        self.hint(553, 451, 168, Pad::B, "Back", true);
    }
    fn slots(&mut self, game: &Game, hover: Option<u8>) {
        let view = game.view;
        if game.choices.is_some() || matches!(view.mode, 10 | 11 | 21) {
            return;
        }
        self.edges = true;
        let save = view.page == Page::Save;
        let (x, t, w, h) = list_geometry(view.page);
        let current = view.row as usize;
        self.shade(0, 0, 1280, 44, 0x000305, 227);
        self.art("title", [0, 0, 320, 41], [0, 0, 1280, 44], 0x92ddff, 0.42);
        self.label(
            31,
            32,
            29.,
            AQUA,
            true,
            if save { "Save" } else { "Load" },
            140,
        );
        let status = match (view.mode, game.slots[current].as_ref()) {
            (0..=3, _) => "Reading save files…",
            (7..=9, _) if !save => "Loading…",
            (_, Some(slot)) if slot.valid => slot.place.as_str(),
            (_, None) if save => "Choose a slot to save your progress.",
            (_, None) => "There is no saved game in this slot.",
            _ => "This save file is unavailable.",
        };
        let details = if let Some(slot) = game.slots[current]
            .as_ref()
            .filter(|s| s.valid && status == s.place)
        {
            format!(
                "{}     /     {}     /     {}:{:02}:{:02}",
                slot.place,
                slot.difficulty,
                slot.seconds / 3600,
                slot.seconds / 60 % 60,
                slot.seconds % 60
            )
        } else {
            status.to_owned()
        };
        self.center(145, 31, 763, 25., LIGHT, &details);
        use zakuro_core::services::hid::PadState as Pad;
        self.hint(932, 31, 133, Pad::B, "Back", true);
        self.hint(1089, 31, 154, Pad::A, "OK", game.can_confirm());
        self.shade(0, t - 7, 1280, h + 14, 0x01050b, 223);
        self.art(
            "title",
            [0, 0, 320, 58],
            [0, t - 7, 1280, h + 14],
            0x82c0e0,
            0.57,
        );
        for (i, slot) in game.slots.iter().enumerate() {
            let selected = i == current;
            let l = x + i as i32 * w;
            if selected {
                self.cursor(l, t, w - 3, h);
            } else {
                self.shade(l, t, w - 3, h, 0x03070d, 120);
                self.rect(l, t, w - 3, 1, RULE);
            }
            if hover == Some(i as u8) {
                self.rect(l, t + h - 3, w - 3, 3, LIGHT);
            }
            let color = if selected { AQUA } else { PALE };
            self.label(
                l + 34,
                t + 29,
                24.,
                color,
                true,
                &format!("{:02}", i + 1),
                40,
            );
            self.label(
                l + 34,
                t + 55,
                17.,
                PALE,
                true,
                if i == 0 { "Card" } else { "SD" },
                46,
            );
            match slot {
                Some(s) if s.valid => {
                    self.label(l + 83, t + 29, 25., LIGHT, true, &s.name, w - 154);
                    self.label(
                        l + w - 68,
                        t + 29,
                        20.,
                        AQUA,
                        true,
                        &format!("Lv.{}", s.level),
                        60,
                    );
                    self.label(
                        l + 83,
                        t + 55,
                        18.,
                        PALE,
                        true,
                        &format!(
                            "{}:{:02}:{:02}",
                            s.seconds / 3600,
                            s.seconds / 60 % 60,
                            s.seconds % 60
                        ),
                        80,
                    );
                    self.label(l + 167, t + 55, 18., PALE, true, &s.difficulty, w - 173);
                }
                _ => {
                    let name = if view.mode < 3 {
                        "Reading…"
                    } else if slot.is_some() {
                        "Unavailable"
                    } else {
                        "No Data"
                    };
                    self.center(l + 69, t + 43, w - 92, 24., MUTED, name);
                }
            }
        }
    }
    fn keyboard(&mut self, req: &Request, text: &str) {
        self.rect(232, 201, 816, 318, BG);
        self.rect(232, 201, 816, 3, AQUA);
        self.label(
            274,
            275,
            32.,
            LIGHT,
            true,
            if req.hint.is_empty() {
                "Enter a name"
            } else {
                &req.hint
            },
            732,
        );
        self.rect(274, 312, 732, 85, 0x182e30);
        self.label(295, 368, 44., LIGHT, false, &format!("{text}|"), 680);
        self.label(
            274,
            465,
            21.,
            PALE,
            false,
            &format!("{} / {}", text.encode_utf16().count(), req.max_length),
            220,
        );
        self.label(
            778,
            465,
            23.,
            if req.accepts(text) { AQUA } else { MUTED },
            true,
            "Enter    Confirm",
            220,
        );
    }
    fn camp(&mut self, game: &Game, hover: Option<u8>) {
        let empty = crate::menu::Camp::default();
        let c = game.camp.as_ref().unwrap_or(&empty);
        if game.choices.is_some() {
            return;
        }
        let (x, t, w, h) = crate::controls::geometry(game.view);
        let targeting = game.view.page == Page::Units;
        let title = match if targeting { game.view.mode } else { c.group } {
            26 => "Swap",
            2 => "Skill",
            3 => "Item",
            4 => "Party",
            5 | 14 => "Equipment",
            6 => "Quests",
            7 => "Database",
            8 => "Cathedral of Shadows",
            9 => "System",
            10 => "Fusion",
            11 => "Compendium",
            12 | 13 => "DDS",
            _ => "Camp",
        };
        if !targeting {
            self.panel(550, 24, 180, 61);
            self.center(550, 65, 180, 32., AQUA, title);
        }
        let first = if targeting {
            (game.view.row.saturating_sub(4) / 8 * 8) as usize
        } else {
            0
        };
        let special = !targeting && self.camp_contents(c);
        for i in 0..if special { 0 } else { 12 } {
            let index = if i < 4 { i } else { i + first };
            let Some(slot) = game
                .roster
                .get(index)
                .or_else(|| (targeting && index < game.view.count as usize).then_some(&None))
            else {
                continue;
            };
            let col = i as i32 % 4;
            let row = i as i32 / 4;
            if targeting {
                let left = 604 + 162 * col;
                let top = if row == 0 { 279 } else { 314 + row * 85 };
                if i == 0 || i == 4 {
                    self.panel(603, top - 37, 649, 35);
                    if game.unit_source.is_some_and(|slot| (i == 0) == (slot < 4)) {
                        if let Some(u) = game
                            .unit_source
                            .and_then(|index| game.roster.get(index))
                            .and_then(Option::as_ref)
                        {
                            self.label(
                                912,
                                top - 11,
                                19.,
                                PALE,
                                true,
                                if game.view.mode == 2 {
                                    "Caster"
                                } else {
                                    "Summon"
                                },
                                105,
                            );
                            self.label(1025, top - 11, 20., AQUA, true, &u.name, 208);
                        }
                    }
                    self.label(
                        620,
                        top - 11,
                        21.,
                        AQUA,
                        true,
                        if i == 0 {
                            if game.view.mode == 26 {
                                "Swap"
                            } else {
                                "Party"
                            }
                        } else {
                            "Stock"
                        },
                        330,
                    );
                }
                self.shade(left, top, 159, 80, 0x050711, 219);
                if game.view.row as usize == index {
                    self.art(
                        "party",
                        [161, 30, 87, 49],
                        [left - 4, top - 4, 167, 88],
                        0x97f2ff,
                        1.,
                    );
                }
                if hover == Some(index as u8) {
                    self.rect(left, top, 159, 3, LIGHT);
                }
                if let Some(u) = slot {
                    self.face(u.portrait, left + 3, top + 1, 37);
                    let status_width = if u.ailments != 0 {
                        self.condition(u, left + 133, top + 4);
                        26
                    } else {
                        0
                    };
                    self.label(
                        left + 43,
                        top + 24,
                        21.,
                        LIGHT,
                        true,
                        &u.name,
                        112 - status_width,
                    );
                    if game.unit_source == Some(index) && game.view.row as usize != index {
                        for y in [top, top + 78] {
                            self.rect(left, y, 159, 2, AQUA);
                        }
                        for x in [left, left + 157] {
                            self.rect(x, top, 2, 80, AQUA);
                        }
                    }
                    self.gauges(left + 10, top + 34, 143, u);
                    if i >= 4 && game.roster.iter().take(4).flatten().any(|a| a.id == u.id) {
                        self.art(
                            "party",
                            [4, 42, 36, 16],
                            [left + 1, top + 12, 42, 19],
                            0xffffff,
                            1.,
                        );
                    }
                } else {
                    self.center(left, top + 46, 159, 20., MUTED, "Empty");
                }
                continue;
            }
            let left = 60 + 292 * col;
            let top = if row == 0 { 144 } else { 202 + row * 95 };
            if i == 0 || i == 4 {
                self.panel(54, top - 38, 1173, 34);
                self.label(
                    74,
                    top - 13,
                    22.,
                    LIGHT,
                    true,
                    if i == 0 { "Party" } else { "Stock" },
                    135,
                );
            }
            self.shade(left, top, 286, 92, 0x080910, 197);
            self.art(
                "title",
                [0, 0, 260, 66],
                [left, top, 286, 92],
                0x819ba2,
                0.37,
            );
            if let Some(u) = slot {
                self.face(u.portrait, left, top + 1, 90);
                self.condition(u, left + 66, top + 1);
                self.label(left + 95, top + 26, 24., LIGHT, true, &u.name, 130);
                self.label(
                    left + 222,
                    top + 26,
                    18.,
                    AQUA,
                    true,
                    &format!("Lv.{}", u.level),
                    60,
                );
                self.gauges(left + 95, top + 39, 178, u);
                if i >= 4 && game.roster.iter().take(4).flatten().any(|a| a.id == u.id) {
                    self.art(
                        "party",
                        [4, 42, 36, 16],
                        [left + 13, top + 58, 68, 30],
                        0xffffff,
                        1.,
                    );
                }
            } else {
                self.art(
                    "party",
                    [3, 58, 57, 20],
                    [left + 78, top + 25, 130, 44],
                    0xf4f5ff,
                    0.88,
                );
            }
        }
        if targeting {
            self.action_bar(game);
            self.help(&game.help);
            self.action_footer(game);
            return;
        }
        self.art(
            "panel",
            [0, 11, 410, 110],
            [-38, 462, 1356, 200],
            0xffffff,
            1.,
        );
        let reveal = self.motion.reveal();
        for (i, cmd) in c.entries.iter().enumerate() {
            let left = x + i as i32 * w;
            let selected = i == c.row as usize;
            let lift = self.motion.lift(i as u8, selected);
            let t = t - (12. * lift).round() as i32 + ((1. - self.motion.reveal()) * 25.) as i32;
            if selected {
                self.art(
                    "party",
                    [164, 32, 82, 45],
                    [left, t - 4, w, h + 4],
                    0x7addff,
                    1.,
                );
                self.shade(
                    left + 6,
                    t + 3,
                    w - 12,
                    h - 10,
                    0x057cb4,
                    106 + (64. * self.motion.pulse()) as u8,
                );
                self.shade(
                    left + 6,
                    t + 3,
                    w - 12,
                    h - 10,
                    LIGHT,
                    (193. * self.motion.flash()) as u8,
                );
            }
            if hover == Some(i as u8) {
                self.rect(left + 10, t + h - 5, w - 20, 2, LIGHT);
            }
            let (a, b) = match cmd.id {
                1 | 9 => (0, 0),
                2 | 11 => (0, 2),
                3 => (0, 1),
                4 => (1, 7),
                6 | 29 | 30 => (2, 2),
                67 => (3, 1),
                7 | 49 => (2, 8),
                8 => (3, 7),
                12 => (1, 4),
                19 | 72 => (1, 0),
                20 | 73 => (1, 1),
                21 | 74 => (1, 2),
                22 | 75 => (1, 3),
                23 | 76 => (1, 4),
                24 | 77 => (1, 5),
                25 | 78 => (1, 6),
                35 => (2, 1),
                36 | 46 => (3, 1),
                47 => (4, 1),
                50 | 26 => (1, 7),
                44 => (3, 0),
                65 => (2, 0),
                45 => (3, 0),
                13 => (2, 3),
                14 => (0, 5),
                15 => (0, 6),
                17 => (4, 2),
                18 => (4, 6),
                39 => (3, 5),
                40 => (3, 6),
                71 => (6, 0),
                28 => (2, 0),
                41 => (2, 4),
                51 => (2, 6),
                _ => (6, 2),
            };
            self.art(
                "commands",
                [24 * a, 24 * b, 24, 24],
                [left + w / 2 - 28, t + 6, 56, 56],
                if selected { 0x94f3ff } else { 0xe5dbc4 },
                1.,
            );
            self.center(
                left + 8,
                t + 91,
                w - 16,
                26.,
                if selected { AQUA } else { LIGHT },
                cmd.label(),
            );
        }
        if reveal < 1. {
            // Animate the command rail independently from the party panel.
            let alpha = (255. * reveal) as u16;
            for byte in &mut self.canvas.data_mut()[W as usize * 4 * 486..W as usize * 4 * 648] {
                *byte = (*byte as u16 * alpha / 255) as u8;
            }
        }
        if let Some(cmd) = c.entries.get(c.row as usize) {
            self.panel(30, 648, 778, 49);
            self.label(52, 681, 23., LIGHT, false, &cmd.help, 738);
        }
        self.footer(true, game.can_confirm());
    }
    fn gauges(&mut self, x: i32, y: i32, w: i32, u: &crate::battle::Unit) {
        for (i, (tag, v, m, c)) in [
            (
                "HP",
                u.hp,
                u.max_hp,
                if u.hp as u32 * 4 <= u.max_hp as u32 {
                    0xff5c4c
                } else {
                    0xfbbe62
                },
            ),
            ("MP", u.mp, u.max_mp, AQUA),
        ]
        .into_iter()
        .enumerate()
        {
            let y = y + i as i32 * 24;
            self.label(x, y + 15, 18., c, true, tag, 31);
            self.shade(x + 33, y + 5, w - 91, 9, 0x000000, 223);
            self.rect(
                x + 33,
                y + 5,
                ((w - 91) as f32 * self.motion.value(u.id, i, v).min(m as f32) / m.max(1) as f32)
                    .round() as i32,
                8,
                c,
            );
            self.label(x + w - 50, y + 15, 19., LIGHT, true, &v.to_string(), 48);
        }
    }
    fn prompt(&mut self, game: &Game, hover: Option<u8>) {
        let c = game.choices.as_ref().unwrap();
        let (l, t, w, h) = crate::controls::geometry(game.view);
        if game.view.page == Page::Hidden {
            for (x, y, key, label) in crate::controls::prompt_keys(game.view) {
                self.shade(x, y, 129, 46, BG, 230);
                self.hint(x + 3, y + 30, 124, key, label, true);
            }
            if t >= 219 {
                self.floating_help(l - 51, t - 149, w + 58, &game.help);
            } else {
                self.floating_help(278, 415, 515, &game.help);
            }
        }
        let across = crate::controls::partner_prompt(game.view);
        let (cols, rows) = if across {
            (2, 1)
        } else {
            (1, c.lines.len() as i32)
        };
        self.panel(l - 9, t - 12, w * cols + 18, rows * h + 21);
        for (i, line) in c.lines.iter().enumerate() {
            let l = l + i as i32 % cols * w;
            let y = t + i as i32 / cols * h;
            let selected = i == c.row as usize;
            if selected {
                self.cursor(l, y, w, h - 3);
            }
            if hover == Some(i as u8) {
                self.rect(l + w - 5, y + 2, 3, h - 8, LIGHT);
            }
            self.label(
                l + 42,
                y + h / 2 + 7,
                28f32.min(h as f32 - 4.),
                if selected { AQUA } else { LIGHT },
                true,
                line,
                w - 62,
            );
        }
    }
    pub fn compose(
        &mut self,
        game: &Game,
        pointer: Option<(f32, f32)>,
        keyboard: Option<(&Request, &str)>,
    ) -> bool {
        let hover = match pointer.and_then(|p| hit_test(game.view, p)) {
            Some(Intent::Row(r)) => Some(r),
            _ => None,
        };
        if self.motion.exiting() && self.active && keyboard.is_none() {
            return true;
        }
        let key = (
            game.view.revision,
            hover,
            keyboard.map(|(r, t)| format!("{}\0{}", r.hint, t)),
            self.motion.redraw(),
        );
        if self.key.as_ref() == Some(&key) {
            return self.active;
        }
        self.key = Some(key);
        self.generation = self.generation.wrapping_add(1);
        self.canvas.fill(tiny_skia::Color::TRANSPARENT);
        self.active = true;
        self.edges = false;
        match game.view.page {
            Page::Name => self.name_form(game, hover),
            Page::Whisper => self.whisper(game, hover),
            Page::Stats => self.allocate(game, hover),
            Page::Dialogue | Page::Level => {
                if let Some(summary) = &game.results {
                    self.results(summary, game.view, hover)
                } else {
                    if game.dds_message {
                        self.panel(236, 603, 808, 62);
                        self.center(
                            255,
                            644,
                            770,
                            25.,
                            AQUA,
                            "DDS and StreetPass require Nintendo 3DS services.",
                        );
                    }
                    if game.settings.is_some() {
                        self.settings(game, None);
                    }
                    if game.view.mode == crate::dialogue::BATTLE_TUTORIAL {
                        self.tutorial_party(game);
                    }
                    self.dialogue(game.view.mode, hover)
                }
            }
            Page::List if game.choices.is_none() => self.inventory(game, hover),
            Page::Units
                if matches!(
                    game.view.mode,
                    crate::fusion::FIRST..=crate::fusion::COMPACT_SECOND
                ) =>
            {
                self.fusion(game, hover)
            }
            Page::Units => self.camp(game, hover),
            Page::Audio | Page::Difficulty => self.settings(game, hover),
            Page::Battle => self.battle(game, hover),
            Page::Title => self.title(game, hover),
            Page::Offline => self.offline(game.view.mode),
            Page::Field if game.choices.is_none() => self.field(game),
            Page::Load | Page::Save => self.slots(game, hover),
            Page::Camp
                if game
                    .camp
                    .as_ref()
                    .is_some_and(|c| (1..=6).contains(&c.state)) =>
            {
                self.camp(game, hover)
            }
            _ => self.active = false,
        }
        if game.choices.is_some() {
            self.prompt(game, hover);
            self.active = true
        }
        if let Some((req, text)) = keyboard {
            self.keyboard(req, text);
            self.active = true
        }
        self.active
    }
    pub fn presentation(&self) -> (f32, f32) {
        if self.key.as_ref().is_some_and(|key| key.2.is_some()) {
            (1., 0.)
        } else {
            self.motion.transform()
        }
    }
    /// Only offline screenshot capture composites on the CPU. Desktop video and UI use separate textures.
    pub fn capture(&self, rgba: &[u8], w: u32, h: u32, aspect: f32) -> Pixmap {
        let src = PixmapRef::from_bytes(rgba, w, h).unwrap();
        let output_w = (H as f32 * aspect).round() as u32;
        let mut out = Pixmap::new(output_w, H).unwrap();
        let transform = Transform::from_scale(output_w as f32 / w as f32, H as f32 / h as f32);
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        out.draw_pixmap(0, 0, src, &paint, transform, None);
        if self.active {
            let layout = layout::Layout::new((output_w, H), aspect, self.edges);
            let k = layout.scale;
            let (opacity, dy) = self.presentation();
            for (start, rows, top) in layout.bands() {
                let from = (start * W * 4) as usize;
                let slice = &self.canvas.data()[from..from + (rows * W * 4) as usize];
                let strip = PixmapRef::from_bytes(slice, W, rows).unwrap();
                let transform = Transform::from_row(k, 0., 0., k, layout.left, top + dy * k);
                out.draw_pixmap(
                    0,
                    0,
                    strip,
                    &PixmapPaint { opacity, ..paint },
                    transform,
                    None,
                );
            }
        }
        out
    }
}

impl Ui {
    pub fn invalidate(&mut self) {
        self.key = None;
    }
}
