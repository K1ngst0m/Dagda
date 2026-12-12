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
        let h = if rows.len() > 10 { 38 } else { 49 };
        let y = 377 - rows.len() as i32 * h / 2;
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
        self.panel(284, y - 86, 712, rows.len() as i32 * h + 161);
        self.label(331, y - 36, 36., AQUA, true, title, 552);
        self.art(
            "commands",
            [72, 168, 24, 24],
            [916, y - 67, 42, 42],
            0xa5efff,
            1.,
        );
        for (i, (name, value)) in rows.iter().enumerate() {
            let top = y + h * i as i32;
            if m.row == i {
                self.cursor(305, top, 668, h - 2);
            } else {
                self.rect(305, top, 668, 1, RULE);
            }
            self.label(352, top + h / 2 + 9, 26., LIGHT, true, name, 401);
            self.label(728, top + h / 2 + 9, 25., AQUA, true, value, 232);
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
        self.center(306, y + h * rows.len() as i32 + 49, 665, 22., PALE, hint);
    }
}
