//! The confirm badge is baked into each field billboard. Replace it in
//! texture space so the guest still owns perspective, clipping and timing.
use super::*;
use crate::preferences::Menu;
use zakuro_gpu::raster::TextureOverride;

const SIGNS: &[(&str, i32, i32)] = &[
    ("action_break", 223, 24),
    ("action_down", 220, 24),
    ("action_in", 200, 23),
    ("action_investigation", 223, 24),
    ("action_jump", 230, 24),
    ("action_talk", 206, 24),
    ("action_talk_short", 155, 23),
    ("action_up", 195, 23),
    ("area_exit2", 225, 58),
    ("area_ride", 213, 58),
];

impl Ui {
    pub fn field_icons(
        &self,
        system: &mut zakuro_core::System,
        menu: &Menu,
        last: &mut Option<(crate::pad::Legends, sdl3::gamepad::Button)>,
    ) {
        let binding = menu.pad_prompts.then_some((menu.legends, menu.buttons[0]));
        if *last == binding {
            return;
        }
        let Some(title) = system.title.as_ref() else {
            return;
        };
        *last = binding;
        let mut images = Vec::new();
        let label = binding.map(|(legends, button)| legends.name(button));
        if let Some(key) = label.as_deref().filter(|&key| key != "A") {
            let text = match key {
                crate::i18n::CIRCLE => "○".into(),
                crate::i18n::CROSS => "×".into(),
                crate::i18n::SQUARE => "□".into(),
                crate::i18n::TRIANGLE => "△".into(),
                _ => self.strings.get(key),
            };
            for &(name, x, y) in SIGNS {
                let path = format!("tex/stex/map/{name}.stex");
                let Some(raw) = mido::art::read(title, &path) else {
                    continue;
                };
                let Some((format, width, height, bytes)) = mido::art::texture(&raw) else {
                    continue;
                };
                if width != 256 || !matches!(height, 64 | 128) {
                    continue;
                }
                let mut pixels = vec![[0; 4]; (width * height) as usize];
                if !zakuro_gpu::raster::decode_texture(format, width, height, bytes, &mut pixels) {
                    continue;
                }
                self.badge(&mut pixels, x, y, &text);
                images.push(TextureOverride {
                    format,
                    width,
                    height,
                    source: bytes.to_vec(),
                    rgba: pixels.into(),
                });
            }
        }
        system.gpu.set_texture_overrides(images);
    }

    fn badge(&self, pixels: &mut [[u8; 4]], x: i32, y: i32, text: &str) {
        let ink = [49, 206, 248, 255];
        let bg = [5, 18, 26, 255];
        for dy in -16..=16 {
            for dx in -16..=16 {
                let r = dx * dx + dy * dy;
                if r <= 256 {
                    pixels[((y + dy) * 256 + x + dx) as usize] =
                        if (170..=225).contains(&r) { ink } else { bg };
                }
            }
        }
        let font = |c| font_for(&self.fonts[1], &self.fallback, c);
        let advance = |c: char| font(c).as_scaled(26.).h_advance(font(c).glyph_id(c));
        let width = text.chars().map(advance).sum::<f32>();
        let scale = (24. / width).min(1.);
        let mut left = x as f32 - width * scale / 2.;
        for c in text.chars() {
            let f = font(c);
            let g = f
                .glyph_id(c)
                .with_scale_and_position(26. * scale, point(left, y as f32 + 8. * scale));
            if let Some(shape) = f.outline_glyph(g) {
                let p = shape.px_bounds().min;
                shape.draw(|i, j, a| {
                    let (u, v) = (p.x as i32 + i as i32, p.y as i32 + j as i32);
                    if (u - x).abs() <= 13 && (v - y).abs() <= 13 {
                        pixels[(v * 256 + u) as usize] = std::array::from_fn(|k| {
                            (bg[k] as f32 * (1. - a) + ink[k] as f32 * a) as u8
                        });
                    }
                });
            }
            left += advance(c) * scale;
        }
    }
}
