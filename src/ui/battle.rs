use super::*;
use crate::battle::Unit;
const CYAN: u32 = 0x41ddff;
impl Ui {
    pub(super) fn condition(&mut self, unit: &Unit, x: i32, y: i32) {
        // Bit positions follow the status selector. Bit 2 is never
        // presented by the party strip. The last three use bt_icon.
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
            let (bit, l, t) = icons.clone().nth(n).unwrap();
            self.art(
                if bit >= 11 { "condition" } else { "status" },
                [l + skip, t, width, 12],
                [x + 2 * offset, y, width * 2, 24],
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
    pub(super) fn tutorial_party(&mut self, game: &Game) {
        let Some(b) = game.battle.as_ref() else {
            return;
        };
        let members = b.party.iter().flatten().count() as i32 + i32::from(b.partner.is_some());
        let left = (1280 - 125 * members) / 2;
        self.compact_party(b, left, 666);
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
                self.face(u.portrait, x + 1, top + 1, 50);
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
    pub(super) fn battle(&mut self, game: &Game, hover: Option<u8>) {
        let Some(b) = game.battle.as_ref() else {
            return;
        };
        let speaking = crate::actions::speaking(game.view);
        if game.choices.is_some() && !speaking {
            return;
        }
        let active = !b.rows.is_empty();
        if !b.visible() {
            self.active = false;
            return;
        }
        self.action_bar(game);
        // Effects and Analyze use the full scene for statistics. Leave
        // the party's original stats and the enemy portrait unobscured.
        if b.mode == 2 {
            return;
        }
        if speaking {
            // Some negotiators lean into the left of the scene. Keep faces
            // and resource costs within the same top strip as the controls.
            self.compact_party(b, 22, 7);
            return;
        }
        if b.mode != 6 {
            let mut y = 26;
            for (i, unit) in b.party.iter().enumerate() {
                if let Some(u) = unit {
                    self.vitals(23, y, u, active && b.actor as usize == i);
                    if u.hp != 0 {
                        if let Some(rank) = b.order[i] {
                            self.turn_badge(25, y + 2, rank);
                        }
                        self.condition(u, 80, y + 2);
                    }
                    self.impact(u, y, b.impacts[i]);
                    y += 86;
                }
            }
            if let Some(u) = &b.partner {
                self.shade(23, y, 271, 85, BG, 209);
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
                self.label(36, y + 75, 17., AQUA, true, "Assist", 64);
                let pulse = self.motion.pulse();
                for i in 0..8 {
                    let lit = i < b.assist;
                    let x = 106 + i32::from(i) * 17;
                    for j in 0..13 {
                        self.shade(
                            x + (12 - j) / 3,
                            y + 62 + j,
                            14,
                            1,
                            if lit { 0x3edbff } else { 0x4e5262 },
                            if b.assist == 8 {
                                (170. + 85. * pulse) as u8
                            } else if lit {
                                255
                            } else {
                                136
                            },
                        );
                    }
                }
                if b.assist == 8 {
                    self.center(243, y + 75, 49, 18., LIGHT, "MAX");
                }
                if b.impacts[4] != 0 {
                    self.impact(u, y, b.impacts[4]);
                }
            }
        }
        if !active {
            return;
        }
        let (x, t, w, h) = crate::controls::geometry(game.view);
        if b.mode == 19 {
            // Mirror the horizontal target selector above the monsters.
            // The game's own pointer and lower-left name stay unobscured.
            let span = w * b.rows.len() as i32;
            self.panel(x - 5, t - 38, span + 10, h + 43);
            self.rect(x - 5, t - 38, span + 10, 2, CYAN);
            self.label(x + 5, t - 9, 20., CYAN, true, "TARGET", 100);
            if let Some(skill) = b.skill.as_deref() {
                self.label(
                    x + 115,
                    t - 9,
                    22.,
                    LIGHT,
                    true,
                    skill,
                    if w < 150 { 183 } else { 359 },
                );
                self.label(
                    x + span - 90,
                    t - 9,
                    20.,
                    CYAN,
                    true,
                    &format!("{} MP", b.cost),
                    86,
                );
            }
            if w < 150 {
                self.label(
                    x + 307,
                    t - 9,
                    22.,
                    LIGHT,
                    true,
                    &b.rows[b.row as usize],
                    span - 404,
                );
            }
            for (i, name) in b.rows.iter().enumerate() {
                let left = x + w * i as i32;
                let current = i == b.row as usize;
                let pic = b
                    .targets
                    .get(i)
                    .copied()
                    .flatten()
                    .filter(|id| self.art.portraits.get(id).is_some_and(Option::is_some));
                if current {
                    self.cursor(left, t, w - 2, h);
                } else {
                    self.shade(left, t, w - 2, h, 0x050912, 180);
                }
                let inset = if w >= 70 { 34 } else { 1 };
                if let Some(id) = pic {
                    let size = 42.min(w - inset - 4);
                    self.face(
                        id,
                        left + inset + (if w < 150 { (w - inset - size) / 2 } else { 0 }),
                        t + (h - size) / 2,
                        size,
                    );
                }
                if w >= 150 {
                    let pad = if pic.is_some() { inset + 46 } else { inset };
                    self.label(
                        left + pad,
                        t + 31,
                        22.,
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
            self.floating_help(666, 521, 585, &game.help);
            return;
        }
        let heading = match b.mode {
            1 => "COMMAND",
            4 => "STATUS",
            6 => "ANALYZE",
            22 | 34 | 45 => "TARGET",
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
            let cost = b.costs.get(i);
            let blocked = cost.is_some_and(|cost| {
                *cost > 0
                    && (b.sealed
                        || b.party
                            .get(b.actor as usize)
                            .and_then(Option::as_ref)
                            .is_some_and(|u| *cost > u32::from(u.mp)))
            });
            let icon = b.icons.get(i).copied().flatten();
            if let Some(code) = icon {
                self.element(code, x + 32, y + (h - 28) / 2, 25);
            }
            let inset = if icon.is_some() { 65 } else { 39 };
            self.label(
                x + inset,
                y + h / 2 + 6,
                24.,
                if blocked {
                    MUTED
                } else if current {
                    CYAN
                } else {
                    LIGHT
                },
                true,
                line,
                w - inset - if cost.is_some() { 90 } else { 9 },
            );
            if let Some(cost) = cost {
                self.label(
                    x + w - 77,
                    y + h / 2 + 5,
                    19.,
                    if blocked { 0xff715c } else { CYAN },
                    true,
                    &format!("{cost} MP"),
                    72,
                );
            }
        }
        if b.mode == 6 {
            self.floating_help(641, t + h * b.rows.len() as i32 + 14, 410, &game.help);
        } else {
            self.help(&game.help);
            self.action_footer(game);
        }
    }
}
