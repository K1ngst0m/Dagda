use super::*;
impl Ui {
    pub(super) fn name_form(&mut self, game: &Game, hover: Option<u8>) {
        let Some(form) = game.name.as_ref() else {
            return;
        };
        if game.choices.is_some() {
            return;
        }
        self.panel(132, 303, 1016, 405);
        self.label(168, 340, 26., AQUA, true, crate::i18n::ENTRY, 160);
        self.center(412, 341, 470, 30., LIGHT, &form.current);
        self.label(
            969,
            339,
            21.,
            PALE,
            true,
            &format!("{} / 8", (form.slot + 1).min(8)),
            144,
        );
        for (i, key) in form.keys.iter().enumerate() {
            let (x, y, w, h) = crate::name::rect(i as u8);
            let active = game.view.row == i as u8;
            if active {
                self.cursor(x, y, w, h);
            } else {
                self.shade(x, y, w, h, 0x061528, 162);
                self.rect(x, y, w, 1, RULE);
            }
            if Some(i as u8) == hover {
                self.rect(x, y + h - 3, w, 3, LIGHT);
            }
            self.center(
                x,
                y + h / 2 + 9,
                w,
                26.,
                if active { AQUA } else { LIGHT },
                key,
            );
        }
        self.label(
            164,
            674,
            23.,
            PALE,
            true,
            crate::i18n::BACKSPACE_DELETE,
            240,
        );
    }
}
