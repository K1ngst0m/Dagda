use super::*;
use crate::results::Summary;
impl Ui {
    pub(super) fn results(&mut self, summary: &Summary, mask: u8, hover: Option<u8>) {
        match summary {
            Summary::Points(total) => {
                self.panel(728, 283, 422, 69);
                self.label(752, 327, 28., LIGHT, true, "App Points", 268);
                self.center(1010, 327, 129, 31., AQUA, &total.to_string());
            }
            Summary::Stock {
                entries,
                partners,
                rewards,
            } => {
                // The original second column sits under the reserve gauges.
                // Reflow both item columns into the left half of the strip.
                if !rewards.is_empty() {
                    self.rect(0, 510, 1280, 210, 0x01060b);
                    self.panel(18, 518, 574, 190);
                    self.label(38, 554, 26., AQUA, true, "Obtained", 528);
                    let cols = if rewards.len() <= 3 { 1 } else { 2 };
                    let w = 552 / cols;
                    for (i, item) in rewards.iter().enumerate() {
                        let left = 31 + (i as i32 % cols) * w;
                        let top = 564 + (i as i32 / cols) * 45;
                        self.rect(left, top, w - 8, 1, RULE);
                        if let Some(icon) = item.icon {
                            self.element(icon, left + 6, top + 7, 29);
                        }
                        self.label(left + 42, top + 30, 23., LIGHT, true, &item.name, w - 110);
                        self.center(
                            left + w - 70,
                            top + 30,
                            62,
                            21.,
                            AQUA,
                            &format!("×{}", item.count),
                        );
                    }
                }
                let rows = (entries.len().div_ceil(4) + partners.len().div_ceil(4)) as i32;
                let h = (176 / rows.max(1)).min(68);
                let mut y = 700 - rows * h;
                self.panel(610, y - 9, 650, rows * h + 19);
                for (group, label, human) in
                    [(entries, "Stock", false), (partners, "Partner", true)]
                {
                    if group.is_empty() {
                        continue;
                    }
                    self.rect(620, y, 630, 1, RULE);
                    self.label(623, y + (h / 2 + 6).min(30), 20., AQUA, true, label, 82);
                    for (i, g) in group.iter().enumerate() {
                        let x = 709 + i as i32 % 4 * 135;
                        let top = y + i as i32 / 4 * h;
                        let sz = (h - 7).min(47);
                        if human {
                            self.partner_face(g.unit.id, x, top + 3, sz);
                        } else {
                            self.face(g.unit.portrait, x, top + 3, sz);
                        }
                        let left = x + sz + 3;
                        let w = 125 - sz;
                        if h >= 46 {
                            self.label(left, top + 19, 18., LIGHT, true, &g.unit.name, w);
                            self.label(
                                left,
                                top + 37,
                                17.,
                                AQUA,
                                true,
                                &format!("Lv. {}  +{}", g.unit.level, g.xp),
                                w,
                            );
                        } else {
                            self.label(
                                left,
                                top + h / 2 + 3,
                                16.,
                                LIGHT,
                                true,
                                &format!("Lv. {}   +{}", g.unit.level, g.xp),
                                w,
                            );
                        }
                        self.rect(left, top + h - 5, w, 3, RULE);
                        self.rect(left, top + h - 5, w * g.progress as i32 / 44, 3, AQUA);
                    }
                    y += h * (group.len().div_ceil(4) as i32);
                }
            }
            Summary::Level {
                skills,
                gains,
                help,
            } => {
                let n = (skills.len() + gains.len()) as i32;
                let h = (300 / n.max(1)).min(39);
                self.panel(844, 117, 406, 76 + n * h);
                self.label(870, 156, 29., AQUA, true, "Skills", 320);
                for (i, (name, icon, cost)) in skills.iter().chain(gains).enumerate() {
                    let y = 173 + i as i32 * h;
                    let c = if i < skills.len() { LIGHT } else { AQUA };
                    if let Some(idx) = icon {
                        self.element(*idx, 864, y + 4, h - 8);
                    }
                    self.label(904, y + h - 9, 22., c, true, name, 237);
                    self.label(1147, y + h - 9, 21., LIGHT, true, &format!("{cost} MP"), 85);
                }
                self.floating_help(835, (194 + n * h).min(420), 418, help);
            }
        }
        self.dialogue(mask, hover);
    }
}
impl Ui {
    pub(super) fn allocate(&mut self, game: &Game, hover: Option<u8>) {
        use zakuro_core::services::hid::PadState as Pad;
        let Some(s) = game.stats.as_ref() else { return };
        if game.choices.is_some() {
            return;
        }
        let (x, y, w, h) = crate::controls::geometry(game.view);
        self.panel(x - 11, y - 121, w + 22, h * 5 + 136);
        self.label(x + 7, y - 85, 24., AQUA, true, "Remaining", 165);
        self.center(
            x + 172,
            y - 85,
            116,
            24.,
            LIGHT,
            &format!("{} / {}", s.remaining, s.total),
        );
        for (j, &(prev, cur)) in s.values.iter().enumerate() {
            let idx = j as i32 - 2;
            let top = y + if j < 2 { idx * 37 } else { idx * h };
            let on = idx == i32::from(s.row);
            let c = if j < 2 { AQUA } else { LIGHT };
            if on {
                self.cursor(x, top, w, h - 2)
            } else {
                self.rect(x, top, w, 1, RULE);
            }
            if hover.is_some_and(|a| i32::from(a) == idx) {
                self.rect(x + w - 4, top, 4, h - 2, LIGHT);
            }
            let b = top + 26;
            self.label(
                x + 43,
                b,
                24.,
                c,
                true,
                ["HP", "MP", "St", "Dx", "Ma", "Ag", "Lu"][j],
                66,
            );
            self.center(x + 82, b, 77, 24., PALE, &prev.to_string());
            self.center(x + 158, b, 41, 22., AQUA, ">");
            self.center(
                x + 197,
                b,
                91,
                25.,
                if cur > prev { 0xaafa52 } else { c },
                &cur.to_string(),
            );
        }
        if s.ready {
            self.panel(705, 579, 534, 48);
            self.label(719, 610, 22., LIGHT, false, &s.help.join(" "), 501);
            self.panel(858, 642, 384, 59);
            self.hint(869, 679, 164, Pad::B, "Reset", true);
            self.hint(1055, 679, 173, Pad::A, "Allot", true);
        }
    }
}
