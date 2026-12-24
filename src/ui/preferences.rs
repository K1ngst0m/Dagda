use super::*;
use crate::preferences::{Menu, Page as Tab};
impl Ui {
    pub fn options(&mut self, m: &Menu, memory: &zakuro_core::memory::Memory) {
        self.input_source(m);
        self.hints.alpha = None;
        self.hints.hidden.clear();
        let key = (m.revision, None, Some("host-options".to_owned()), 0);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.damage = Default::default();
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
        let pack_title;
        let title = match m.page {
            Tab::Textures(s) => {
                pack_title = m.textures.heading(s);
                &pack_title
            }
            Tab::Custom => crate::i18n::CUSTOM_FILTER,
            Tab::Style => crate::i18n::FILTER_STYLE,
            Tab::Gain => crate::i18n::FILTER_GAIN,
            Tab::Languages => crate::i18n::LANGUAGES,
            Tab::Main => crate::i18n::PC_SETTINGS,
            Tab::Speed => crate::i18n::GAME_SPEED,
            Tab::Camera => crate::i18n::CAMERA,
            Tab::Keys => crate::i18n::KEYBOARD,
            Tab::Buttons => crate::i18n::CONTROLLER,
            Tab::ModFailure => crate::i18n::COULD_NOT_LOAD_MODS,
            Tab::Mods if !m.mods.in_list() => m.mods.title(),
            Tab::Mods if m.mods.failure().is_some() => crate::i18n::PACKAGES_FOR_NEXT_LAUNCH,
            Tab::Mods => crate::i18n::MOD_PROFILE,
            Tab::ApplyMods => crate::i18n::APPLY_MODS_PROMPT,
            Tab::Restart => crate::i18n::RESTART_GAME_PROMPT,
            Tab::Sources => crate::i18n::IMPORT_SAVES,
            Tab::Import => crate::i18n::REPLACE_SAVES,
            Tab::Backups => crate::i18n::SAVE_BACKUPS,
            Tab::Restore => crate::i18n::RESTORE_BACKUP_PROMPT,
            Tab::Quit => crate::i18n::QUIT_GAME_PROMPT,
        };
        let summary = if let Tab::Textures(s) = m.page {
            m.textures.summary(s)
        } else if m.page == Tab::Mods {
            match m.mods.retry_hint(&m.notice) {
                Some(action) => Some((crate::i18n::MOD_NO_CHANGE.into(), action.into())),
                None => m.mods.review(),
            }
        } else {
            None
        };
        let preview_height = match m.page {
            _ if summary.is_some() => 48,
            Tab::Restore | Tab::Import => 276,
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
        if let Some((left, right)) = summary {
            self.shade(layout.x, title_y, w, 40, 0x06181f, 218);
            self.rect(layout.x, title_y, 3, 40, AQUA);
            self.label(layout.x + 15, title_y + 28, 21., LIGHT, true, &left, 328);
            self.label(layout.x + 356, title_y + 28, 21., AQUA, true, &right, 300);
        }
        if m.page == Tab::ModFailure {
            let error = m.mods.failure().unwrap_or_default();
            let lines = error
                .lines()
                .map(|s| crate::i18n::error_line(s))
                .collect::<Vec<_>>();
            for (i, text) in self.wrap(&lines, 22., true, w - 48, 3).iter().enumerate() {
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
        if matches!(m.page, Tab::Restore | Tab::Import) {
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
                                slot.description(),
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
                        crate::i18n::EMPTY
                    } else {
                        crate::i18n::PREVIEW_UNAVAILABLE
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
                    crate::i18n::BACKUP_IS_MISSING_OR_DAMAGED,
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
            if m.page == Tab::Textures(crate::preferences::TextureScreen::Categories)
                && !value.is_empty()
            {
                self.outline(left + 409, top + h / 2 - 10, 20, 20, 2, AQUA);
                if value == crate::i18n::ON {
                    self.rect(left + 413, top + h / 2 - 6, 12, 12, AQUA);
                }
            }
            if m.page == Tab::Custom {
                if (2..=4).contains(&i) {
                    self.outline(left + 410, top + h / 2 - 10, 20, 20, 2, AQUA);
                    if m.prefs.layers() & (1 << (i - 2)) != 0 {
                        self.rect(left + 414, top + h / 2 - 6, 12, 12, AQUA);
                    }
                } else if i < 2 {
                    for dy in 0..6 {
                        self.rect(
                            left + w - 36 + dy,
                            top + h / 2 - 3 + dy,
                            13 - 2 * dy,
                            1,
                            AQUA,
                        );
                    }
                }
            }
            let key = if matches!(m.page, Tab::Textures(_) | Tab::Mods) {
                if value.is_empty() {
                    w
                } else {
                    448
                }
            } else if m.page == Tab::Custom {
                445
            } else if split {
                290
            } else {
                423
            };
            self.label(left + 47, top + h / 2 + 9, 26., LIGHT, true, name, key - 56);
            if value.is_empty() {
                continue;
            }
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
        let contextual = m.page == Tab::Mods
            && (!m.mods.in_list()
                || m.mods.changed()
                || m.mods.hint(m.row) == crate::i18n::MOD_SKIPPED_LOCALE)
            || matches!(m.page, Tab::Textures(s) if m.textures.hint(s,m.row)==crate::i18n::MOD_EMPTY_PACK);
        if !contextual && m.pad_prompts && m.notice.is_empty() {
            // The host menu has fixed confirm/back controls even when
            // those gameplay actions have been rebound to other buttons.
            use sdl3::gamepad::Button::{East, LeftStick, South};
            let controls: &[(sdl3::gamepad::Button, &str)] = match m.page {
                _ if m.listening => &[(LeftStick, crate::i18n::CANCEL)],
                Tab::Main if m.row == 2 => &[(South, crate::i18n::MUTE)],
                Tab::Main if matches!(m.row, 3..=5 | 13) => &[],
                Tab::Main | Tab::Keys | Tab::Buttons | Tab::Custom | Tab::Gain | Tab::Style => &[
                    (South, crate::i18n::SELECT),
                    (LeftStick, crate::i18n::RESUME),
                ],
                Tab::Textures(
                    crate::preferences::TextureScreen::Library
                    | crate::preferences::TextureScreen::Categories,
                )
                | Tab::Mods
                    if m.mods.failure().is_none()
                        && (m.page != Tab::Mods || m.row + 1 == rows.len()) =>
                {
                    &[(South, crate::i18n::SELECT), (East, crate::i18n::BACK)]
                }
                Tab::Mods if m.mods.editable() => &[
                    (South, crate::i18n::SELECT),
                    (East, crate::i18n::DISCARD_CHANGES),
                ],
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
        if !contextual && !m.pad_prompts && m.notice.is_empty() && !m.listening {
            let keys: &[(&str, &str)] = match m.page {
                Tab::Main if m.row == 2 => &[
                    (crate::i18n::LEFT_RIGHT, crate::i18n::ADJUST),
                    (crate::i18n::ENTER, crate::i18n::MUTE),
                ],
                Tab::Main if matches!(m.row, 3..=5 | 13) => &[],
                Tab::Main | Tab::Keys | Tab::Buttons | Tab::Custom | Tab::Gain | Tab::Style => &[
                    (crate::i18n::ENTER, crate::i18n::SELECT),
                    ("F1", crate::i18n::RESUME),
                ],
                Tab::Textures(
                    crate::preferences::TextureScreen::Library
                    | crate::preferences::TextureScreen::Categories,
                )
                | Tab::Mods
                    if m.mods.failure().is_none()
                        && (m.page != Tab::Mods || m.row + 1 == rows.len()) =>
                {
                    &[
                        (crate::i18n::ENTER, crate::i18n::SELECT),
                        ("Esc", crate::i18n::BACK),
                    ]
                }
                Tab::Mods if m.mods.editable() && rows.len() > 1 => &[
                    (crate::i18n::ENTER, crate::i18n::TOGGLE_PACKAGE),
                    ("Esc", crate::i18n::DISCARD_CHANGES),
                ],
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
        let source;
        let hint = if !m.notice.is_empty() {
            &m.notice
        } else if let Tab::Textures(s) = m.page {
            m.textures.hint(s, m.row)
        } else if m.listening {
            crate::i18n::PRESS_A_KEY_OR_BUTTON_ESC_CANCELS
        } else if m.page == Tab::Main && (3..=5).contains(&m.row) {
            crate::i18n::RESTART_GAME_TO_APPLY
        } else if m.page == Tab::Main && m.row == 14 {
            crate::i18n::UI_SCALE_HINT
        } else if m.page == Tab::Main && m.row == 2 {
            crate::i18n::LEFT_RIGHT_ADJUST_ENTER_MUTE
        } else if m.page == Tab::ModFailure {
            crate::i18n::SAVES_MADE_WITH_MODS_MAY
        } else if m.page == Tab::Mods && m.mods.failure().is_some() && !m.mods.editable() {
            crate::i18n::FIX_THE_PROFILE_ON_DISK_AND_RESTART
        } else if m.page == Tab::Mods && m.mods.in_list() && rows.len() == 1 && !m.mods.editable() {
            crate::i18n::LOAD_A_PROFILE_TOML_WITH
        } else if m.page == Tab::Mods {
            m.mods.hint(m.row)
        } else if m.page == Tab::ApplyMods {
            crate::i18n::RESTARTING_DISCARDS_UNSAVED_PROGRESS
        } else if m.page == Tab::Camera {
            match m.row {
                1 => crate::i18n::CAMERA_SPEED_HELP,
                2 => crate::i18n::CAMERA_INVERT_HELP,
                _ if !m.prefs.camera.free_camera => crate::i18n::CAMERA_IVA_DRAG,
                _ if m.pad_prompts => crate::i18n::CAMERA_PAD,
                _ => crate::i18n::CAMERA_HELP,
            }
        } else if m.page == Tab::Speed {
            m.speed_hint()
        } else if m.page == Tab::Sources {
            source = m.source_hint();
            &source
        } else if m.page == Tab::Import {
            crate::i18n::IMPORT_WARNING
        } else if m.page == Tab::Backups {
            crate::i18n::SELECT_A_DATE_TO_RESTORE
        } else if m.page == Tab::Restore {
            crate::i18n::UNSAVED_PROGRESS_WILL_BE_LOST_LABEL
        } else if matches!(m.page, Tab::Quit | Tab::Restart | Tab::Languages) {
            crate::i18n::UNSAVED_PROGRESS_WILL_BE_LOST
        } else {
            crate::i18n::ENTER_SELECT_F1_RESUME
        };
        self.center(306, y + height + 49, 665, 22., PALE, hint);
    }
}
