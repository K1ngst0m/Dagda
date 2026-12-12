use super::*;

impl Ui {
    pub(super) fn fusion(&mut self, game: &Game, hover: Option<u8>) {
        let Some(s) = game.camp.as_ref().and_then(|c| c.fusion.as_ref()) else {
            return;
        };
        if game.choices.is_some() {
            return;
        }
        let (l, t, w, h, cap) = crate::fusion::grid(game.view.mode, game.view.count);
        let offset = game.view.row.saturating_sub(4) / 8 * 8;
        self.panel(l - 5, t - 42, w * 4 + 10, 578 - t + 80);
        self.label(l + 8, t - 14, 23., AQUA, true, "Fusion", 125);
        if let Some((result, level)) = &s.result {
            self.label(l + 154, t - 14, 23., LIGHT, true, result, 291);
            self.label(
                l + 454,
                t - 14,
                20.,
                AQUA,
                true,
                &format!("Lv. {level}"),
                130,
            );
        }
        for i in 0..cap {
            let n = if i < 4 || s.compact { i } else { i + offset };
            if n >= game.view.count {
                continue;
            }
            let x = l + w * i32::from(i % 4);
            let y = t + h * i32::from(i / 4);
            self.shade(x, y, w - 3, h - 4, if i < 4 { 0x1c2f40 } else { BG }, 206);
            if game.view.row == n {
                self.cursor(x, y, w - 3, h - 4);
            }
            if hover == Some(n) {
                self.rect(x, y, w - 3, 2, LIGHT);
            }
            if let Some(Some(u)) = game.roster.get(n as usize) {
                let pinned = s.first == Some(u.id);
                if pinned {
                    self.rect(x + 3, y + h - 8, w - 9, 2, 0xffd044);
                }
                if s.compact {
                    self.face(u.portrait, x + 3, y + 2, 31);
                    self.label(
                        x + 37,
                        y + 24,
                        19.,
                        if pinned { 0xffd044 } else { LIGHT },
                        true,
                        &u.name,
                        117,
                    );
                    continue;
                }
                self.face(u.portrait, x + 4, y + 9, 36);
                self.label(x + 41, y + 23, 21., LIGHT, true, &u.name, w - 46);
                self.label(
                    x + 41,
                    y + 45,
                    17.,
                    if pinned { 0xffd044 } else { AQUA },
                    true,
                    &format!("Lv. {}", u.level),
                    54,
                );
                if pinned || i < 4 || game.roster.iter().take(4).flatten().any(|a| a.id == u.id) {
                    self.label(
                        x + 95,
                        y + 45,
                        17.,
                        if pinned { 0xffd044 } else { PALE },
                        true,
                        if pinned { "1st" } else { "Party" },
                        58,
                    );
                }
            } else {
                self.center(x + 26, y + h / 2 + 6, w - 34, 20., MUTED, "Empty");
            }
        }
        for (i, (k, name)) in crate::fusion::SHORTCUTS.into_iter().enumerate() {
            self.hint(l + w * i as i32, 604, w - 7, k, name, true)
        }
        self.help(&game.help);
        self.footer(true, true);
    }
}
