use super::*;
use crate::results::Summary;
impl Ui {
    pub(super) fn results(&mut self, summary: &Summary, mask: u8, hover: Option<u8>) {
        match summary {
            Summary::Stock(entries) => {
                let rows = entries.len().div_ceil(4) as i32;
                let h = (144 / rows.max(1)).min(75);
                let y = 702 - rows * h;
                self.panel(610, y - 44, 650, rows * h + 51);
                self.label(629, y - 12, 23., AQUA, true, "Stock", 190);
                for (i, g) in entries.iter().enumerate() {
                    let x = 627 + i as i32 % 4 * 155;
                    let t = y + i as i32 / 4 * h;
                    let sz = (h - 9).min(60);
                    self.face(g.unit.portrait, x, t, sz);
                    let a = x + sz + 4;
                    let w = 144 - sz;
                    if h >= 46 {
                        self.label(
                            a,
                            t + 20,
                            20.,
                            LIGHT,
                            true,
                            &format!("Lv. {}", g.unit.level),
                            w,
                        );
                        self.label(a, t + 40, 18., AQUA, true, &format!("+{} XP", g.xp), w);
                    } else {
                        self.label(
                            a,
                            t + 15,
                            17.,
                            LIGHT,
                            true,
                            &format!("Lv. {}    +{}", g.unit.level, g.xp),
                            w,
                        );
                    }
                    let width = w * g.progress as i32 / 44;
                    self.rect(a, t + h - 8, w, 4, RULE);
                    self.rect(a, t + h - 8, width, 4, AQUA);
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
