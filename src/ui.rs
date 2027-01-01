//! One PC canvas. The only image supplied by the game is the main view.
//! Labels and hit regions are laid out from typed scene data in logical pixels.
mod anim;
pub(crate) mod assets;
mod battle;
mod cache;
use cache::Layer;
mod damage;
mod database;
mod field;
mod fusion;
mod hints;
mod inventory;
pub mod layout;
mod metal;
mod name;
mod preferences;
mod results;
mod roster;
mod scaled;
mod settings;
mod signs;
mod theme;
mod typography;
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
const LIGHT: u32 = 0xffffff;
const PALE: u32 = 0xe0e6ee;
const MUTED: u32 = 0xa8b2c1;
const AQUA: u32 = 0x8deaff;

const RULE: u32 = 0x678698;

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
        format!("/usr/share/fonts/dejavu-sans-fonts/{file}.ttf").into(),
        format!("/usr/share/fonts/liberation-sans-fonts/LiberationSans-{weight}.ttf").into(),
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
// This subset covers the built-in menus on machines without CJK fonts.
// User fonts and installed fonts retain priority for translations.
pub(crate) const MENU_FONT: &[u8] = include_bytes!("../engine/vendor/menu-font.ttf");

fn font_for<'a>(primary: &'a FontArc, fallback: &'a [FontArc], c: char) -> &'a FontArc {
    if primary.glyph_id(c).0 != 0 {
        return primary;
    }
    fallback
        .iter()
        .find(|f| f.glyph_id(c).0 != 0)
        .unwrap_or(primary)
}
fn color(value: u32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8((value >> 16) as u8, (value >> 8) as u8, value as u8, 255)
}
pub struct Ui {
    pub edges: bool,
    pub fit: layout::Fit,
    sheet_scale: f32,
    pub canvas: Pixmap,
    viewport: (u32, u32),
    summon: Option<(u16, Pixmap)>,
    preview: Option<Pixmap>,
    fonts: [FontArc; 2],
    plates: metal::Plates,
    cache: cache::Cache,
    damage: damage::Damage,
    art: assets::Art,
    previews: database::Previews,
    hints: hints::Hints,
    camera: field::Camera,
    close_minimap: bool,
    fallback: Vec<FontArc>,
    strings: crate::i18n::Catalog,
    key: Option<(u64, Option<u8>, Option<String>, u64)>,
    pub motion: anim::Motion,
    pub generation: u64,
    pub active: bool,
}
impl Ui {
    pub fn mount_portraits(&mut self, portraits: crate::dlc::Portraits) {
        self.art.mount_portraits(portraits);
    }
    pub fn new(
        data: &Path,
        title: &zakuro_fs::Title,
        overrides: &std::collections::BTreeMap<String, String>,
        safe_mode: bool,
        codec: &zakuro_core::memory::TextCodec,
        locale: &str,
    ) -> Result<Self> {
        let external = [
            data.join("fonts/Fallback.ttf"),
            "/usr/share/fonts/wqy-microhei/wqy-microhei.ttc".into(),
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".into(),
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
            "C:/Windows/Fonts/msyh.ttc".into(),
            "/System/Library/Fonts/PingFang.ttc".into(),
        ]
        .into_iter()
        .find_map(|path| FontArc::try_from_vec(std::fs::read(path).ok()?).ok());
        let fallback = external
            .into_iter()
            .chain([FontArc::try_from_slice(MENU_FONT)?])
            .collect();
        let mut strings = std::collections::HashMap::<String, String>::new();
        if !safe_mode {
            strings = match std::fs::read_to_string(data.join("ui.toml")) {
                Ok(src) => toml::from_str(&src).unwrap_or_else(|e| {
                    log::warn!("Ignoring invalid ui.toml: {e}");
                    Default::default()
                }),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
                Err(e) => {
                    log::warn!("Cannot read ui.toml: {e}");
                    Default::default()
                }
            };
            strings.extend(overrides.clone());
        }
        Ok(Self {
            edges: false,
            fit: Default::default(),
            sheet_scale: 1.,
            viewport: (W, H),
            summon: None,
            preview: None,
            plates: Default::default(),
            cache: Default::default(),
            art: assets::Art::new(title, codec, data),
            previews: database::Previews::new(title, codec),
            hints: Default::default(),
            camera: Default::default(),
            close_minimap: true,
            fallback,
            strings: crate::i18n::Catalog::new(locale, strings),
            key: None,
            damage: Default::default(),
            motion: Default::default(),
            generation: 0,
            active: false,
            canvas: Pixmap::new(W, H).unwrap(),
            fonts: [font(data, false)?, font(data, true)?],
        })
    }
    // All input, animation and layout stay in 1280×720 logical units.
    // Only rasterization depends on the drawable size (which may differ from SDL points).
    pub fn resize(&mut self, out: (u32, u32), aspect: f32) {
        let h = (out.1 as f32).min(out.0 as f32 / aspect);
        let viewport = ((h * aspect).round() as u32, h.round() as u32);
        if self.viewport != viewport || self.preview.is_some() && !self.fit.roster() {
            self.viewport = viewport;
            self.preview = None;
            self.invalidate();
        }
        let sheet = crate::projection::WIDE
            / aspect.clamp(crate::projection::BASE, crate::projection::WIDE);
        if self.sheet_scale != sheet {
            self.sheet_scale = sheet;
            self.invalidate();
        }
        let k = self.fit.layout(out, aspect, false).scale;
        let (w, h) = ((W as f32 * k).round() as u32, (H as f32 * k).round() as u32);
        if (w, h) == (self.canvas.width(), self.canvas.height()) || w == 0 || h == 0 {
            return;
        }
        if let Some(canvas) = Pixmap::new(w, h) {
            self.canvas = canvas;
            self.damage = Default::default();
            self.plates = Default::default();
            self.cache = Default::default();
            self.invalidate();
            self.generation = self.generation.wrapping_add(1);
        }
    }
    pub fn intent_at(&self, view: crate::game::View, (x, y): (f32, f32)) -> Option<Intent> {
        if view.page == Page::Stats && view.choice.is_none() && y < 614. {
            return hit_test(
                view,
                (
                    640. + (x - 640.) / self.sheet_scale,
                    360. + (y - 360.) / self.sheet_scale,
                ),
            );
        }
        hit_test(view, (x, y)).or_else(|| {
            // Advance directly on the guest's text box. Never confirm an
            // answer by clicking the caption once the cursor becomes live.
            if !(156.0..1124.0).contains(&x) || !(535.0..650.0).contains(&y) {
                return None;
            }
            let advance = if view.reading_question() {
                view.shortcuts & crate::actions::CONFIRM != 0
            } else if view.choice.is_some() || !view.ready {
                false
            } else if matches!(view.page, Page::Dialogue | Page::Level) {
                crate::dialogue::actions(view.mode)
                    .any(|(key, _)| key == zakuro_core::services::hid::PadState::A)
            } else {
                crate::actions::speaking(view)
                    && view.shortcuts & (crate::actions::CONFIRM | crate::actions::NEXT) != 0
            };
            advance.then_some(Intent::Confirm)
        })
    }
    fn density(&self) -> (f32, f32) {
        (
            self.canvas.width() as f32 / W as f32,
            self.canvas.height() as f32 / H as f32,
        )
    }
    fn transform(&self) -> Transform {
        let (sx, sy) = self.density();
        Transform::from_scale(sx, sy)
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        if !self.damage.begin_draw([x, y, w, h]) {
            return;
        }
        let (sx, sy) = self.density();
        if sx.fract() == 0. && sy.fract() == 0. {
            let width = self.canvas.width() as usize;
            let left = x.max(0) as usize * sx as usize;
            let right = (x + w).min(W as i32).max(0) as usize * sx as usize;
            let top = y.max(0) as usize * sy as usize;
            let bottom = (y + h).min(H as i32).max(0) as usize * sy as usize;
            if left >= right || top >= bottom {
                return;
            }
            let [_, r, g, b] = col.to_be_bytes();
            let fill = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, 255).unwrap();
            let pixels = self.canvas.pixels_mut();
            for row in top..bottom {
                pixels[row * width + left..row * width + right].fill(fill);
            }
            return;
        }
        if theme::shade_grid(&mut self.canvas, [x, y, w, h], col, 255) {
            return;
        }
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut paint = Paint::default();
            paint.set_color(color(col));
            let tf = self.transform();
            self.canvas.fill_rect(r, &paint, tf, None)
        }
    }
    fn label(&mut self, x: i32, baseline: i32, px: f32, col: u32, bold: bool, s: &str, max: i32) {
        self.draw_line(x, baseline, Self::type_size(px), col, bold, s, max, true);
    }
    // Scale numeric readouts down to fit. An ellipsis would change the value.
    fn figures(&mut self, x: i32, baseline: i32, px: f32, col: u32, s: &str, max: i32) {
        self.draw_line(x, baseline, px, col, true, s, max, false);
    }
    fn draw_line(
        &mut self,
        x: i32,
        baseline: i32,
        px: f32,
        col: u32,
        bold: bool,
        s: &str,
        max: i32,
        ellipsis: bool,
    ) {
        if max < 1 || s.is_empty() {
            return;
        }
        let translated = self.strings.get(s);
        let short = if ellipsis {
            self.fit(&translated, px, bold, max)
        } else {
            None
        };
        let s = short.as_deref().unwrap_or(&translated);
        let bitmap = !self.vector_text(s, bold);
        if bitmap
            && self.art.font.as_ref().is_some_and(|f| {
                f.draw(
                    &mut self.canvas,
                    &mut self.cache.lines,
                    &mut self.damage,
                    x,
                    baseline,
                    px,
                    col,
                    bold,
                    s,
                    max,
                )
            })
        {
            return;
        }
        let primary = &self.fonts[bold as usize];
        let select = |ch| font_for(primary, &self.fallback, ch);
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

        let (sx, sy) = self.density();
        let size = ab_glyph::PxScale {
            x: size * sx,
            y: size * sy,
        };
        let mut pen = point(x as f32 * sx, baseline as f32 * sy);
        for c in s.chars() {
            let font = select(c);
            let scale = font.as_scaled(size);
            let id = scale.glyph_id(c);
            self.cache.glyphs.paint(
                &mut self.canvas,
                &mut self.damage,
                font,
                id.with_scale_and_position(size, pen),
                c,
                bold,
                col,
            );
            pen.x += scale.h_advance(id)
        }
    }
    fn footer(&mut self) {
        // Use the full hit-test bounds, including the gap between buttons.
        self.hints.hidden.push([860, 632, 390, 75]);
    }
    fn command_strip(&mut self, back: Option<&str>, confirm: &str, can: bool) {
        use zakuro_core::services::hid::PadState as Pad;
        if let Some(label) = back.filter(|s| !crate::actions::implicit_hint(s)) {
            self.hint(877, 682, 155, Pad::B, label, true);
        } else {
            self.hints.hidden.push([860, 632, 190, 75]);
        }
        if crate::actions::implicit_hint(confirm) {
            self.hints.hidden.push([1050, 632, 200, 75]);
        } else {
            self.hint(1050, 682, 180, Pad::A, confirm, can);
        }
    }
    pub fn prepare_title(&mut self, size: (u32, u32), aspect: f32) {
        // Prepare static art at the final size before starting audio.
        // Keep input, fonts and all animation on the live title page.
        let old_size = (self.canvas.width(), self.canvas.height());
        self.resize(size, aspect);
        self.title_strip(true);
        if (self.canvas.width(), self.canvas.height()) == old_size {
            self.canvas.data_mut().fill(0);
        } else {
            // The new canvas was already transparent above the strip.
            // Avoid touching those pages twice before the first overlay.
            let y = (530 * self.canvas.height() / H).saturating_sub(1);
            let start = (y * self.canvas.width()) as usize * 4;
            self.canvas.data_mut()[start..].fill(0);
            self.damage.clear_canvas();
        }
    }

    fn title_strip(&mut self, clear: bool) {
        let draw = |ui: &mut Self| {
            ui.art(
                "panel",
                [0, 10, 410, 108],
                [-50, 530, 1380, 193],
                0xffffff,
                1.,
            );
            ui.art("title", [0, 0, 320, 54], [0, 570, 1280, 150], 0x9dac85, 0.6);
        };
        if clear {
            self.cached(Layer::TitleStrip, [0, 530, 1280, 190], draw);
        } else {
            draw(self);
        }
    }

    fn title(&mut self, game: &Game, hover: Option<u8>) {
        let items = [
            crate::i18n::NEW_GAME,
            crate::i18n::LOAD_GAME,
            crate::i18n::AUDIO_SETTINGS,
            crate::i18n::ADD_ON_CONTENT,
            crate::i18n::IMPORT_SMTIV_SAVE,
        ];
        let (x, t, w, h) = list_geometry(Page::Title);
        self.title_strip(!game.view.field_prompt);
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
    fn add_ons(&mut self, game: &Game) {
        use crate::i18n::{
            ADD_ON_CONTENT, DLC_CLEAR, DLC_COUNT, DLC_FILE, DLC_HELP, DLC_NONE, DLC_RESTART,
            DLC_SAFE, DLC_SETUP,
        };
        let p = &game.dlc;
        self.panel(182, 174, 916, 350);
        self.rect(183, 174, 914, 3, AQUA);
        self.center(210, 228, 860, 36., AQUA, ADD_ON_CONTENT);
        self.shade(212, 249, 856, 74, 0x183956, 155);
        if let Some(pkg) = &p.package {
            let label = format!(
                "{}    {} / {}",
                self.strings.get(DLC_COUNT),
                p.detected,
                pkg.count
            );
            self.label(238, 295, 29., LIGHT, true, &label, 616);
            self.center(
                849,
                294,
                193,
                24.,
                AQUA,
                &format!("USA   v{}", zakuro_fs::version_name(pkg.version)),
            );
        } else {
            self.center(228, 296, 824, 28., LIGHT, DLC_NONE);
        }
        let detail = if p.confirming {
            DLC_CLEAR
        } else if p.package.is_some() {
            DLC_HELP
        } else {
            DLC_FILE
        };
        self.center(210, 368, 860, 25., LIGHT, detail);
        if let Some(err) = p
            .error
            .as_ref()
            .or_else(|| p.unavailable.as_ref().filter(|_| !p.confirming))
        {
            self.center(210, 412, 860, 23., 0xffbc47, err);
        } else if !p.confirming {
            self.center(
                210,
                412,
                860,
                23.,
                PALE,
                if p.launcher {
                    DLC_SETUP
                } else if p.safe {
                    DLC_SAFE
                } else {
                    DLC_RESTART
                },
            );
        }
        for (x, key, label) in crate::controls::dlc_buttons(game.view) {
            self.key_hint(x, 479, 250, &self.binding(key), label, true);
        }
    }
    fn offline(&mut self, game: &Game) {
        if game.view.mode == 3 {
            return self.add_ons(game);
        }
        let (title, reason, detail) = (
            crate::i18n::IMPORT_SMTIV_SAVE,
            crate::i18n::SMT_IV_SAVE_BONUSES_REQUIRE,
            crate::i18n::THIS_PORT_CANNOT_READ_A,
        );
        self.panel(226, 220, 828, 276);
        self.rect(227, 220, 826, 3, AQUA);
        self.center(246, 273, 788, 36., AQUA, title);
        self.center(246, 333, 788, 27., LIGHT, reason);
        self.center(246, 374, 788, 24., PALE, detail);
        self.cursor(508, 413, 264, 59);
        self.center(508, 451, 264, 26., LIGHT, crate::i18n::CLOSE);
    }
    fn slots(&mut self, game: &Game, hover: Option<u8>) {
        let view = game.view;
        let current = view.row as usize;
        let saved = game.slots[current].as_ref().filter(|s| s.valid);
        let duration = |s: &crate::data::Slot| {
            format!(
                "{}:{:02}:{:02}",
                s.seconds / 3600,
                s.seconds / 60 % 60,
                s.seconds % 60
            )
        };
        if game.choices.is_some() || matches!(view.mode, 10 | 11 | 21) {
            if view.page == Page::Save && view.mode == 11 && game.choices.is_some() && view.ready {
                if let Some(s) = saved {
                    self.edges = true;
                    // Reuse the empty name strip so the preview doesn't
                    // obscure the character between the stats and the reply.
                    let question = format!(
                        "{} {:02}  ·  Lv.{} ?",
                        self.strings.get(crate::i18n::OVERWRITE_SLOT),
                        current + 1,
                        s.level
                    );
                    self.label(514, 75, 23., 0xffbc47, true, &question, 261);
                    self.label(789, 75, 22., AQUA, true, s.description(), 280);
                    self.center(1078, 75, 147, 23., LIGHT, &duration(s));
                }
            }
            return;
        }
        self.edges = true;
        let save = view.page == Page::Save;
        let (x, t, w, h) = list_geometry(view.page);
        self.slot_background(t, h);
        self.label(
            31,
            32,
            29.,
            AQUA,
            true,
            if save {
                crate::i18n::SAVE
            } else {
                crate::i18n::LOAD
            },
            140,
        );
        let status = match (view.mode, game.slots[current].as_ref()) {
            (0..=3, _) => crate::i18n::READING_SAVE_FILES,
            (7..=9, _) if !save => crate::i18n::LOADING,
            (_, Some(slot)) if slot.valid => slot.description(),
            (_, None) if save => crate::i18n::CHOOSE_A_SLOT_TO_SAVE_YOUR_PROGRESS,
            (_, None) => crate::i18n::THERE_IS_NO_SAVED_GAME_IN_THIS_SLOT,
            _ => crate::i18n::THIS_SAVE_FILE_IS_UNAVAILABLE,
        };
        if let Some(s) = saved.filter(|s| status == s.description()) {
            let anchor = x + w * current as i32 + w / 2;
            // Leave the full Luck and Power/Gun readouts visible. The rail
            // follows the selected slot even at the left edge of the sheet.
            let left = 638;
            self.panel(left, t - 100, 624, 89);
            self.rect(left, t - 14, 624, 3, AQUA);
            self.rect(anchor.min(left), t - 13, (left - anchor).max(0), 2, AQUA);
            self.rect(anchor - 25, t - 14, 50, 15, AQUA);
            self.label(left + 14, t - 63, 26., LIGHT, true, s.description(), 315);
            self.label(left + 14, t - 26, 23., AQUA, true, &s.difficulty, 171);
            self.center(left + 183, t - 26, 149, 24., LIGHT, &duration(s));
            for (j, id) in std::iter::once(Some(0))
                .chain(game.slot_faces[current])
                .enumerate()
            {
                let l = left + 339 + 69 * j as i32;
                self.metal_row(l, t - 88, 65, 65);
                if let Some(id) = id {
                    self.bust(id, 0, l + 2, t - 86, 61)
                } else {
                    self.center(l, t - 48, 65, 21., MUTED, "-");
                }
            }
        } else {
            self.center(145, 31, 763, 25., LIGHT, status);
        }
        self.hints.hidden.push([930, 0, 314, 46]);
        for (i, slot) in game.slots.iter().enumerate() {
            let selected = i == current;
            let l = x + i as i32 * w;
            if selected {
                self.cursor(l, t, w - 3, h);
            } else {
                self.metal_row(l, t, w - 3, h);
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
                if i == 0 { crate::i18n::CARD } else { "SD" },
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
                    if s.clear_data {
                        self.rect(l + 164, t + 35, w - 171, 24, AQUA);
                        self.center(l + 165, t + 54, w - 173, 17., BG, crate::i18n::CLEAR_DATA);
                    } else {
                        self.label(l + 167, t + 55, 18., PALE, true, &s.difficulty, w - 173);
                    }
                }
                _ => {
                    let name = if view.mode < 3 {
                        crate::i18n::READING
                    } else if slot.is_some() {
                        crate::i18n::UNAVAILABLE
                    } else {
                        crate::i18n::NO_DATA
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
                crate::i18n::ENTER_A_NAME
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
            crate::i18n::ENTER_CONFIRM,
            220,
        );
    }
    fn stock_counter(&mut self, game: &Game, x: i32, y: i32) {
        if let Some((used, limit)) = game.view.stock {
            self.rect(x, y, 91, 28, 0x111820);
            self.center(x, y + 22, 91, 23., AQUA, &format!("{used}/{limit}"));
        }
    }
    fn unit_overview(&mut self, game: &Game) {
        let top = crate::controls::compact_slot(game.view, 0).1 - 42;
        let left = crate::controls::unit_left(game.view);
        self.metal_row(left, top, 645, 38);
        self.label(
            left + 14,
            top + 28,
            25.,
            LIGHT,
            true,
            crate::i18n::PARTY,
            95,
        );
        self.label(
            left + 115,
            top + 27,
            20.,
            PALE,
            true,
            crate::i18n::STOCK,
            64,
        );
        self.stock_counter(game, left + 181, top + 5);
        if let Some(u) = game
            .unit_source
            .and_then(|i| game.roster.get(i))
            .and_then(Option::as_ref)
        {
            let label = if game.view.mode == 2 {
                crate::i18n::CASTER
            } else if game.unit_source.is_some_and(|i| i < 4) {
                crate::i18n::SWAP
            } else {
                crate::i18n::SUMMON
            };
            self.label(left + 284, top + 28, 22., PALE, true, label, 102);
            self.label(left + 392, top + 28, 23., AQUA, true, &u.name, 236);
        }
        for i in 0..game.view.overview_slots() as usize {
            let (x, y, w, h) = crate::controls::compact_slot(game.view, i);
            self.metal_row(x, y, w, h);
            let group = game.view.group_targets;
            let current = if group == 0 {
                i == game.view.row as usize
            } else {
                group & (1 << i) != 0
            };
            let highlighted = current || game.unit_source == Some(i);
            if highlighted {
                self.shade(x + 2, y + 2, w - 4, h - 4, 0x02cfee, 88);
                self.outline(x, y, w, h, 2, if current { LIGHT } else { AQUA });
            }
            let Some(Some(u)) = game.roster.get(i) else {
                self.center(
                    x,
                    y + 28,
                    w,
                    20.,
                    if highlighted { LIGHT } else { MUTED },
                    crate::i18n::EMPTY,
                );
                continue;
            };
            self.bust(u.portrait, u.ailments, x + 2, y + 2, h - 4);
            if u.lost() {
                self.shade(x + 2, y + 2, w - 4, h - 4, 0x07111a, 101);
                self.condition(u, x + 13, y + 16);
                self.center(x + 40, y + 30, w - 40, 24., 0xffdf56, crate::i18n::LOST);
            } else if u.id != 0 && game.fusion_parents.contains(&u.id) {
                self.shade(x, y, w, h, 0x07111a, 171);
                self.center(x + 40, y + 30, w - 40, 23., 0xb9fa4d, crate::i18n::FUSE);
            } else if i >= 4 && game.roster.iter().take(4).flatten().any(|a| a.id == u.id) {
                self.shade(x, y, w, h, 0x07111a, 171);
                self.center(x + 40, y + 30, w - 40, 23., LIGHT, crate::i18n::PARTY);
            } else {
                self.condition(u, x + 13, y + 16);
                let color = if u.hp == 0 { 0xff554d } else { LIGHT };
                self.label(x + 44, y + 28, 20., color, true, &u.name, w - 49);
                self.shade(x, y, w, h, 0x31f6ff, self.motion.recovery(u.id));
            }
        }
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
            26 => crate::i18n::SWAP,
            2 => crate::i18n::SKILL_LABEL,
            3 => crate::i18n::ITEM_LABEL,
            4 => crate::i18n::PARTY,
            5 | 14 => crate::i18n::EQUIPMENT,
            6 => crate::i18n::QUESTS,
            7 => crate::i18n::DATABASE,
            8 => crate::i18n::CATHEDRAL_OF_SHADOWS,
            9 => crate::i18n::SYSTEM,
            10 => crate::i18n::FUSION,
            11 => crate::i18n::COMPENDIUM,
            12 | 13 => "DDS",
            _ => crate::i18n::CAMP,
        };
        if targeting && game.view.swap_sheet {
            self.party_sheet(game, hover);
            return;
        }
        let party_preview = crate::controls::camp_sidebar(game.view);
        if party_preview {
            if !self.camp_contents(c) {
                self.party_preview(game);
            }
        } else if !targeting && !crate::controls::cathedral(game.view) {
            self.panel(550, 24, 180, 61);
            self.center(550, 65, 180, 32., AQUA, title);
        }
        let first = if targeting {
            (game.view.row.saturating_sub(4) / 8 * 8) as usize
        } else {
            0
        };
        if targeting && game.view.unit_zoom {
            self.unit_overview(game);
        }
        let special = party_preview || game.view.unit_zoom || (!targeting && self.camp_contents(c));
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
                let (left, top) = crate::controls::roster_slot(game.view, i);
                if i == 0 || i == 4 {
                    self.panel(left - 1, top - 37, 649, 35);
                    if game.unit_source.is_some_and(|slot| (i == 0) == (slot < 4)) {
                        if let Some(u) = game
                            .unit_source
                            .and_then(|index| game.roster.get(index))
                            .and_then(Option::as_ref)
                        {
                            self.label(
                                left + 308,
                                top - 11,
                                19.,
                                PALE,
                                true,
                                if game.view.mode == 2 {
                                    crate::i18n::CASTER
                                } else if i == 0 {
                                    crate::i18n::SWAP
                                } else {
                                    crate::i18n::SUMMON
                                },
                                105,
                            );
                            self.label(left + 421, top - 11, 20., AQUA, true, &u.name, 208);
                        }
                    }
                    self.label(
                        left + 16,
                        top - 11,
                        21.,
                        AQUA,
                        true,
                        if i == 0 {
                            if crate::fusion::combat::picking(game.view.mode) {
                                crate::i18n::FUSION
                            } else if game.view.mode == 26 {
                                crate::i18n::SWAP
                            } else {
                                crate::i18n::PARTY
                            }
                        } else {
                            crate::i18n::STOCK
                        },
                        165,
                    );
                    if i == 4 {
                        self.stock_counter(game, left + 186, top - 34);
                    }
                }
                let group = game.view.group_targets;
                let source = group == 0 && game.unit_source == Some(index);
                let current = if group == 0 {
                    game.view.row as usize == index
                } else {
                    group & (1 << index) != 0
                };
                self.metal_row(left, top, 159, 80);
                if source || current {
                    self.shade(
                        left + 2,
                        top + 2,
                        155,
                        76,
                        0x02cfee,
                        if current { 128 } else { 92 },
                    );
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
                    self.bust(u.portrait, u.ailments, left + 3, top + 1, 37);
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
                        if u.hp == 0 { 0xff554d } else { LIGHT },
                        true,
                        &u.name,
                        112 - status_width,
                    );
                    if u.lost() {
                        self.shade(left + 2, top + 2, 155, 76, 0x07111a, 96);
                        self.center(left + 4, top + 65, 151, 30., 0xffdf56, crate::i18n::LOST);
                    } else {
                        self.gauges(left + 10, top + 34, 143, u);
                        if u.id != 0 && game.fusion_parents.contains(&u.id) {
                            self.shade(left + 2, top + 2, 155, 76, 0x07111a, 181);
                            self.center(left + 4, top + 50, 151, 29., 0xb9fa4d, crate::i18n::FUSE);
                        } else if i >= 4
                            && game.roster.iter().take(4).flatten().any(|a| a.id == u.id)
                        {
                            self.shade(left + 2, top + 2, 155, 76, 0x07111a, 181);
                            self.center(left + 4, top + 50, 151, 29., LIGHT, crate::i18n::PARTY);
                        } else if matches!(game.view.mode, 2 | 3) {
                            // A deployed demon shares its HP history with the disabled stock copy.
                            self.shade(left, top, 159, 80, 0x31f6ff, self.motion.recovery(u.id));
                        }
                    }
                } else {
                    self.center(
                        left,
                        top + 50,
                        159,
                        26.,
                        if current || source { LIGHT } else { MUTED },
                        crate::i18n::EMPTY,
                    );
                }
                if source || current {
                    self.outline(
                        left,
                        top,
                        159,
                        80,
                        3,
                        if current { LIGHT } else { 0x49e5ff },
                    );
                    self.outline(left + 3, top + 3, 153, 74, 1, 0x0bdcff);
                }
                continue;
            }
            let left = 60 + 292 * col;
            let top = if row == 0 { 154 } else { 202 + row * 95 };
            if i == 0 || i == 4 {
                self.metal_row(55, top - 39, 1170, 35);
                self.art(
                    "war",
                    [78, 32, 32, 33],
                    [56, top - 38, 1168, 33],
                    0xc6e1ea,
                    0.9,
                );
                self.center(
                    55,
                    top - 13,
                    1170,
                    26.,
                    LIGHT,
                    if i == 0 {
                        crate::i18n::PARTY
                    } else {
                        crate::i18n::STOCK
                    },
                );
                if i == 4 {
                    self.stock_counter(game, 711, top - 36);
                }
            }
            if let Some(u) = slot {
                self.party_frame(left, top, 286, 92, false);
                self.bust(u.portrait, u.ailments, left + 2, top + 1, 90);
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
                if u.lost() {
                    self.shade(left + 2, top + 2, 282, 88, 0x06101c, 96);
                    self.center(left + 95, top + 71, 184, 35., 0xffdf56, crate::i18n::LOST);
                    continue;
                }
                self.gauges(left + 98, top + 33, 181, u);
                if i >= 4 && game.roster.iter().take(4).flatten().any(|a| a.id == u.id) {
                    self.shade(left + 2, top + 2, 282, 88, 0x06101c, 169);
                    self.center(left + 5, top + 58, 276, 33., LIGHT, crate::i18n::PARTY);
                }
            } else {
                self.rect(left, top, 286, 92, 0x15171e);
                self.art(
                    "war",
                    [78, 32, 32, 33],
                    [left, top, 286, 92],
                    0x9eacb8,
                    0.76,
                );
                self.outline(left, top, 286, 92, 2, 0x7d8a92);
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
            // The character sheet uses the lower left for skill affinities
            // and page controls. Keep the description with the target grid.
            let help_y = if game.view.unit_zoom {
                let last = usize::from(game.view.overview_slots().saturating_sub(1));
                let (_, top, _, height) = crate::controls::compact_slot(game.view, last);
                let below = top + height + 7;
                // A full stock leaves no room above the action keys.
                if below + 79 <= 568 {
                    below
                } else {
                    85
                }
            } else {
                156
            };
            self.floating_help(603, help_y, 649, &game.help);
            if game.view.mode != crate::fusion::combat::PLACE {
                self.action_footer(game);
            }
            return;
        }
        let cathedral = crate::controls::cathedral(game.view);
        let rail = t - 23;
        if cathedral {
            let (l, y, width) = crate::controls::CATHEDRAL;
            self.strip(l, y - 26, width, 132);
        } else if party_preview {
            self.strip(
                crate::controls::CAMP_LEFT,
                rail - 10,
                crate::controls::PARTY_COMMAND_WIDTH,
                193,
            );
        } else {
            self.art(
                "panel",
                [0, 11, 410, 110],
                [-38, rail, 1356, 174],
                0xffffff,
                1.,
            );
        }
        let reveal = self.motion.reveal();
        for (i, cmd) in c.entries.iter().enumerate() {
            let left = x + i as i32 * w;
            let selected = i == c.row as usize;
            let lift = self.motion.lift(i as u8, selected);
            let t = t - (12. * lift).round() as i32
                + if cathedral {
                    0
                } else {
                    ((1. - self.motion.reveal()) * 25.) as i32
                };
            if hover == Some(i as u8) {
                self.rect(left + 10, t + h - 5, w - 20, 2, LIGHT);
            }
            // USA v2 0x32ef5c indexes commandmenu.ttd. Coordinates
            // below are 24-pixel cells of its menu_icon001 texture.
            let (a, b) = match cmd.id {
                1 | 9 => (0, 0),
                2 => (0, 2),
                3 => (1, 7),
                4 => (4, 8),
                6 => (5, 5),
                7 => (2, 8),
                8 => (3, 7),
                10 | 48 => (0, 1),
                11 => (0, 3),
                12 | 61 => (0, 9),
                13 => (0, 4),
                14 => (0, 5),
                15 => (0, 6),
                16 => (0, 7),
                17 => (4, 9),
                18 => (0, 8),
                19 | 72 => (1, 0),
                20 | 73 => (1, 1),
                21 | 74 => (1, 2),
                22 | 75 => (1, 3),
                23 | 76 => (1, 4),
                24 | 77 => (1, 5),
                25 | 78 => (1, 6),
                26 | 50 => (1, 8),
                27 => (1, 9),
                28 => (2, 0),
                29 => (2, 2),
                30 | 32 => (2, 3),
                33 | 34 | 37 | 57 => (3, 2),
                35 | 65 => (2, 9),
                36 | 46 => (3, 1),
                38 => (3, 3),
                39 => (3, 5),
                40 => (3, 6),
                41 => (2, 4),
                42 => (3, 8),
                43 => (3, 9),
                44 => (4, 3),
                45 => (3, 0),
                47 => (4, 1),
                49 => (4, 2),
                51 | 52 => (2, 7),
                53 => (2, 6),
                54 => (5, 4),
                55 => (6, 3),
                56 => (6, 4),
                58 => (6, 2),
                59 => (6, 6),
                60 => (6, 8),
                62 => (6, 7),
                63 => (4, 4),
                64 => (6, 5),
                66 => (5, 7),
                67 => (5, 6),
                68 => (5, 8),
                69 => (5, 9),
                70 => (6, 1),
                71 => (6, 0),
                _ => (6, 2),
            };
            let side = if selected { 80 } else { 75 };
            self.command_tile(left + (w - side) / 2, t + 70 - side, side, selected);
            self.art(
                "commands",
                [24 * a, 24 * b, 24, 24],
                [left + w / 2 - 28, t + 6, 56, 56],
                if selected { 0xffffff } else { 0x1b160e },
                1.,
            );
            if cmd.dim && (!selected || matches!(cmd.id, 11 | 13 | 14)) {
                self.shade(
                    left + (w - side) / 2,
                    t + 70 - side,
                    side,
                    side,
                    0x080909,
                    104,
                );
            }
            if cmd.notice {
                let dest = [
                    left + (w + side) / 2 - if w < 108 { 31 } else { 18 },
                    t + 58 - side,
                    40,
                    40,
                ];
                self.art("list", [128, 33, 22, 22], dest, 0xffffff, 1.);
                // The notice pulses even on an unselected command, and can
                // overlap the selected tile's glow.
                self.damage.track(&mut self.canvas, dest, false);
                self.art(
                    "list",
                    [128, 55, 22, 22],
                    dest,
                    0xffffff,
                    0.08 + 0.36 * self.motion.pulse(),
                );
            }
            self.center(
                left + if w < 108 { 2 } else { 8 },
                t + 91,
                w - if w < 108 { 4 } else { 16 },
                if w < 108 { 22. } else { 26. },
                if selected {
                    AQUA
                } else if cmd.dim {
                    MUTED
                } else {
                    LIGHT
                },
                if cmd.id == 7 && !self.strings.custom(cmd.label()) {
                    crate::i18n::MIDO
                } else {
                    cmd.label()
                },
            );
        }
        if !cathedral && reveal < 1. {
            // Animate the command rail independently from the party panel.
            let alpha = (255. * reveal) as u16;
            let row = |y: u32| (y * self.canvas.height() / H * self.canvas.width() * 4) as usize;
            let range = row(rail as u32)..row((rail + 162) as u32);
            for byte in &mut self.canvas.data_mut()[range] {
                *byte = (*byte as u16 * alpha / 255) as u8;
            }
        }
        if cathedral {
            let (l, y, width) = crate::controls::CATHEDRAL;
            self.strip(l, y + 106, width, 52);
            self.rect(l, y + 106, width, 1, 0x648698);
            if let Some(cmd) = c.entries.get(c.row as usize) {
                self.label(l + 14, y + 140, 23., LIGHT, false, &cmd.help, width - 28);
            }
            self.hints.hidden.push([l, y + 158, width, 51]);
            return;
        }
        if let Some(cmd) = c.entries.get(c.row as usize) {
            if party_preview {
                let width = crate::controls::PARTY_COMMAND_WIDTH;
                let x = crate::controls::CAMP_LEFT;
                self.rect(x + 12, t + 112, width - 24, 1, 0x719fb0);
                if !self.motion.inspecting() {
                    let empty = cmd.dim && matches!(cmd.id, 11 | 13 | 14);
                    let help = if empty { crate::i18n::EMPTY } else { &cmd.help };
                    self.center(
                        x + 14,
                        t + 144,
                        width - 28,
                        25.,
                        if empty { AQUA } else { LIGHT },
                        help,
                    );
                }
            } else {
                self.panel(30, 648, 778, 49);
                self.label(52, 681, 23., LIGHT, false, &cmd.help, 738);
            }
        }
        self.camp_keys(game.view);
        if !party_preview {
            self.footer();
        }
    }
    fn camp_keys(&mut self, view: crate::game::View) {
        for (x, y, w, key, label) in crate::actions::camp_keys(view) {
            if !self.motion.inspecting()
                && (view.page == Page::Camp
                    || matches!(
                        view.mode,
                        2 | 3
                            | crate::camp::APP
                            | 108
                            | 109
                            | crate::fusion::COMPACT
                            | crate::fusion::RECIPE
                            | crate::fusion::INHERIT
                            | crate::fusion::PARENTS
                    ))
            {
                self.hints.hidden.push([x, y, w, 47]);
                continue;
            }
            self.hint(x, y + 30, w, key, label, true);
        }
    }
    fn gauges(&mut self, x: i32, y: i32, w: i32, u: &crate::battle::Unit) {
        let step = if w < 160 { 22 } else { 28 };
        for i in 0..2 {
            self.gauge(x, y + step * i as i32, w, u, i, step);
        }
    }
    fn gauge(&mut self, x: i32, y: i32, w: i32, u: &crate::battle::Unit, i: usize, step: i32) {
        let (v, m, tag, c) = if i == 0 {
            (
                u.hp,
                u.max_hp,
                "HP",
                if u.hp as u32 * 4 <= u.max_hp as u32 {
                    0xff5242
                } else {
                    0xffc43c
                },
            )
        } else {
            (u.mp, u.max_mp, "MP", 0x28cff8)
        };
        let small = step < 25;
        let num = if small { 44 } else { 57 };
        let label = if small { 27 } else { 33 };
        let top = y + step - 10;
        let track = w - num - 3;
        // The bevel runs behind the HP / MP label, above the gauge.
        for j in 0..step - 12 {
            self.rect(
                x,
                y + j + 1,
                track * 4 / 5 - j,
                1,
                if j < 2 { 0x98a8b8 } else { 0xd5d5d2 },
            );
        }
        self.rect(x - 1, top - 1, track + 2, 10, 0x020406);
        self.rect(x, top, track, 8, 0x383a44);
        let progress = (track as f32 * self.motion.value(u.id, i, v).min(m as f32)
            / m.max(1) as f32)
            .round() as i32;
        self.rect(x, top, progress, 8, c);
        self.shade(x, top, progress, 2, 0xffffff, 104);
        self.shade(x, top + 6, progress, 2, 0x130a07, 100);
        self.label(
            x,
            y + step - 9,
            if small { 15. } else { 17. },
            c,
            true,
            tag,
            label,
        );
        self.center(
            x + w - num,
            y + step - 6,
            num,
            if small { 20. } else { 25. },
            if i == 0 && v == 0 { 0xff624e } else { LIGHT },
            &v.to_string(),
        );
    }
    fn prompt(&mut self, game: &Game, hover: Option<u8>) {
        let c = game.choices.as_ref().unwrap();
        let (l, t, w, h) = crate::controls::geometry(game.view);
        if game.view.prompt_controls() {
            for (x, y, key, label) in crate::controls::prompt_keys(game.view) {
                if crate::actions::implicit_hint(label)
                    || label == crate::i18n::CANCEL
                    || game.view.page == Page::Stats
                    || crate::controls::partner_prompt(game.view)
                    || crate::controls::story_reply(game.view)
                    || (game.view.page == Page::Save && game.view.mode == 11)
                {
                    self.hints.hidden.push([x, y, 130, 46]);
                    continue;
                }
                self.shade(x, y, 129, 46, BG, 230);
                self.hint(x + 3, y + 30, 124, key, label, true);
            }
        }
        if game.view.reading_question() {
            return;
        }
        if game.view.page == Page::Hidden {
            if t >= 219 {
                self.floating_help(l - 9, t - 12 - 79, w + 18, &game.help);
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
        if across
            || crate::controls::story_reply(game.view)
            || (game.view.page == Page::Save && game.view.mode == 11)
            || (game.view.page == Page::Battle && game.view.mode == 29)
        {
            self.rect(l, t, w * cols, rows * h - 3, 0x080c0e);
        } else {
            self.panel(l - 9, t - 12, w * cols + 18, rows * h + 21);
        }
        for (i, line) in c.lines.iter().enumerate() {
            let l = l + i as i32 % cols * w;
            let y = t + i as i32 / cols * h;
            let selected = i == c.row as usize;
            if selected {
                self.cursor(l, y, w, h - 3);
            } else {
                self.metal_row(l, y, w, h - 3);
            }
            if hover == Some(i as u8) {
                self.rect(l + w - 5, y + 2, 3, h - 8, LIGHT);
            }
            let bubble = c.speech.as_ref().filter(|s| s.rows & (1 << i) != 0);
            if bubble.is_some() {
                let scale = ((h - 4) / 22).clamp(1, 2);
                let x = l + w - 17 - 32 * scale;
                let y = y + (h - 3 - 22 * scale) / 2;
                self.art(
                    "selection",
                    [51, 106, 32 | 0x8000, 22],
                    [x, y, 32 * scale, 22 * scale],
                    0xffffff,
                    1.,
                );
                for (dot, alpha) in self.motion.speech_dots().into_iter().enumerate() {
                    self.shade(
                        x + (9 + dot as i32 * 6) * scale,
                        y + 7 * scale,
                        2 * scale,
                        2 * scale,
                        0x4a4a4a,
                        alpha,
                    );
                }
            }
            self.label(
                l + 42,
                y + h / 2 + 7,
                (if selected { 32f32 } else { 28f32 }).min(h as f32 - 4.),
                if selected { AQUA } else { LIGHT },
                true,
                line,
                w - 62 - if bubble.is_some() { 76 } else { 0 },
            );
        }
    }
    pub fn compose(
        &mut self,
        game: &Game,
        pointer: Option<(f32, f32)>,
        keyboard: Option<(&Request, &str)>,
    ) -> bool {
        let hover = match pointer.and_then(|p| self.intent_at(game.view, p)) {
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
        let v = game.view;
        if game.hold_grid && keyboard.is_none() {
            return self.active;
        }
        let timed = self.compact_actions()
            && v.choice.is_none()
            && !v.confirming
            && keyboard.is_none()
            && matches!(
                v.page,
                Page::Camp
                    | Page::Battle
                    | Page::List
                    | Page::Units
                    | Page::Dialogue
                    | Page::Level
                    | Page::Stats
            )
            && !crate::actions::speaking(v);
        let alpha = timed.then(|| self.motion.hint_alpha());
        let inspecting = self.motion.inspecting();
        let stable = self.hints.alpha == alpha && self.hints.inspecting == inspecting;
        self.hints.inspecting = inspecting;
        self.hints.alpha = alpha;
        if stable && self.key.as_ref() == Some(&key) {
            return self.active;
        }
        let same = self
            .key
            .as_ref()
            .is_some_and(|old| old.0 == key.0 && old.1 == key.1 && old.2.is_none());
        // A fade invalidates the cached static part of a toolbar too.
        let paint = self.start_paint(game, stable && same, keyboard.is_some());
        self.key = Some(key);
        self.generation = self.generation.wrapping_add(1);
        if !paint {
            return self.active;
        }
        self.hints.hidden.clear();
        self.active = true;
        self.edges = false;
        if game.view.field_prompt {
            self.field(game);
        }
        match game.view.page {
            Page::Name => self.name_form(game, hover),
            Page::Whisper => self.whisper(game, hover),
            Page::Stats => self.allocate(game, hover),
            Page::Dialogue | Page::Level => {
                if let Some(summary) = &game.results {
                    self.results(summary, game.view, hover)
                } else {
                    // Mido takes over the buttons while the accident panel
                    // remains visible. Never carry Skip into his dialogue.
                    if let Some(list) = game.list.as_ref().filter(|l| {
                        game.view.page == Page::Dialogue
                            && l.mode == crate::fusion::CEREMONY
                            && !l.ready
                            && l.heading == crate::i18n::FUSION_ERROR
                    }) {
                        self.fusion_ceremony(list);
                    }
                    if game.dds_message {
                        self.panel(236, 603, 808, 62);
                        self.center(
                            255,
                            644,
                            770,
                            25.,
                            AQUA,
                            crate::i18n::DDS_AND_STREETPASS_REQUIRE_NINTENDO,
                        );
                    }
                    if game.settings.is_some() {
                        self.settings(game, None);
                    }
                    if game.view.mode == crate::dialogue::BATTLE_TUTORIAL {
                        self.tutorial_party(game);
                    }
                    self.dialogue(game.view, hover)
                }
            }
            Page::List if game.choices.is_none() => self.inventory(game, hover),
            Page::List
                if matches!(
                    game.view.mode,
                    crate::results::REPLACE | crate::camp::PARTNER
                ) =>
            {
                self.inventory(game, None)
            }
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
            Page::Offline => self.offline(game),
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
        if let Some(offer) = &game.partner_offer {
            self.partner_offer(offer);
        }
        if let Some(change) = &game.skill_change {
            self.skill_change(change, game.choices.is_some());
            self.active = true;
        }
        if game.choices.is_some() {
            self.prompt(game, hover);
            self.active = true
        }
        if let Some((req, text)) = keyboard {
            self.keyboard(req, text);
            self.active = true
        }
        if !self.finish_paint() {
            self.invalidate();
            return self.compose(game, pointer, keyboard);
        }
        self.compose_summon();
        self.active
    }

    // The optional summon painting is screen-sized. Keep pointer inversion
    // on the normal roster layout while presenting the two layers together.
    pub fn output(&self, size: (u32, u32), aspect: f32) -> (&Pixmap, layout::Layout, f32) {
        let mut l = self.fit.layout(size, aspect, self.edges);
        if let Some(preview) = &self.preview {
            l.left = (size.0 as f32 - preview.width() as f32) * 0.5;
            l.top = (size.1 as f32 - preview.height() as f32) * 0.5;
            l.scale = preview.height() as f32 / H as f32;
            (preview, l, preview.width() as f32 / W as f32)
        } else {
            let k = l.scale;
            (&self.canvas, l, k)
        }
    }
    pub fn presentation(&self) -> (f32, f32) {
        if self.key.as_ref().is_some_and(|key| key.2.is_some()) {
            (1., 0.)
        } else {
            self.motion.transform()
        }
    }
    /// Native offline capture composites on the CPU. Filtered output includes the UI on the GPU.
    pub fn capture(
        &self,
        rgba: &[u8],
        w: u32,
        h: u32,
        aspect: f32,
        output_h: u32,
        movie: bool,
    ) -> Pixmap {
        let src = PixmapRef::from_bytes(rgba, w, h).unwrap();
        let output_w = (output_h as f32 * aspect).round() as u32;
        let mut out = Pixmap::new(output_w, output_h).unwrap();
        let transform = if movie {
            let [left, top, width, height] = crate::film::crop(w, h, aspect);
            let x = output_w as f32 / width;
            let y = output_h as f32 / height;
            Transform::from_row(x, 0., 0., y, -left * x, -top * y)
        } else {
            Transform::from_scale(output_w as f32 / w as f32, output_h as f32 / h as f32)
        };
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        out.draw_pixmap(0, 0, src, &paint, transform, None);
        if self.active {
            let (canvas, layout, kx) = self.output((output_w, output_h), aspect);
            let k = layout.scale;
            let (opacity, dy) = self.presentation();
            for (start, rows, top) in layout.bands() {
                let (cw, ch) = (canvas.width(), canvas.height());
                let y0 = start * ch / H;
                let y1 = (start + rows) * ch / H;
                if y1 <= y0 {
                    continue;
                }
                let slice = &canvas.data()[(y0 * cw * 4) as usize..(y1 * cw * 4) as usize];
                let strip = PixmapRef::from_bytes(slice, cw, y1 - y0).unwrap();
                for (col, width, left) in layout.columns() {
                    let clipped;
                    let section = if width == W {
                        strip
                    } else {
                        let x0 = col * cw / W;
                        let x1 = (col + width) * cw / W;
                        clipped = strip
                            .clone_rect(
                                tiny_skia::IntRect::from_xywh(x0 as i32, 0, x1 - x0, y1 - y0)
                                    .unwrap(),
                            )
                            .unwrap();
                        clipped.as_ref()
                    };
                    let transform = Transform::from_row(
                        kx * width as f32 / section.width() as f32,
                        0.,
                        0.,
                        k * rows as f32 / (y1 - y0) as f32,
                        left,
                        top + dy * k,
                    );
                    out.draw_pixmap(
                        0,
                        0,
                        section,
                        &PixmapPaint { opacity, ..paint },
                        transform,
                        None,
                    );
                }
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
