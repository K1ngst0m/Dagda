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
            let cursor = (active && game.view.ready && game.view.choice.is_none())
                .then_some(usize::from(info.row));
            self.list_bars(x, y, w, h, info.slots[side].len(), cursor);
            for (i, slot) in info.slots[side].iter().enumerate() {
                let top = y + i as i32 * h;
                let on = cursor == Some(i);
                let pinned = !active && side == 1 && i == usize::from(info.source);
                if pinned {
                    self.shade(x, top, w, h - 2, 0x12608d, 190);
                }
                self.tinted_skill_strip(
                    (x, top + h / 2, w, h),
                    &slot.entry,
                    &slot.skill,
                    on,
                    slot.boosted.then_some(0xb3f442),
                );
                if slot.blocked {
                    self.shade(x + 2, top + 3, w - 4, h - 6, 0x030407, 142);
                }
                if active && hover == Some(i as u8) {
                    self.rect(x + w - 4, top, 4, h - 3, AQUA);
                }
            }
        }
        self.skill_keys(game.view);
        if game.view.choice.is_some() {
            return;
        }
        self.floating_help(
            28,
            {
                let (_, y, _, h) = crate::controls::teach_geometry(false);
                y + info.slots[0].len() as i32 * h + 18
            },
            650,
            &info.help,
        );
    }
}
