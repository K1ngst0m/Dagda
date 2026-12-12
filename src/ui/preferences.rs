use super::*;
use crate::preferences::{Menu, Page as Tab};
impl Ui {
    pub fn options(&mut self, m: &Menu) {
        let key = (m.revision, None, Some("host-options".to_owned()), 0);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.edges = false;
        self.active = true;
        self.key = Some(key);
        self.generation = self.generation.wrapping_add(1);
        self.canvas.fill(tiny_skia::Color::TRANSPARENT);
        self.shade(0, 0, 1280, 720, 0x030614, 87);
        let rows = m.rows();
        let layout = crate::preferences::Rows::layout(m.page, rows.len());
        let (y, h, w) = (layout.y, layout.h, layout.w);
        let height = layout.per_column as i32 * h;
        let split = layout.columns == 2;
        let title = match m.page {
            Tab::Main => "PC settings",
            Tab::Keys => "Keyboard",
            Tab::Buttons => "Controller",
            Tab::Mods => "Mod profile",
            Tab::ApplyMods => "Apply mods?",
            Tab::Restart => "Restart game?",
            Tab::Backups => "Save backups",
            Tab::Restore => "Restore backup?",
            Tab::Quit => "Quit game?",
        };
        self.panel(
            layout.x - 21,
            y - 86,
            layout.columns as i32 * w + 44,
            height + 161,
        );
        self.label(layout.x + 26, y - 36, 36., AQUA, true, title, 552);
        self.art(
            "commands",
            [72, 168, 24, 24],
            [layout.x + layout.columns as i32 * w - 57, y - 67, 42, 42],
            0xa5efff,
            1.,
        );
        for (i, (name, value)) in rows.iter().enumerate() {
            let (left, top) = layout.position(i);
            if m.row == i {
                self.cursor(left, top, w - 2, h - 2);
            } else {
                self.rect(left, top, w - 2, 1, RULE);
            }
            let key = if split { 290 } else { 423 };
            self.label(left + 47, top + h / 2 + 9, 26., LIGHT, true, name, key - 56);
            self.label(
                left + key,
                top + h / 2 + 9,
                25.,
                AQUA,
                true,
                value,
                w - key - 13,
            );
        }
        if split {
            self.rect(layout.x + w - 2, y, 2, height, RULE);
        }
        let hint = if !m.notice.is_empty() {
            &m.notice
        } else if m.listening {
            "Press a key or button. Esc cancels."
        } else if m.page == Tab::Main && (3..=5).contains(&m.row) {
            "Restart game to apply"
        } else if m.page == Tab::Main && m.row == 2 {
            "Left / Right   Adjust       Enter   Mute"
        } else if m.page == Tab::Mods && rows.len() == 1 {
            "Load a profile.toml with packages to manage them here."
        } else if m.page == Tab::Mods {
            "Enter   Toggle package        Esc   Discard changes"
        } else if m.page == Tab::ApplyMods {
            "Restarting discards unsaved progress."
        } else if m.page == Tab::Backups {
            "Select a date to restore all saved slots and extra data."
        } else if m.page == Tab::Restore {
            "Unsaved progress will be lost. Current files will be backed up."
        } else if matches!(m.page, Tab::Quit | Tab::Restart) {
            "Unsaved progress will be lost."
        } else {
            "Enter   Select        Esc   Back        F1   Resume"
        };
        self.center(306, y + height + 49, 665, 22., PALE, hint);
    }
}
