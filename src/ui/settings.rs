use super::*;
impl Ui {
    pub(super) fn settings(&mut self, game: &Game, hover: Option<u8>) {
        let Some(c) = &game.settings else {
            return;
        };
        if game.choices.is_some() {
            return;
        }
        let view = crate::game::View {
            page: if c.levels.is_some() {
                Page::Audio
            } else {
                Page::Difficulty
            },
            count: c.labels.len() as u8,
            ..game.view
        };
        let (x, t, w, h) = crate::controls::geometry(view);
        self.panel(x - 12, t - 65, w + 24, h * view.count as i32 + 128);
        self.label(
            x + 14,
            t - 24,
            31.,
            AQUA,
            true,
            if c.levels.is_some() {
                crate::i18n::SOUND
            } else {
                crate::i18n::DIFFICULTY
            },
            if view.page == Page::Difficulty {
                w - 280
            } else {
                w - 24
            },
        );
        if view.page == Page::Difficulty && c.ready {
            for (l, top, _, key, label) in crate::controls::difficulty_buttons(view) {
                self.hint(l, top + 30, 127, key, label, true);
            }
        }
        for (i, s) in c.labels.iter().enumerate() {
            let y = t + i as i32 * h;
            if c.row as usize == i {
                self.cursor(x, y, w, h - 4);
            } else {
                self.metal_row(x, y, w, h - 4);
                if c.current == Some(i as u8) {
                    self.shade(x, y, w, h - 4, AQUA, 108);
                }
            }
            if hover == Some(i as u8) {
                self.rect(x + w - 4, y, 3, h - 4, LIGHT);
            }
            if let Some(l) = c.levels {
                self.label(x + 47, y + 35, 26., LIGHT, true, s, 216);
                self.label(
                    x + w - 85,
                    y + 35,
                    24.,
                    AQUA,
                    true,
                    &format!("{}%", l[i] * 10),
                    78,
                );
                for j in 0..10 {
                    self.rect(
                        x + 48 + j * 37,
                        y + 56,
                        32,
                        12,
                        if j < i32::from(l[i]) { AQUA } else { RULE },
                    );
                }
            } else {
                self.center(x, y + h / 2 + 8, w, 30., LIGHT, s);
            }
        }
        self.center(x, t + h * view.count as i32 + 36, w, 22., PALE, &c.help);
        if c.levels.is_some() {
            self.footer(true, true);
        }
    }
}
