use super::*;
impl Ui {
    pub(super) fn whisper(&mut self, game: &Game, hover: Option<u8>) {
        let Some(info) = &game.whisper else { return };
        for side in 0..2 {
            let active = side == usize::from(info.mode != 4);
            let (x, y, w, h) = crate::controls::teach_geometry(side == 1);
            self.panel(
                x - 12,
                y - 57,
                w + 24,
                h * info.slots[side].len() as i32 + 74,
            );
            self.label(
                x + 7,
                y - 21,
                31.,
                if active { AQUA } else { PALE },
                true,
                &info.names[side],
                w - 12,
            );
            for (i, e) in info.slots[side].iter().enumerate() {
                let top = y + i as i32 * h;
                let on = active && i == info.row as usize && game.view.ready;
                let pinned = !active && side == 1 && i == info.source as usize;
                if on {
                    self.focus_bar(x - 5, top - 1, w + 5, h + 2, true)
                } else {
                    self.metal_row(x, top, w, h - 2);
                    if pinned {
                        self.shade(x, top, w, h - 2, 0x12608d, 180);
                    }
                }
                if active && hover == Some(i as u8) {
                    self.rect(x + w - 4, top, 4, h - 3, AQUA);
                }
                if let Some(icon) = e.icon {
                    self.element(icon, x + 19, top + 7, 23);
                }
                let color = if on || pinned {
                    AQUA
                } else if side == 1 && e.detail == "0 MP" {
                    MUTED
                } else {
                    LIGHT
                };
                self.label(x + 45, top + 26, 24., color, true, &e.name, w - 134);
                self.label(x + w - 78, top + 26, 21., PALE, true, &e.detail, 76);
            }
        }
        if game.view.choice.is_some() {
            return;
        }
        self.floating_help(
            28,
            (144 + info.slots[0].len() as i32 * 39).min(418),
            650,
            &info.help,
        );
        self.footer(info.mode == 4, game.view.ready);
    }
}
