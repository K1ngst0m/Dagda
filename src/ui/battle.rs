use super::*;
use crate::battle::Unit;
const CYAN: u32 = 0x41ddff;
impl Ui {
    fn vitals(&mut self, x: i32, y: i32, unit: &Unit, active: bool) {
        self.shade(x, y, 271, 83, 0x020408, 209);
        self.art("title", [0, 0, 250, 58], [x, y, 271, 83], 0x8ba4bc, 0.4);
        if active {
            self.art(
                "party",
                [162, 30, 86, 49],
                [x - 3, y - 4, 277, 91],
                0xafffff,
                0.53 + 0.47 * self.motion.pulse(),
            );
        }
        self.face(unit.portrait, x + 2, y + 2, 79);
        self.label(
            x + 85,
            y + 23,
            23.,
            if active { CYAN } else { LIGHT },
            true,
            &unit.name,
            127,
        );
        self.label(
            x + 214,
            y + 23,
            18.,
            PALE,
            true,
            &format!("Lv.{}", unit.level),
            55,
        );
        self.gauges(x + 85, y + 33, 176, unit);
    }
    fn impact(&mut self, u: &Unit, y: i32, value: i32) {
        if u.hp == 0 && u.max_mp > 0 {
            self.shade(23, y, 81, 81, BG, 171);
            self.center(23, y + 48, 81, 26., 0xff564f, "KO");
        }
        if value == 0 {
            return;
        }
        let t = self.motion.hit_progress(u.id);
        let color = if value > 0 { 0x65fda6 } else { 0xff694f };
        let x = 288;
        let top = y + 19 - (t * 18.) as i32;
        self.shade(23, y, 271, 79, color, ((1. - t) * 132.) as u8);
        self.shade(x, top, 101, 49, BG, 219);
        self.center(x, top + 35, 101, 34., color, &format!("{value:+}"));
    }
    pub(super) fn battle(&mut self, game: &Game, hover: Option<u8>) {
        let Some(b) = game.battle.as_ref() else {
            return;
        };
        if game.choices.is_some() {
            return;
        }
        let active = !b.rows.is_empty();
        if !b.visible() {
            self.active = false;
            return;
        }
        for (x, y, key, label) in crate::battle::actions(game.view) {
            let w = crate::battle::KEY_WIDTH;
            self.shade(x, y, w - 1, 47, BG, 222);
            self.rect(x, y, w - 1, 1, RULE);
            self.hint(x + 4, y + 32, w - 9, key, label, true);
        }
        // Effects and Analyze use the full scene for statistics. Leave
        // the party's original stats and the enemy portrait unobscured.
        if b.mode == 2 {
            return;
        }
        if b.mode != 6 {
            let mut y = 26;
            for (i, unit) in b.party.iter().enumerate() {
                if let Some(u) = unit {
                    self.vitals(23, y, u, active && b.actor as usize == i);
                    self.impact(u, y, b.impacts[i]);
                    y += 86;
                }
            }
            if let Some(u) = &b.partner {
                self.shade(23, y, 271, 59, BG, 209);
                self.label(35, y + 23, 18., AQUA, true, "Partner", 104);
                self.label(142, y + 23, 21., LIGHT, true, &u.name, 144);
                let hp = self.motion.value(u.id, 0, u.hp).min(u.max_hp as f32);
                self.shade(40, y + 37, 172, 8, BG, 240);
                self.rect(
                    40,
                    y + 37,
                    (172. * hp / u.max_hp.max(1) as f32).round() as i32,
                    8,
                    0xfbbe62,
                );
                self.label(
                    231,
                    y + 48,
                    19.,
                    if u.hp == 0 { 0xff564f } else { LIGHT },
                    true,
                    &if u.hp == 0 {
                        "KO".into()
                    } else {
                        u.hp.to_string()
                    },
                    56,
                );
                if b.impacts[4] != 0 {
                    self.impact(u, y, b.impacts[4]);
                }
            }
        }
        if !active {
            return;
        }
        let (x, t, w, h) = crate::controls::geometry(game.view);
        let heading = match b.mode {
            1 => "COMMAND",
            4 => "STATUS",
            6 => "ANALYZE",
            19 | 22 | 34 | 45 => "TARGET",
            10 => "ITEM",
            12 => "TALK",
            _ => "SKILL",
        };
        self.panel(x - 9, t - 41, w + 18, h * b.rows.len() as i32 + 47);
        self.rect(x - 9, t - 41, w + 18, 2, CYAN);
        self.label(x + 10, t - 12, 19., CYAN, true, heading, 115);
        if b.mode == 6 {
            self.label(
                x + 151,
                t - 12,
                21.,
                AQUA,
                true,
                &format!("{} / {}", b.row + 1, b.rows.len()),
                130,
            );
        } else if let Some(name) = b.skill.as_deref().or_else(|| {
            b.party
                .get(b.actor as usize)
                .and_then(|u| u.as_ref())
                .map(|u| u.name.as_str())
        }) {
            self.label(x + 124, t - 12, 21., LIGHT, true, name, w - 134)
        }
        for (i, line) in b.rows.iter().enumerate() {
            let y = t + i as i32 * h;
            let current = i == b.row as usize;
            if current {
                self.cursor(x, y, w, h - 3);
            } else {
                self.shade(x, y, w, h - 3, 0x050912, 132);
            }
            if hover == Some(i as u8) {
                self.rect(x - 6, y, 3, h - 3, LIGHT);
            }
            let cost = current && b.cost > 0;
            let icon = b.icons.get(i).copied().flatten();
            if let Some(code) = icon {
                self.element(code, x + 32, y + (h - 28) / 2, 25);
            }
            let inset = if icon.is_some() { 65 } else { 39 };
            self.label(
                x + inset,
                y + h / 2 + 6,
                24.,
                if current { CYAN } else { LIGHT },
                true,
                line,
                w - inset - if cost { 90 } else { 9 },
            );
            if cost {
                self.label(
                    x + w - 77,
                    y + h / 2 + 5,
                    19.,
                    CYAN,
                    true,
                    &format!("{} MP", b.cost),
                    72,
                );
            }
        }
        if b.mode == 6 {
            self.floating_help(641, t + h * b.rows.len() as i32 + 14, 410, &game.help);
        } else if b.mode != 19 {
            self.help(&game.help);
            self.footer(true, true);
        }
    }
}
