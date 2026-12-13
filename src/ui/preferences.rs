use super::*;
use crate::preferences::{Menu, Page as Tab};
impl Ui {
    pub fn options(&mut self, m: &Menu, memory: &zakuro_core::memory::Memory) {
        let key = (m.revision, None, Some("host-options".to_owned()), 0);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.edges = false;
        self.active = true;
        self.key = Some(key);
        self.generation = self.generation.wrapping_add(1);
        self.canvas.fill(tiny_skia::Color::from_rgba8(3, 6, 20, 87));
        let rows = m.rows();
        let layout = crate::preferences::Rows::layout(m.page, rows.len());
        let (y, h, w) = (layout.y, layout.h, layout.w);
        let height = layout.per_column as i32 * h;
        let split = layout.columns == 2;
        let title = match m.page {
            Tab::Languages => "Languages",
            Tab::Main => "PC settings",
            Tab::Keys => "Keyboard",
            Tab::Buttons => "Controller",
            Tab::ModFailure => "Could not load mods",
            Tab::Mods if m.mods.failure().is_some() => "Packages for next launch",
            Tab::Mods => "Mod profile",
            Tab::ApplyMods => "Apply mods?",
            Tab::Restart => "Restart game?",
            Tab::Backups => "Save backups",
            Tab::Restore => "Restore backup?",
            Tab::Quit => "Quit game?",
        };
        let preview_height = match m.page {
            Tab::Restore => 276,
            Tab::ModFailure => 104,
            _ => 0,
        };
        let title_y = y - preview_height;
        self.panel(
            layout.x - 21,
            title_y - 86,
            layout.columns as i32 * w + 44,
            height + 161 + preview_height,
        );
        self.label(layout.x + 26, title_y - 36, 36., AQUA, true, title, 552);
        self.art(
            "commands",
            [72, 168, 24, 24],
            [
                layout.x + layout.columns as i32 * w - 57,
                title_y - 67,
                42,
                42,
            ],
            0xa5efff,
            1.,
        );
        if m.page == Tab::ModFailure {
            let error = m.mods.failure().unwrap_or_default();
            for (i, line) in error
                .lines()
                .filter(|s| !s.trim().is_empty())
                .take(3)
                .enumerate()
            {
                let text: String = line.chars().take(84).collect();
                self.label(
                    layout.x + 24,
                    title_y + 16 + i as i32 * 28,
                    22.,
                    PALE,
                    true,
                    &text,
                    w - 48,
                );
            }
        }
        if m.page == Tab::Restore {
            if let Some(preview) = &m.preview {
                for (i, file) in preview.iter().enumerate() {
                    use crate::saves::Preview;
                    let top = title_y - 8 + 53 * i as i32;
                    let left = layout.x;
                    self.shade(left, top, w, 51, 0x06181f, 176);
                    self.rect(left, top, 3, 51, RULE);
                    self.label(
                        left + 16,
                        top + 34,
                        24.,
                        AQUA,
                        true,
                        &format!("{:02}", i + 1),
                        44,
                    );
                    if let Preview::Header(raw) = file {
                        let mut slot = crate::data::Slot::read(memory, raw);
                        if slot.difficulty.is_empty() {
                            slot.difficulty = self
                                .art
                                .difficulty
                                .get(raw[0x63] as usize)
                                .cloned()
                                .unwrap_or_default();
                        }
                        if slot.valid {
                            self.label(left + 72, top + 33, 23., LIGHT, true, &slot.name, 138);
                            self.label(
                                left + 215,
                                top + 33,
                                21.,
                                AQUA,
                                true,
                                &format!("LV {}", slot.level),
                                85,
                            );
                            self.label(
                                left + 302,
                                top + 21,
                                20.,
                                LIGHT,
                                true,
                                &slot.place,
                                w - 317,
                            );
                            self.label(
                                left + 302,
                                top + 44,
                                19.,
                                AQUA,
                                true,
                                &slot.difficulty,
                                170,
                            );
                            let s = slot.seconds;
                            self.label(
                                left + 488,
                                top + 44,
                                20.,
                                PALE,
                                true,
                                &format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
                                165,
                            );
                            continue;
                        }
                    }
                    let label = if matches!(file, Preview::Empty) {
                        "Empty"
                    } else {
                        "Preview unavailable"
                    };
                    self.label(left + 72, top + 33, 22., MUTED, true, label, w - 90);
                }
            } else {
                self.center(
                    layout.x,
                    title_y + 127,
                    w,
                    25.,
                    0xff7052,
                    "Backup is missing or damaged",
                );
            }
        }
        for (i, (name, value)) in rows.iter().enumerate() {
            let (left, top) = layout.position(i);
            if m.row == i {
                self.cursor(left, top, w - 2, h - 2);
            } else {
                self.metal_row(left, top, w - 2, h - 2);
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
        if m.pad_prompts && m.notice.is_empty() {
            // The host menu has fixed confirm/back controls even when
            // those gameplay actions have been rebound to other buttons.
            use sdl3::gamepad::Button::{East, LeftStick, South};
            let controls: &[(sdl3::gamepad::Button, &str)] = match m.page {
                _ if m.listening => &[(LeftStick, "Cancel")],
                Tab::Main if m.row == 2 => &[(South, "Mute"), (East, "Back")],
                Tab::Main if (3..=5).contains(&m.row) => &[],
                Tab::Main | Tab::Keys | Tab::Buttons => {
                    &[(South, "Select"), (East, "Back"), (LeftStick, "Resume")]
                }
                Tab::Mods if m.mods.editable() => &[(South, "Select"), (East, "Discard changes")],
                _ => &[],
            };
            if !controls.is_empty() {
                let slot = w / controls.len() as i32;
                for (i, &(button, caption)) in controls.iter().enumerate() {
                    let key = m.legends.name(button);
                    let x = layout.x + slot * i as i32;
                    let baseline = y + height + 49;
                    self.key_hint(x, baseline, slot - 3, &key, caption, true);
                }
                return;
            }
        }
        if !m.pad_prompts && m.notice.is_empty() && !m.listening {
            let keys: &[(&str, &str)] = match m.page {
                Tab::Main if m.row == 2 => &[("Left / Right", "Adjust"), ("Enter", "Mute")],
                Tab::Main if (3..=5).contains(&m.row) => &[],
                Tab::Main | Tab::Keys | Tab::Buttons => {
                    &[("Enter", "Select"), ("Esc", "Back"), ("F1", "Resume")]
                }
                Tab::Mods if m.mods.editable() && rows.len() > 1 => {
                    &[("Enter", "Toggle package"), ("Esc", "Discard changes")]
                }
                _ => &[],
            };
            if !keys.is_empty() {
                let cell = 680 / keys.len() as i32;
                for (i, &(key, label)) in keys.iter().enumerate() {
                    self.key_hint(
                        300 + cell * i as i32,
                        y + height + 49,
                        cell - 3,
                        key,
                        label,
                        true,
                    );
                }
                return;
            }
        }
        let hint = if !m.notice.is_empty() {
            &m.notice
        } else if m.listening {
            "Press a key or button. Esc cancels."
        } else if m.page == Tab::Main && (3..=5).contains(&m.row) {
            "Restart game to apply"
        } else if m.page == Tab::Main && m.row == 2 {
            "Left / Right   Adjust       Enter   Mute"
        } else if m.page == Tab::ModFailure {
            "Saves made with mods may require the same packages."
        } else if m.page == Tab::Mods && m.mods.failure().is_some() && !m.mods.editable() {
            "Fix the profile on disk and restart."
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
        } else if matches!(m.page, Tab::Quit | Tab::Restart | Tab::Languages) {
            "Unsaved progress will be lost."
        } else {
            "Enter   Select        Esc   Back        F1   Resume"
        };
        self.center(306, y + height + 49, 665, 22., PALE, hint);
    }
}
