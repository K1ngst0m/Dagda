use super::*;
use crate::battle::Unit;
const CYAN: u32 = 0x41ddff;
const CARD_WIDTH: i32 = 252;
use crate::actions::{CARD_HEIGHT, PARTNER_HEIGHT, PARTY_TOP};
impl Ui {
    pub(super) fn condition(&mut self, unit: &Unit, x: i32, y: i32) {
        self.condition_tile(unit, x, y, 24);
    }
    pub(super) fn condition_tile(&mut self, unit: &Unit, x: i32, y: i32, size: i32) {
        // Bit positions follow the status selector. Bit 2 is never
        // presented by the party strip. All tiles are in st_icon.
        const ICONS: [(u16, i32, i32); 12] = [
            (1, 0, 12),
            (3, 24, 12),
            (4, 24, 36),
            (5, 24, 0),
            (6, 12, 0),
            (7, 0, 0),
            (8, 36, 0),
            (9, 48, 0),
            (10, 12, 12),
            (11, 36, 24),
            (12, 24, 24),
            (13, 12, 24),
        ];
        let icons = ICONS
            .iter()
            .copied()
            .filter(|(bit, _, _)| unit.ailments & (1 << bit) != 0);
        let count = icons.clone().count();
        if count == 0 {
            return;
        }
        // Party panel cycles every 24 game frames, sliding for the last
        // four. Crop both tiles in source space to stay inside the face.
        if count > 1 {
            self.damage
                .track(&mut self.canvas, [x, y, size, size], true);
        }
        let tick = self.motion.status_phase();
        let index = (tick / 48) as usize % count;
        let shift = if count == 1 {
            0
        } else {
            ((tick % 48).saturating_sub(40) * 3 / 2) as i32
        };
        for (n, dx) in [(index, -shift), ((index + 1) % count, 13 - shift)] {
            let skip = (-dx).max(0);
            let offset = dx.max(0);
            let width = 12 - skip - offset;
            if width <= 0 {
                continue;
            }
            let (_, l, t) = icons.clone().nth(n).unwrap();
            self.art(
                "status",
                [l + skip, t, width, 12],
                [
                    x + (size * offset + 6) / 12,
                    y,
                    (size * width + 6) / 12,
                    size,
                ],
                0xffffff,
                1.,
            );
        }
    }
    fn turn_badge(&mut self, x: i32, y: i32, rank: u8) {
        self.art("war", [96, 0, 22, 12], [x, y, 33, 18], 0xffffff, 1.);
        self.art(
            "war",
            [118, i32::from(rank) * 10, 10, 10],
            [x + 9, y + 1, 15, 15],
            0xffffff,
            1.,
        );
    }
    pub(super) fn party_frame(&mut self, x: i32, y: i32, w: i32, h: i32, active: bool) {
        self.cached(Layer::Party, [x - 2, y - 2, w + 4, h + 4], |ui| {
            ui.rect(x - 2, y - 2, w + 4, h + 4, 0x010204);
            ui.rect(x, y, w, h, 0x14171a);
            ui.art("party", [0, 0, 77, 39], [x, y, w, h], 0xffffff, 0.9);
            ui.art(
                "war",
                [77, 0, 18, 30],
                [x + 2, y + 2, h - 4, h - 4],
                0xc0c4c9,
                0.85,
            );
            ui.art(
                "war",
                [78, 32, 32, 33],
                [x + 1, y + 1, h - 2, h - 2],
                0xcfd3d7,
                0.9,
            );
            ui.rect(x + h, y + 1, w - h - 1, 29, 0x272934);
            ui.art(
                "list",
                [115, 109, 140, 19],
                [x + h, y + 1, w - h - 1, 29],
                0xeeeeff,
                0.94,
            );
            ui.rect(x + h, y + 29, w - h - 1, 2, 0x040506);
            ui.outline(x, y, w, h, 2, 0x72828c);
        });
        if active {
            self.art(
                "party",
                [162, 30, 86, 49],
                [x - 8, y - 7, w + 16, h + 14],
                0xdaffff,
                0.70 + 0.3 * self.motion.pulse(),
            );
            self.outline(x, y, w, h, 2, 0x9ef4ff);
        }
    }
    fn battle_portrait(&mut self, unit: &Unit, x: i32, y: i32, size: i32) {
        self.combat_face(unit.portrait, unit.ailments, x, y, size);
        if unit.ailments & 0x10 == 0 {
            return;
        }
        // The guest adds warm light to the whole portrait tile, including
        // the plate behind the artwork. Badges are drawn afterwards.
        self.damage
            .track(&mut self.canvas, [x, y, size, size], true);
        let alpha = self.motion.smirk(unit.id);
        if add_light(&mut self.canvas, [x, y, size, size], alpha) {
            return;
        }
        let mut light = Paint {
            blend_mode: tiny_skia::BlendMode::Plus,
            ..Default::default()
        };
        light.set_color_rgba8(255, 178, 20, alpha);
        if let Some(tile) = Rect::from_xywh(x as f32, y as f32, size as f32, size as f32) {
            let tf = self.transform();
            self.canvas.fill_rect(tile, &light, tf, None);
        }
    }
    fn skill_grid(&mut self, b: &crate::battle::Battle, help: &[String], hover: Option<u8>) {
        let i = b.actor as usize;
        let Some(Some(u)) = b.party.get(i) else {
            return;
        };
        let top = 583;
        self.party_frame(20, top, 386, 44, true);
        self.battle_portrait(u, 22, top + 1, 42);
        self.condition_tile(u, 45, top + 24, 18);
        if let Some(rank) = b.order[i] {
            self.turn_badge(20, top - 2, rank);
        }
        self.figures(72, top + 29, 24., AQUA, &u.name, 144);
        self.gauge(222, top + 2, 172, u, 0, 20);
        self.gauge(222, top + 22, 172, u, 1, 20);
        self.strip(20, top + 44, 386, 76);
        for (j, line) in self.wrap(help, 20., false, 372, 3).iter().enumerate() {
            self.label(28, top + 65 + 23 * j as i32, 20., LIGHT, false, line, 370);
        }
        let start = b.skill_start as usize;
        let selected = b.row as usize;
        let n = b.rows.len().saturating_sub(start).min(6);
        for pos in (0..n)
            .filter(|pos| *pos + start != selected)
            .chain(selected.checked_sub(start).filter(|&p| p < n))
        {
            let j = pos + start;
            let Some(name) = b.rows.get(j) else { continue };
            let on = j == selected;
            let (x, y, w, _) = crate::controls::skill_cell(pos as u8);
            if on {
                let extra = 8 + (self.motion.slide() * 8.) as i32;
                self.focus_bar(x - extra, y - 4, w + extra, 46, true);
            } else {
                self.metal_row(x, y, w, 38);
            }
            if hover == Some(j as u8) && !on {
                self.outline(x, y, w, 38, 2, LIGHT);
            }
            let cost = b.costs.get(j).copied().unwrap_or_default();
            let blocked = cost > 0 && (b.sealed || cost > u32::from(u.mp));
            if let Some(code) = b.icons.get(j).copied().flatten() {
                let sz = if on { 38 } else { 31 };
                self.affinity_icon(
                    code,
                    if on { x - 10 } else { x + 4 },
                    y + 19 - sz / 2,
                    sz,
                    b.affinities.get(j).copied().unwrap_or_default(),
                    on,
                );
            }
            self.figures(
                x + 42,
                y + if on { 30 } else { 28 },
                if on { 31. } else { 26. },
                if blocked {
                    MUTED
                } else if on {
                    AQUA
                } else {
                    LIGHT
                },
                name,
                if cost > 0 { 246 } else { 342 },
            );
            if cost > 0 {
                self.price_mp(x + w - 100, y + 19, cost, blocked, on);
            }
        }
        if b.rows.len() > 6 {
            self.scroll_rail(1248, 584, 118, start, n, b.rows.len());
        }
    }
    fn command_party(&mut self, b: &crate::battle::Battle, above: i32) {
        let step = 141;
        let mut x = 20;
        let y = 588 - above;
        for (i, slot) in b
            .party
            .iter()
            .chain(std::iter::once(&b.partner))
            .enumerate()
        {
            let Some(u) = slot else { continue };
            let partner = i == 4;
            let active = !partner && b.party_focus() == Some(i);
            let w = step - 4;
            let h = 108;
            self.strip(x, y, w, h);
            self.art("list", [115, 109, 140, 19], [x, y, w, 58], 0xe8ebfa, 0.87);
            self.art(
                "war",
                [78, 32, 32, 33],
                [x + 2, y + 2, 54, 54],
                0xffffff,
                0.9,
            );
            if partner {
                self.partner_face(u.id, x + 2, y + 2, 54);
            } else {
                self.battle_portrait(u, x + 2, y + 2, 54);

                self.condition_tile(u, x + 36, y + 1, 19);
                if u.hp == 0 {
                    self.center(x, y + 44, 55, 21., 0xff7061, crate::i18n::KO);
                }
            }
            let lv = if partner {
                self.strings.get(crate::i18n::ASSIST).to_string()
            } else {
                format!("Lv.{}", u.level)
            };
            self.center(x + 55, y + 22, w - 56, 19., PALE, &lv);
            self.figures(
                x + 57,
                y + 47,
                22.,
                if active { AQUA } else { LIGHT },
                &u.name,
                w - 61,
            );
            self.gauge(x + 7, y + 60, w - 14, u, 0, 21);
            if !partner {
                self.gauge(x + 7, y + 82, w - 14, u, 1, 21);
            } else {
                for k in 0..8 {
                    for j in 0..15 {
                        let l = x + 9 + k * 15 + (14 - j) / 3;
                        self.rect(
                            l,
                            y + 86 + j,
                            13,
                            1,
                            if k < i32::from(b.assist) {
                                if j < 3 {
                                    0xb3ffff
                                } else {
                                    0x3bcdec
                                }
                            } else {
                                0x474858
                            },
                        );
                    }
                }
                if b.assist == 8 {
                    self.center(x, y + 102, w, 20., LIGHT, crate::i18n::MAX);
                }
            }
            if active {
                self.art(
                    "party",
                    [162, 30, 86, 49],
                    [x - 6, y - 6, w + 12, h + 12],
                    0xdaffff,
                    0.7 + 0.3 * self.motion.pulse(),
                );
                self.outline(x, y, w, h, 3, 0x98faff);
            } else {
                self.outline(x, y, w, h, 1, 0x8996aa);
            }
            if !partner && u.hp > 0 {
                if let Some(rank) = b.order[i] {
                    self.turn_badge(x + 1, y - 8, rank);
                }
            }
            x += step;
        }
    }
    fn vitals(&mut self, x: i32, y: i32, unit: &Unit, active: bool) {
        self.party_frame(x, y, CARD_WIDTH, CARD_HEIGHT, active);
        self.battle_portrait(unit, x + 2, y + 2, CARD_HEIGHT - 4);
        self.label(x + 91, y + 23, 22., LIGHT, true, &unit.name, 103);
        self.center(
            x + 194,
            y + 23,
            56,
            18.5,
            PALE,
            &format!("Lv.{}", unit.level),
        );
        for i in 0..2 {
            self.gauge(x + 91, y + 32 + i as i32 * 25, 156, unit, i, 25);
        }
    }
    fn partner_vitals(&mut self, u: &Unit, y: i32, assist: u8) {
        let x = 23;
        self.party_frame(x, y, CARD_WIDTH, PARTNER_HEIGHT, false);
        self.partner_face(u.id, x + 2, y + 2, PARTNER_HEIGHT - 4);
        self.label(x + 62, y + 22, 21., LIGHT, true, &u.name, 84);
        self.gauge(x + 149, y + 3, 99, u, 0, 23);
        self.label(x + 62, y + 50, 18., LIGHT, true, crate::i18n::ASSIST, 55);
        if assist == 8 {
            self.damage
                .track(&mut self.canvas, [x + 119, y + 33, 126, 19], false);
        }
        let pulse = self.motion.pulse();
        for n in 0..8 {
            let on = n < assist;
            let l = x + 120 + i32::from(n) * 15;
            for j in 0..19 {
                let left = l + (18 - j) / 3;
                self.rect(left - 1, y + 33 + j, 15, 1, 0x020305);
                self.shade(
                    left,
                    y + 33 + j,
                    12,
                    1,
                    if on {
                        if j < 3 {
                            0xb3ffff
                        } else {
                            0x3bcdec
                        }
                    } else {
                        0x474858
                    },
                    if assist == 8 {
                        (167. + pulse * 88.) as u8
                    } else {
                        255
                    },
                );
            }
        }
        if assist == 8 {
            self.center(x + 140, y + 50, 85, 20., LIGHT, crate::i18n::MAX);
        }
    }
    fn hit_label(&mut self, mark: crate::battle::Callout, cy: i32) {
        use crate::battle::HitKind::*;
        let (key, crop, tint) = match mark.kind {
            Critical => (crate::i18n::HIT_CRITICAL, [0, 64, 92, 24], 0xff0044),
            Weak => (crate::i18n::HIT_WEAK, [0, 89, 65, 18], 0xffcc00),
            Block => (crate::i18n::HIT_BLOCK, [0, 110, 65, 18], 0x5eeaff),
            Miss => (crate::i18n::HIT_MISS, [70, 89, 54, 18], 0x43beff),
        };
        let a = f32::from(mark.alpha) / 255.;
        let k = i32::from(mark.scale);
        let cx = 386 + (k - 100) * 3 / 5;
        let bounds = |w, h| {
            let w = w * k / 100;
            let h = h * k / 100;
            [cx - w / 2, cy - h / 2, w, h]
        };
        let original = self.strings.use_english_art(key) && self.art.sheets.contains_key("hit");
        if mark.kind == Critical || !original {
            self.art("hit", [0, 28, 128, 36], bounds(184, 49), tint, a);
        }
        if original {
            self.art(
                "hit",
                crop,
                bounds(crop[2] * 3 / 2, crop[3] * 3 / 2),
                tint,
                a,
            );
        } else {
            let [x, y, w, h] = bounds(148, 32);
            self.center(x, y + h * 4 / 5, w, 24. * k as f32 / 100., LIGHT, key);
        }
    }
    fn impact(&mut self, u: &Unit, y: i32, value: i32, slot: usize) {
        let [primary, weak] = self.motion.hits(slot);
        if let Some(mark) = primary {
            self.hit_label(mark, y + if weak.is_some() { 10 } else { 23 });
        }
        if let Some(mark) = weak {
            self.hit_label(mark, y + if primary.is_some() { 40 } else { 23 });
        }
        let height = if slot == 4 {
            PARTNER_HEIGHT
        } else {
            CARD_HEIGHT
        };
        if u.hp == 0 && u.max_mp > 0 {
            self.shade(25, y + 2, height - 4, height - 4, BG, 171);
            self.center(
                23,
                y + height / 2 + 8,
                height,
                26.,
                0xff564f,
                crate::i18n::KO,
            );
        }
        if value == 0 {
            return;
        }
        let t = self.motion.hit_progress(u.id);
        let color = if value > 0 { 0x65fda6 } else { 0xff1829 };
        self.shade(23, y, CARD_WIDTH, height, color, ((1. - t) * 132.) as u8);
        // Keep the amount on one trajectory when its label arrives later.
        let top = y + 54 - (t * 9.) as i32;
        if !self.art.sheets.contains_key("hit_digits") {
            self.center(318, top + 35, 136, 34., color, &format!("{value:+}"));
            return;
        }
        let number = value.unsigned_abs().to_string();
        let x = 386 - 12 * number.len() as i32;
        for (i, digit) in number.bytes().enumerate() {
            let n = i32::from(digit - b'0');
            self.art(
                "hit_digits",
                [n % 5 * 18, n / 5 * 26, 18, 26],
                [x + i as i32 * 24 - 4, top, 32, 46],
                color,
                1.,
            );
        }
    }
    pub(super) fn tutorial_party(&mut self, game: &Game) {
        let Some(b) = game.battle.as_ref() else {
            return;
        };
        let members = b.party.iter().flatten().count() as i32 + i32::from(b.partner.is_some());
        let left = (1280 - 125 * members) / 2;
        self.compact_party(b, left, 666);
    }
    fn caster(&mut self, b: &crate::battle::Battle, x: i32, w: i32) {
        let i = b.actor as usize;
        let Some(Some(u)) = b.party.get(i) else {
            return;
        };
        self.party_frame(x, 8, w, 44, true);
        self.battle_portrait(u, x + 3, 9, 42);
        self.condition_tile(u, x + 25, 31, 18);
        if let Some(rank) = b.order[i] {
            self.turn_badge(x, 8, rank);
        }
        self.label(x + 55, 37, 24., AQUA, true, &u.name, w - 238);
        self.gauge(x + w - 175, 10, 158, u, 0, 20);
        self.gauge(x + w - 175, 30, 158, u, 1, 20);
    }
    fn compact_party(&mut self, b: &crate::battle::Battle, left: i32, top: i32) {
        for (i, (u, partner)) in b
            .party
            .iter()
            .flatten()
            .map(|u| (u, false))
            .chain(b.partner.iter().map(|u| (u, true)))
            .enumerate()
        {
            if b.mode == 29 && !self.motion.recent_change(u.id) {
                continue;
            }
            let x = left + 125 * i as i32;
            self.shade(x, top, 123, 52, BG, 215);
            if partner {
                self.partner_face(u.id, x + 1, top + 1, 50);
                // The partner's second line is the Assist gauge, including
                // during boss questions and negotiation.
                for n in 0..8 {
                    let lit = n < i32::from(b.assist);
                    self.shade(
                        x + 53 + n * 8,
                        top + 36,
                        6,
                        10,
                        if lit { CYAN } else { 0x4e5262 },
                        if b.assist == 8 {
                            170 + (85. * self.motion.pulse()) as u8
                        } else {
                            255
                        },
                    );
                }
            } else {
                self.battle_portrait(u, x + 1, top + 1, 50);
                if u.hp != 0 {
                    self.condition_tile(u, x + 33, top + 33, 18);
                }
            }
            for (line, value, color) in [
                (0, u.hp, if u.hp == 0 { 0xff564f } else { 0xfbbe62 }),
                (1, u.mp, AQUA),
            ] {
                if line == 1 && (partner || u.max_mp == 0) {
                    continue;
                }
                let y = top + 21 + line * 23;
                self.rect(x + 53, y - 11, 4, 12, color);
                self.label(x + 63, y, 20., LIGHT, true, &value.to_string(), 57);
            }
        }
    }
    pub(super) fn command_tile(&mut self, x: i32, y: i32, size: i32, selected: bool) {
        let tone = if selected { 0x29ccff } else { 0xfff5da };
        self.shade(x - 3, y - 2, size + 6, size + 6, 0x050507, 252);
        self.art("commands", [173, 188, 33, 33], [x, y, size, size], tone, 1.);
        if selected {
            self.art(
                "party",
                [162, 30, 86, 49],
                [x - 7, y - 7, size + 14, size + 14],
                0xceffff,
                0.74 + 0.25 * self.motion.pulse(),
            );
            self.outline(x, y, size, size, 2, 0x98ffff);
            self.shade(x, y, size, size, LIGHT, (self.motion.flash() * 155.) as u8);
        } else {
            self.shade(x + 1, y + 1, size - 2, size - 2, 0xfff2d5, 142);
            self.outline(x, y, size, size, 1, 0xf7edda);
        }
    }
    fn commands(
        &mut self,
        b: &crate::battle::Battle,
        (x, t, w, h): (i32, i32, i32, i32),
        hover: Option<u8>,
        help: &[String],
    ) {
        let count = b.commands.len() as i32;
        if count == 0 {
            return;
        }
        let active = b.row;
        let edge = w - 10;
        let span = w * count;
        let cx = x + span / 2;
        let width = 522;
        // Reflow the lower screen's hard wraps under the same brush as the tiles.
        let mut text = String::new();
        for s in help {
            let line = self.strings.get(s);
            let part = line.trim();
            if !text.is_empty()
                && (text.ends_with(|c: char| c.is_ascii())
                    || part.starts_with(|c: char| c.is_ascii()))
            {
                text.push(' ')
            }
            text.push_str(part);
        }
        let caption = self.wrap(&[text], 22., true, width, 2);
        // Keep long translations inside the command half of the screen.
        // A text outline stays legible without a cropped rectangular backdrop.
        for (i, line) in caption.iter().enumerate() {
            let baseline = t + h + 27 + i as i32 * 24;
            let width = (self.pixels(line, 22.) + 6).clamp(8, 520);
            let cx = cx.min(1258 - width / 2);
            for (x, y) in [(-2, 0), (2, 0), (0, 2), (0, -2)] {
                self.center(cx - width / 2 + x, baseline + y, width, 22., 0x040308, line);
            }
            self.center(cx - width / 2, baseline, width, 22., LIGHT, line);
        }
        use crate::battle::Command;
        for (i, &command) in b.commands.iter().enumerate() {
            let current = active == i as u8;
            let i = i as i32;
            let left = x + i * w + 5;
            let up = self.motion.lift(i as u8, current);
            let top = t + 14 - (up * 14.) as i32;
            self.command_tile(left, top, edge, current);
            let (atlas, rect) = match command {
                Command::Skill => ("commands", [0, 0, 24, 24]),
                Command::Item => ("commands", [0, 72, 24, 24]),
                Command::Talk => ("war", [153, 25, 22, 22]),
                Command::Swap => ("war", [128, 49, 23, 22]),
                Command::Flee => ("war", [153, 49, 22, 22]),
                Command::Fusion => ("war", [153, 72, 23, 23]),
                Command::Next => ("war", [128, 72, 23, 23]),
                Command::Flynn => ("war", [128, 96, 23, 23]),
            };
            let sz = edge * 2 / 3;
            let dst = [left + (edge - sz) / 2, top + (edge - sz) / 2 - 1, sz, sz];
            let tint = if current { 0xffffff } else { 0x181711 };
            self.art(atlas, rect, dst, tint, 1.);
            if hover == Some(i as u8) {
                self.outline(left, top, edge, edge, 3, 0xffffff);
            }
            // Full-height glyphs need room below the bright bottom edge,
            // including when the selected command is raised.
            let name = command.label();
            let (baseline, size) = if self.strings.get(name).is_ascii() {
                (11, if current { 26. } else { 23. })
            } else {
                (20, if current { 23. } else { 21. })
            };
            self.center(
                left - 4,
                top + edge + baseline,
                w - 2,
                size,
                if current { AQUA } else { LIGHT },
                name,
            );
        }
    }
    fn ability_picker(
        &mut self,
        b: &crate::battle::Battle,
        hover: Option<u8>,
        (x, t, w, h): (i32, i32, i32, i32),
    ) {
        let start = b.skill_start as usize;
        let count = b.rows.len().min(6);
        let height = count as i32 * h;
        // Join the caster, skill rows and help without three panel rims.
        let covered = (count > 0 && start + count <= b.rows.len()).then_some([x, t, w, height]);
        self.menu_strip([x - 5, 52, w + 34, t + height + 10 - 52], covered);
        self.scroll_rail(x + w + 3, t, height, start, count, b.rows.len());
        // Draw the enlarged selected strip last, on top of its neighbours.
        let selected = b.row as usize;
        for i in (start..start + count)
            .filter(|&i| i != selected)
            .chain(std::iter::once(selected))
        {
            let Some(name) = b.rows.get(i) else { continue };
            let on = i == selected;
            let y = t + (i as i32 - start as i32) * h;
            let center = y + h / 2 + 4 * (i as i32 - selected as i32).signum();
            let extend = if on {
                (21. + 11. * self.motion.slide()) as i32
            } else {
                0
            };
            let left = x - extend;
            if on {
                self.focus_bar(left, y - 6, w + extend + 1, h + 12, true);
            } else {
                self.metal_row(left, y, w, h);
            }
            if hover == Some(i as u8) {
                self.rect(left + 1, y + 2, 4, h - 4, LIGHT);
            }
            let size = if on { h + 3 } else { h - 8 };
            if let Some(code) = b.icons.get(i).copied().flatten() {
                self.affinity_icon(
                    code,
                    left + 9,
                    center - size / 2,
                    size,
                    b.affinities.get(i).copied().unwrap_or_default(),
                    on,
                );
            }
            let cost = b.costs[i];
            let blocked = cost > 0
                && (b.sealed
                    || b.party
                        .get(b.actor as usize)
                        .and_then(Option::as_ref)
                        .is_some_and(|u| cost > u32::from(u.mp)));
            let right = x + w
                - if cost == 0 {
                    7
                } else if on {
                    104
                } else {
                    93
                };
            let tx = left + size + 19;
            self.label(
                tx,
                center + if on { 12 } else { 10 },
                if on { (h + 1) as f32 } else { (h - 8) as f32 },
                if blocked {
                    MUTED
                } else if on {
                    0xb0f3ff
                } else {
                    LIGHT
                },
                true,
                name,
                right - tx - 6,
            );
            if cost > 0 {
                self.price_mp(right, center, cost, blocked, on);
            }
        }
    }
    // The camera pans toward the chosen enemy. A vertical column
    // can hide both the enemy and its weakness marker at the left edge.
    // Leave the bottom name plate and the action keys clear.
    fn cast_flash(&mut self, u: &Unit, x: i32, y: i32, size: i32) {
        let (color, alpha) = self.motion.cast_light(u.id);
        self.shade(x, y, size, size, color, alpha);
    }
    fn target_party(&mut self, b: &crate::battle::Battle, y: i32) {
        let mut x = 24;
        for (i, slot) in b
            .party
            .iter()
            .chain(std::iter::once(&b.partner))
            .enumerate()
        {
            let Some(u) = slot else { continue };
            let partner = i == b.party.len();
            let active = b.party_focus() == Some(i);
            // Do not cut an inspection card at the skill-grid gutter.
            if b.mode == 8 && b.rows.len() > 3 && !b.partner_line && x < 416 && x + 159 > 416 {
                x = 437;
            }
            self.metal_row(x, y, 159, 80);
            if active {
                self.shade(x + 2, y + 2, 155, 76, 0x02cfee, 105);
            }
            if partner {
                self.partner_face(u.id, x + 3, y + 1, 37);
            } else {
                self.battle_portrait(u, x + 3, y + 1, 37);
                if u.hp == 0 {
                    self.shade(x + 2, y + 2, 38, 35, BG, 171);
                    self.center(x + 2, y + 26, 38, 21., 0xff564f, crate::i18n::KO);
                } else if let Some(rank) = b.order[i] {
                    self.turn_badge(x + 2, y - 14, rank);
                }
            }
            let status = !partner && u.ailments != 0;
            if status {
                self.condition(u, x + 132, y + 4);
            }
            self.label(
                x + 43,
                y + 24,
                21.,
                LIGHT,
                true,
                &u.name,
                if status { 86 } else { 112 },
            );
            if partner {
                self.gauge(x + 9, y + 34, 142, u, 0, 22);
                self.label(x + 9, y + 72, 17., PALE, true, crate::i18n::ASSIST, 53);
                for n in 0..8 {
                    self.rect(
                        x + 63 + n * 11,
                        y + 60,
                        9,
                        13,
                        if n < i32::from(b.assist) {
                            CYAN
                        } else {
                            0x474858
                        },
                    );
                }
            } else {
                self.gauges(x + 9, y + 34, 142, u);
            }
            if active {
                self.outline(x, y, 159, 80, 3, LIGHT);
                self.outline(x + 3, y + 3, 153, 74, 1, AQUA);
            }
            if b.spent_mp > 0 && i == usize::from(b.actor) {
                self.cast_flash(u, x + 3, y + 1, 37);
            }
            x += 163;
        }
    }
    fn horde_target(&mut self, faces: [u16; 5], x: i32, y: i32) {
        self.damage.track(&mut self.canvas, [x, y, 305, 30], false);
        let glow = (84. * self.motion.pulse()) as u8;
        for (i, face) in faces.into_iter().enumerate() {
            let id = i32::from(face);
            let sheet = if id < 512 { "faces" } else { "faces2" };
            let left = x + 61 * i as i32;
            self.art(
                sheet,
                [id % 16 * 32, (id % 512) / 16 * 16, 32, 16],
                [left, y, 60, 30],
                0xffffff,
                1.,
            );
            self.shade(left + 4, y + 4, 52, 22, 0x87eaff, glow);
        }
        self.art(
            "war",
            [44, 92, 30, 12],
            [x + 315, y + 1, 70, 28],
            0xff5214,
            1.,
        );
    }

    fn item_preview(
        &mut self,
        (item, count): &(crate::inventory::Entry, u16),
        [x, y, w, size]: [i32; 4],
    ) {
        let mut left = x;
        if let Some(icon) = item.icon {
            self.affinity_icon(icon, x, y, size, 0, true);
            left += size + 7;
        }
        let baseline = y + size * 4 / 5;
        let font = (size - 5).min(27) as f32;
        self.label(
            left,
            baseline,
            font,
            LIGHT,
            true,
            &item.name,
            x + w - left - 63,
        );
        self.center(x + w - 60, baseline, 60, font, AQUA, &format!("×{count}"));
    }

    pub(super) fn battle(&mut self, game: &Game, hover: Option<u8>) {
        let Some(b) = game.battle.as_ref() else {
            return;
        };
        let speaking = crate::actions::speaking(game.view);
        if game.choices.is_some() && !speaking {
            return;
        }
        let active = !b.rows.is_empty();
        if self.motion.closing_effects() {
            self.hints.hidden.push([0, 0, 1280, 720]);
            self.active = false;
            return;
        }
        if !b.visible() {
            self.active = false;
            return;
        }
        // While the guest acquires a target, keep only the current
        // action. For distinct single targets the game already draws a
        // marker, a line and a nameplate. Keep the full grid for ambiguous
        // groups and mouse selection, including while inspecting the party.
        let simple_target = b.mode == 19
            && self.gamepad()
            && (1..=3).contains(&b.rows.len())
            && b.enemy_targets.count_ones() == 1
            && game.view.group_targets == 0
            && b.rows
                .iter()
                .enumerate()
                .all(|(i, name)| !b.rows[..i].contains(name))
            && b.horde.is_none()
            && !speaking;
        if game.view.battle_bar() && b.mode == 23 {
            self.command_party(b, game.view.battle_lift());
            return;
        }
        if b.mode == 18 || simple_target || game.view.target_strip {
            if let (Some(skill), Some(Some(u))) =
                (b.skill.as_deref(), b.party.get(b.actor as usize))
            {
                self.metal_row(33, 10, 397, 50);
                self.battle_portrait(u, 36, 13, 44);
                self.label(86, 43, 23., AQUA, true, &u.name, 93);
                if let Some(icon) = b.skill_icon {
                    self.affinity_icon(icon, 185, 18, 33, b.skill_rank, true);
                }
                self.label(
                    231,
                    44,
                    27.,
                    LIGHT,
                    true,
                    skill,
                    if b.cost > 0 { 101 } else { 192 },
                );
                if b.cost > 0 {
                    self.price_mp(337, 35, b.cost, false, false);
                }
                if game.view.target_strip {
                    // Separate the top summary and bottom strip on taller screens.
                    self.edges = true;
                    if !simple_target {
                        let (x, t, w, h) = crate::controls::geometry(game.view);
                        for (i, name) in b.rows.iter().enumerate() {
                            let on = b.enemy_targets & (1 << i) != 0;
                            let l = x + w * i as i32;
                            let y = t - if on {
                                (self.motion.slide() * 6.) as i32
                            } else {
                                0
                            };
                            if on {
                                self.focus_bar(l, y, w - 3, h, true)
                            } else {
                                self.metal_row(l, y, w - 3, h)
                            }
                            if hover == Some(i as u8) && !on {
                                self.outline(l, y, w - 3, h, 2, LIGHT);
                            }
                            let mut pad = 10;
                            if let Some(id) = b.targets.get(i).copied().flatten() {
                                self.face(id, l + 4, y + 4, 44);
                                pad = 54;
                            }
                            self.figures(
                                l + pad,
                                y + 34,
                                25.,
                                if on { AQUA } else { LIGHT },
                                name,
                                w - pad - 10,
                            );
                        }
                        self.action_bar(game);
                    }
                }
                if simple_target {
                    let (x, y, w, h) = crate::controls::geometry(game.view);
                    self.hints
                        .hidden
                        .push([x, y - 6, w * i32::from(game.view.count), h + 6]);
                    self.action_bar(game);
                }
                if self.motion.inspecting() {
                    self.target_party(b, 78);
                }
                return;
            }
        }
        self.action_bar(game);
        // Effects and Analyze use the full scene for statistics. Leave
        // the party's original stats and the enemy portrait unobscured.
        if b.mode == 2 {
            return;
        }
        if speaking || crate::actions::assist_strip(game.view) {
            // Keep portraits and controls on the same side of the dialogue.
            self.compact_party(b, 22, crate::actions::speech_y(game.view));
            if let Some(item) = b.holding.as_ref().filter(|_| game.view.choice.is_some()) {
                let start = 22
                    + 125
                        * (b.party.iter().flatten().count() as i32
                            + i32::from(b.partner.is_some()))
                    + 6;
                let end = crate::actions::actions(game.view)
                    .map(|(x, _, _, _)| x)
                    .min()
                    .unwrap_or(1258);
                let (x, y) = if end - start >= 295 {
                    (start, 7)
                } else {
                    (22, 65)
                };
                self.metal_row(x, y, 286, 50);
                let inset = if let Some(icon) = item.icon {
                    self.element(icon, x + 9, y + 10, 30);
                    46
                } else {
                    14
                };
                self.label(x + inset, y + 33, 25., AQUA, true, &item.name, 187 - inset);
                self.center(x + 187, y + 33, 94, 24., LIGHT, &item.detail);
            }
            return;
        }
        if game.view.skill_grid() && active {
            if self.motion.inspecting() {
                self.target_party(b, 420);
            }
            self.skill_grid(b, &game.help, hover);
            return;
        }
        if game.view.battle_bar() {
            self.command_party(b, game.view.battle_lift());
        } else if matches!(b.mode, 8 | 19) && active {
            if self.motion.inspecting() {
                self.target_party(b, 532);
            }
        } else if game.view.horizontal_party && b.mode != 19 {
            self.target_party(b, 432);
        } else if b.mode != 6 {
            let mut y = PARTY_TOP;
            let focus = b.party_focus();
            for (i, unit) in b.party.iter().enumerate() {
                if let Some(u) = unit {
                    let fixed = b.fixed_target(i);
                    self.vitals(23, y, u, fixed || focus == Some(i));
                    if fixed {
                        self.shade(
                            25,
                            y + 2,
                            CARD_WIDTH - 4,
                            CARD_HEIGHT - 4,
                            0x29dfff,
                            (28. + self.motion.pulse() * 53.) as u8,
                        );
                    }
                    if u.hp != 0 {
                        if let Some(rank) = b.order[i] {
                            self.turn_badge(25, y + 2, rank);
                        }
                        self.condition(u, 25 + CARD_HEIGHT - 4 - 24, y + 2);
                    }
                    if b.spent_mp > 0 && i == usize::from(b.actor) {
                        self.cast_flash(u, 25, y + 2, CARD_HEIGHT - 4);
                    }
                    self.impact(u, y, b.impacts[i], i);
                    y += CARD_HEIGHT + 4;
                }
            }
            if let Some(u) = &b.partner {
                self.partner_vitals(u, y, b.assist);
                if b.impacts[4] != 0 || self.motion.hits(4).iter().any(Option::is_some) {
                    self.impact(u, y, b.impacts[4], 4);
                }
            }
            let opacity = self.motion.party_opacity();
            if opacity < 255 {
                let mut fade = Paint {
                    blend_mode: tiny_skia::BlendMode::DestinationIn,
                    ..Default::default()
                };
                fade.set_color_rgba8(0, 0, 0, opacity);
                let area = Rect::from_xywh(0., 0., 360., 540.).unwrap();
                self.canvas.fill_rect(area, &fade, self.transform(), None);
            }
        }
        if matches!(b.mode, 35 | 36) {
            // Group and self actions have Back and OK but no selectable rows.
            if b.item.is_some() || b.skill.is_some() {
                self.metal_row(868, 548, 366, 53);
            }
            if let Some(item) = &b.item {
                self.item_preview(item, [876, 555, 350, 38]);
            } else if let Some(skill) = b.skill.as_deref() {
                if let Some(icon) = b.skill_icon {
                    self.affinity_icon(icon, 876, 555, 38, b.skill_rank, true);
                }
                self.label(921, 585, 26., LIGHT, true, skill, 207);
                if b.cost > 0 {
                    self.price_mp(1139, 575, b.cost, false, false);
                }
            }
            self.floating_help(666, 609, 585, &game.help);
            return;
        }
        if !active {
            return;
        }
        let (x, t, w, h) = crate::controls::geometry(game.view);
        if b.mode == 8 || b.mode == 1 {
            if b.mode == 8 {
                let width = w + 34;
                self.caster(b, x - 5, width);
                self.ability_picker(b, hover, (x, t, w, h));
                let bottom = t + h * i32::from(game.view.count.min(6)) + 10;
                if game.view.count >= 5 && !game.help.is_empty() {
                    self.strip(x - 5, bottom, width, 58);
                    for (i, line) in self
                        .wrap(&game.help, 20., false, width - 26, 2)
                        .iter()
                        .enumerate()
                    {
                        self.label(
                            x + 8,
                            bottom + 22 + 24 * i as i32,
                            20.,
                            LIGHT,
                            false,
                            line,
                            width - 26,
                        );
                    }
                } else {
                    self.strip_help(x - 5, bottom, width, &game.help);
                }
                return;
            } else {
                self.commands(b, (x, t, w, h), hover, &game.help);
                self.command_legend(game.view);
            }
            return;
        }
        if b.mode == 19 {
            // Mirror the horizontal target selector above the monsters.
            // The game's own pointer and lower-left name stay unobscured.
            let span = w * b.rows.len() as i32;
            self.panel(x - 5, t - 43, span + 10, h + 51);
            self.label(x + 5, t - 12, 22., CYAN, true, crate::i18n::TARGET, 100);
            if let Some(item) = &b.item {
                self.item_preview(
                    item,
                    [x + 104, t - 38, if w < 150 { 294 } else { span - 110 }, 30],
                );
            } else if let Some(skill) = b.skill.as_deref() {
                if let Some(icon) = b.skill_icon {
                    self.affinity_icon(icon, x + 104, t - 38, 30, b.skill_rank, true);
                }
                self.label(
                    x + 148,
                    t - 11,
                    28.,
                    LIGHT,
                    true,
                    skill,
                    if w < 150 { 155 } else { 353 },
                );
                if b.cost > 0 {
                    self.price_mp(x + span - 90, t - 23, b.cost, false, false);
                }
            }
            if w < 150 && game.view.group_targets == 0 {
                let (left, right) = if b.item.is_some() {
                    (402, 5)
                } else {
                    (307, 97)
                };
                self.label(
                    x + left,
                    t - 9,
                    22.,
                    LIGHT,
                    true,
                    &b.rows[b.row as usize],
                    span - left - right,
                );
            }
            for (i, name) in b.rows.iter().enumerate() {
                let left = x + w * i as i32;
                let current = b.enemy_targets & (1 << i) != 0;
                let pic = b
                    .targets
                    .get(i)
                    .copied()
                    .flatten()
                    .filter(|id| self.art.portraits.get(id).is_some_and(Option::is_some));
                if current {
                    self.focus_bar(left, t - 3, w - 2, h + 6, true);
                } else {
                    self.metal_row(left, t, w - 2, h);
                }
                let inset = if w >= 150 { 11 } else { 4 };
                let horde = b.horde.filter(|_| {
                    w >= 600
                        && self.art.sheets.contains_key("faces")
                        && self.art.sheets.contains_key("faces2")
                });
                if let Some(faces) = horde {
                    self.horde_target(faces, left + inset, t + (h - 30) / 2);
                } else if let Some(id) = pic {
                    let size = (if current { 42 } else { 36 }).min(w - inset - 4);
                    self.face(
                        id,
                        left + inset + (if w < 150 { (w - inset - size) / 2 } else { 0 }),
                        t + (h - size) / 2,
                        size,
                    );
                }
                if w >= 150 {
                    let pad = if horde.is_some() {
                        inset + 404
                    } else if pic.is_some() {
                        inset + 46
                    } else {
                        inset
                    };
                    self.label(
                        left + pad,
                        t + 32,
                        if current { 29. } else { 25. },
                        if current { CYAN } else { LIGHT },
                        true,
                        name,
                        w - pad - 5,
                    );
                } else if pic.is_none() {
                    self.center(
                        left + inset,
                        t + 31,
                        w - inset - 2,
                        21.,
                        LIGHT,
                        &(i + 1).to_string(),
                    );
                }
                if hover == Some(i as u8) {
                    self.rect(left, t + h - 2, w - 2, 2, LIGHT);
                }
            }
            self.floating_help(x - 5, t + h + 10, span + 10, &game.help);
            return;
        }
        let heading = match b.mode {
            4 => crate::i18n::STATUS,
            6 => crate::i18n::ANALYZE,
            22 | 34 | 45 => crate::i18n::TARGET,
            10 => crate::i18n::ITEM,
            12 => crate::i18n::TALK,
            _ => crate::i18n::SKILL,
        };
        let rail = if game.view.item_scroll { 24 } else { 0 };
        let height = h * b.rows.len() as i32;
        self.panel(x - 9, t - 41, w + 18 + rail, height + 47);
        self.rect(x - 9, t - 41, w + 18 + rail, 2, CYAN);
        if rail > 0 {
            self.scroll_rail(
                x + w + 4,
                t,
                height,
                usize::from(b.offset),
                b.rows.len(),
                usize::from(b.total),
            );
        }
        self.label(
            x + 10,
            t - 12,
            19.,
            CYAN,
            true,
            heading,
            if b.item.is_some() { 66 } else { 115 },
        );
        if b.mode == 10 {
            if let Some(Some(unit)) = b.party.get(b.actor as usize) {
                self.label(x + 120, t - 12, 21., LIGHT, true, &unit.name, w - 219);
            }
            let position = b.offset + u16::from(b.row) + 1;
            self.center(
                x + w - 95,
                t - 12,
                95,
                21.,
                AQUA,
                &format!("{position} / {}", b.total),
            );
        } else if b.mode == 6 {
            self.label(
                x + 151,
                t - 12,
                21.,
                AQUA,
                true,
                &format!("{} / {}", b.row + 1, b.rows.len()),
                130,
            );
        } else if let Some(item) = &b.item {
            self.item_preview(item, [x + 80, t - 37, w - 80, 28]);
        } else if b.targets_party() {
            if let Some(skill) = b.skill.as_deref() {
                self.label(x + 124, t - 12, 21., LIGHT, true, skill, w - 134);
            }
        } else if let Some(name) = b.skill.as_deref().or_else(|| {
            b.party
                .get(b.actor as usize)
                .and_then(|u| u.as_ref())
                .map(|u| u.name.as_str())
        }) {
            self.label(x + 124, t - 12, 21., LIGHT, true, name, w - 134)
        }
        self.list_bars(x, t, w, h, b.rows.len(), Some(b.row as usize));
        for (i, line) in b.rows.iter().enumerate() {
            let current = i == b.row as usize;
            let y = t + i as i32 * h;
            let mut left = if current { x - 7 } else { x + 9 };
            if hover == Some(i as u8) {
                self.rect(left - 7, y + 3, 3, h - 6, LIGHT);
            }
            if let Some(icon) = b.icons.get(i).copied().flatten() {
                let size = (h - 8).min(if current { 34 } else { 29 });
                self.affinity_icon(icon, left, y + (h - size) / 2, size, 0, current);
                left += size + 10;
            }
            let mut right = x + w - 9;
            if let Some(count) = b.item_counts.get(i) {
                right -= 68;
                self.center(
                    right + 2,
                    y + h / 2 + 9,
                    66,
                    if current { 26. } else { 23. },
                    LIGHT,
                    &format!("×{count}"),
                );
            }
            if b.targets_party() {
                if let Some(Some(unit)) = b.party.get(i) {
                    right -= 130;
                    let hp_color = if unit.hp == 0 { 0xff927b } else { LIGHT };
                    if b.mode == 34 {
                        // Both healing and MP items share this ally selector.
                        for (tag, value, max, color, baseline) in [
                            ("HP", unit.hp, unit.max_hp, hp_color, y + 19),
                            ("MP", unit.mp, unit.max_mp, AQUA, y + 38),
                        ] {
                            self.label(right + 3, baseline, 17., color, true, tag, 30);
                            self.center(
                                right + 34,
                                baseline,
                                96,
                                19.,
                                color,
                                &format!("{value}/{max}"),
                            );
                        }
                    } else {
                        self.center(
                            right + 4,
                            y + h / 2 + 8,
                            126,
                            21.,
                            hp_color,
                            &format!("{} / {}", unit.hp, unit.max_hp),
                        );
                    }
                }
            }
            self.label(
                left,
                y + h / 2 + 9,
                if current { 28. } else { 24. },
                if current { AQUA } else { LIGHT },
                true,
                line,
                right - left,
            );
        }
        if b.mode == 6 {
            self.floating_help(x - 9, t + h * b.rows.len() as i32 + 14, w + 18, &game.help);
        } else {
            self.help(&game.help);
            self.action_footer(game);
        }
    }
}

// The portrait's additive highlight is a saturated sum of premultiplied
// bytes. Leave partial pixel coverage to the antialiased painter.
fn add_light(canvas: &mut Pixmap, [x, y, w, h]: [i32; 4], alpha: u8) -> bool {
    let sx = canvas.width() as f32 / W as f32;
    let sy = canvas.height() as f32 / H as f32;
    let edges = [
        x as f32 * sx,
        y as f32 * sy,
        (x + w) as f32 * sx,
        (y + h) as f32 * sy,
    ];
    if edges.iter().any(|v| v.fract() != 0.) {
        return false;
    }
    let [l, t, r, b] = edges.map(|v| v as usize);
    let stride = canvas.width() as usize;
    let bottom = b.min(canvas.height() as usize);
    let right = r.min(stride);
    if l >= right || t >= bottom {
        return true;
    }
    let mul = |c: u16| ((u16::from(alpha) * c + 127) / 255) as u8;
    let src = [alpha, mul(178), mul(20), alpha];
    let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
    for row in t..bottom {
        for dst in &mut pixels[row * stride + l..row * stride + right] {
            for c in 0..4 {
                dst[c] = dst[c].saturating_add(src[c]);
            }
        }
    }
    true
}

#[test]
fn portrait_overlay_matches_additive_painter() {
    let mut image = Pixmap::new(W, H).unwrap();
    for a in 0..=255u8 {
        for (i, px) in image.data_mut()[..4 * W as usize]
            .chunks_exact_mut(4)
            .enumerate()
        {
            px.copy_from_slice(&[i as u8, (i * 11) as u8, (i * 7) as u8, 255]);
        }
        let mut target = image
            .clone_rect(tiny_skia::IntRect::from_xywh(0, 0, W, 1).unwrap())
            .unwrap();
        let mut paint = Paint {
            blend_mode: tiny_skia::BlendMode::Plus,
            ..Default::default()
        };
        paint.set_color_rgba8(255, 178, 20, a);
        target.fill_rect(
            Rect::from_xywh(7., 0., 511., 1.).unwrap(),
            &paint,
            Transform::identity(),
            None,
        );
        assert!(add_light(&mut image, [7, 0, 511, 1], a));
        assert_eq!(&image.data()[..4 * W as usize], target.data(), "alpha={a}");
    }
    assert!(!add_light(
        &mut Pixmap::new(1920, 1080).unwrap(),
        [25, 28, 90, 90],
        70
    ));
}
