use super::*;
use crate::status::{DEMON, EQUIPMENT, ORDER};
use crate::{database::*, inventory::List};
use zakuro_core::services::hid::PadState as Pad;
impl Ui {
    pub(super) fn database(&mut self, game: &Game, list: &List, hover: Option<u8>) {
        let view = game.view;
        if view.compendium() && (!view.ready || view.confirming) {
            return;
        }
        if view.swap_sheet && view.mode == ORDER && !view.ready {
            // The live order editor is covered by the guest's question.
            return;
        }
        let reading = matches!(view.mode, READING | ILLUSTRATED);
        let (x, y, w, h) = crate::controls::geometry(view);
        if view.mode == crate::fusion::RECOMMENDED {
            if let Some(c) = &game.camp {
                self.recommendations(c, x, y, w, Some(view.row), hover);
                self.floating_help(
                    x - 12,
                    y + h * i32::from(view.count) + 8,
                    w + 24,
                    &list.help,
                );
            }
        } else if matches!(
            view.mode,
            crate::fusion::BOOK | crate::fusion::REGISTER | crate::fusion::PREVIOUS
        ) {
            let height = h * list.entries.len() as i32;
            let current = view.mode == crate::fusion::REGISTER;
            self.strip(x - 16, y - 50, w + 32, height + 66);
            let heading = list
                .heading
                .strip_prefix(crate::i18n::COMPENDIUM)
                .unwrap_or(&list.heading)
                .trim_start();
            self.label(x, y - 18, 24., AQUA, true, heading, w - 152);
            self.label(
                x + w - 134,
                y - 18,
                21.,
                LIGHT,
                true,
                crate::i18n::SUMMON_COST,
                134,
            );
            self.list_frame(x, y, w, h, list, true);
            for (i, e) in list.entries.iter().enumerate() {
                let top = y + i as i32 * h;
                let on = i == usize::from(list.row);
                let color = if on {
                    AQUA
                } else if e.id == 0 {
                    PALE
                } else {
                    LIGHT
                };
                if e.id != 0 {
                    self.face(e.id, x + 3, top + 4, h - 8);
                }
                self.label(x + 38, top + 26, 20., color, true, &e.detail, 104);
                self.label(
                    x + 150,
                    top + 27,
                    if on { 26. } else { 23. },
                    color,
                    true,
                    &e.name,
                    w - 238,
                );
                if let Some(value) = list.secondary.get(i) {
                    let space = 82;
                    self.center(
                        x + w - space,
                        top + 27,
                        space,
                        25.,
                        if current { 0xa9f26c } else { color },
                        value,
                    );
                }
                if hover == Some(i as u8) {
                    self.rect(x + w - 4, top + 3, 3, h - 6, LIGHT);
                }
            }
            self.strip_help(x - 16, y + height + 16, w + 32, &list.help);
        } else if view.mode == PARTNER_SKILLS {
            use crate::controls::{PARTNER_LEFT, PARTNER_WIDTH};
            let height = h * list.entries.len() as i32;
            self.strip(PARTNER_LEFT, y - 10, PARTNER_WIDTH, (height + 20).max(145));
            self.list_frame(x, y, w, h, list, true);
            for (i, (e, s)) in list.entries.iter().zip(&list.skills).enumerate() {
                let top = y + i as i32 * h;
                self.skill_strip((x, top + h / 2, w, h), e, s, i == list.row as usize);
                if hover == Some(i as u8) {
                    self.rect(x + w - 4, top, 3, h - 2, LIGHT);
                }
            }
            let l = x + w + 16;
            let width = PARTNER_LEFT + PARTNER_WIDTH - l - 12;
            self.learnable(l, y, width, &list.learnable);
            for (i, line) in self
                .wrap(&list.help, 22., false, width, 5)
                .iter()
                .enumerate()
            {
                self.label(l, y + 70 + 26 * i as i32, 22., LIGHT, false, line, width);
            }
        } else if list.entries.is_empty() && matches!(view.mode, SKILLS | PROFILE) {
            let shift = if view.swap_sheet || view.demon_data {
                623
            } else {
                0
            };
            self.panel(693 - shift, 458, 464, 124);
            self.rect(693 - shift, 458, 464, 2, AQUA);
            self.label(711 - shift, 491, 23., AQUA, true, &list.heading, 422);
            if let Some(label) = list.secondary.first() {
                self.center(980 - shift, 491, 155, 22., LIGHT, label);
            }
            self.metal_row(704 - shift, 504, 442, 62);
            if view.mode == SKILLS {
                self.center(
                    711 - shift,
                    543,
                    428,
                    25.,
                    LIGHT,
                    crate::i18n::ITS_SKILLS_ARE_UNKNOWN,
                );
            } else {
                self.center(711 - shift, 549, 428, 42., PALE, "?");
            }
        } else if !reading {
            let height = h * list.entries.len() as i32;
            self.panel(x - 15, y - 55, w + 30, height + 71);
            let reserved = if view.swap_sheet && view.mode == DEMON {
                self.learnable(x + 128, y - 53, w - 218, &list.learnable);
                w - 118
            } else if biography(view.mode) {
                if let Some(label) = list.secondary.first() {
                    if view.demon_data {
                        self.center(x + w - 142, y - 20, 75, 19., LIGHT, label);
                    } else {
                        self.center(x + w - 254, y - 20, 154, 22., LIGHT, label);
                    }
                }
                if view.demon_data {
                    151
                } else {
                    262
                }
            } else {
                99
            };
            self.label(x + 8, y - 20, 25., AQUA, true, &list.heading, w - reserved);
            let first = list.start + 1;
            let indicator = if view.mode == LOG {
                format!(
                    "{}–{} / {}",
                    first,
                    first + list.entries.len() as u16 - 1,
                    list.total
                )
            } else {
                format!("{} / {}", first + list.row as u16, list.total)
            };
            let nw = if view.demon_data && biography(view.mode) {
                66
            } else {
                92
            };
            self.center(x + w - nw - 3, y - 21, nw, 20., PALE, &indicator);
            let selectable = view.mode != LOG && !biography(view.mode);
            if selectable {
                self.list_frame(x, y, w, h, list, true);
            } else {
                self.scroll_rail(
                    x + w + 3,
                    y,
                    height,
                    list.start as usize,
                    list.entries.len(),
                    list.total as usize,
                );
            }
            for (i, e) in list.entries.iter().enumerate() {
                let top = y + h * i as i32;
                let selected = selectable && i == list.row as usize;
                if hover == Some(i as u8) && view.mode != LOG && !biography(view.mode) {
                    self.rect(x + w - 5, top + 2, 4, h - 5, LIGHT);
                }
                let color = if selected { AQUA } else { LIGHT };
                if view.mode == ANALYZE {
                    self.label(x + 35, top + 25, 21., color, true, &e.name, w - 76);
                    self.center(x + w - 44, top + 24, 40, 19., PALE, &e.detail);
                } else if skill_page(view.mode) || view.mode == ORDER {
                    if view.mode == ORDER && e.marker == crate::inventory::Marker::Moving {
                        self.shade(x, top, w, h - 1, 0x0878ae, 134);
                    }
                    self.skill_strip(
                        (x, top + h / 2, w, h),
                        e,
                        list.skills.get(i).unwrap_or(&Default::default()),
                        selected,
                    );
                } else if biography(view.mode) {
                    if view.demon_data {
                        self.draw_line(x + 8, top + 27, 23., LIGHT, false, &e.name, w - 16, false);
                    } else {
                        self.label(x + 12, top + 27, 25., LIGHT, false, &e.name, w - 24);
                    }
                } else if view.mode == INBOX {
                    let fresh = e.marker == crate::inventory::Marker::Fresh;
                    let offset = if let Some(sender) = e.icon.and_then(mail_sender) {
                        self.rect(x + 32, top + 9, 38, 38, 0x0b1015);
                        self.partner_face(sender, x + 33, top + 10, 36);
                        self.outline(x + 32, top + 9, 38, 38, 1, PALE);
                        80
                    } else {
                        37
                    };
                    self.label(
                        x + offset,
                        top + 37,
                        24.,
                        LIGHT,
                        true,
                        &e.detail,
                        w - offset - 110,
                    );
                    if fresh {
                        self.rect(x + w - 91, top + 15, 72, 28, 0x161707);
                        self.outline(x + w - 91, top + 15, 72, 28, 2, 0xe7fb27);
                        self.center(x + w - 88, top + 36, 66, 21., 0xf4ff36, crate::i18n::NEW);
                    }
                    self.rect(
                        x + 33,
                        top + 51,
                        w - 51,
                        2,
                        if selected { AQUA } else { 0x636970 },
                    );
                    self.label(
                        x + 35,
                        top + 86,
                        if selected { 30. } else { 27. },
                        color,
                        true,
                        &e.name,
                        w - 52,
                    );
                } else if view.mode == LOG {
                    self.label(x + 16, top + 31, 24., AQUA, true, &e.name, w - 30);
                    self.label(x + 81, top + 64, 27., LIGHT, true, &e.detail, w - 104);
                } else {
                    let suffix = if e.detail.is_empty() { 0 } else { 141 };
                    self.label(
                        x + 38,
                        top + h / 2 + 8,
                        24.,
                        color,
                        true,
                        &e.name,
                        w - suffix - 49,
                    );
                    if suffix > 0 {
                        self.label(
                            x + w - suffix,
                            top + h / 2 + 8,
                            21.,
                            if e.marker == crate::inventory::Marker::Fresh {
                                0xe4f451
                            } else {
                                PALE
                            },
                            true,
                            &e.detail,
                            suffix - 6,
                        )
                    }
                }
            }
            if view.demon_data {
                if view.mode != PROFILE {
                    if view.mode == ANALYZE && list.help.len() == 2 {
                        self.strip(x - 15, y + height + 16, w + 30, 78);
                        for (i, line) in list.help.iter().enumerate() {
                            self.draw_line(
                                x - 3,
                                y + height + 48 + 29 * i as i32,
                                23.,
                                LIGHT,
                                false,
                                line,
                                w + 6,
                                false,
                            );
                        }
                    } else {
                        self.strip_help(x - 15, y + height + 16, w + 30, &list.help);
                    }
                }
            } else if skill_page(view.mode) || view.mode == ORDER {
                let mut top = y + height + 19;
                if !view.swap_sheet
                    && (!list.learnable.is_empty()
                        || matches!(
                            view.mode,
                            DEMON | crate::fusion::PREVIEW | crate::fusion::combat::SKILLS
                        ))
                {
                    self.panel(x - 15, top, w + 30, 47);
                    self.learnable(x, top, w, &list.learnable);
                    top += 51;
                }
                if view.swap_sheet {
                    self.party_help(&list.help)
                } else {
                    self.floating_help(x - 15, top, w + 30, &list.help);
                }
            } else if matches!(view.mode, ANALYZE | EQUIPMENT) {
                if view.swap_sheet {
                    self.party_help(&list.help);
                } else {
                    self.floating_help(603, y + height + 19, 406, &list.help);
                }
            }
        }
        let actions = crate::database::actions(view.mode);
        let (left, top) = action_origin(view);
        if (view.swap_sheet
            || view.demon_data
            || view.mode == PARTNER_SKILLS
            || matches!(
                view.mode,
                crate::fusion::BOOK | crate::fusion::REGISTER | crate::fusion::PREVIOUS
            ))
            && !self.motion.inspecting()
        {
            self.hints
                .hidden
                .push([left, top, actions.len() as i32 * 155, 50]);
            return;
        }
        for (i, &(btn, name)) in actions.iter().enumerate() {
            self.hint(
                left + i as i32 * 155,
                top + 33,
                151,
                btn,
                name,
                btn != Pad::A || view.ready,
            )
        }
    }
}

impl Ui {
    pub(super) fn partner_offer(&mut self, list: &List) {
        // The guest draws the level and HP above this panel, and the
        // partner portrait and answers occupy the right side.
        let (x, y, w) = (51, 249, 460);
        let n = list.entries.len() as i32;
        let h = (232 / n.max(1)).min(41);
        self.panel(x - 11, y - 12, w + 22, n * h + 62);
        for (i, (entry, info)) in list.entries.iter().zip(&list.skills).enumerate() {
            let t = y + i as i32 * h;
            let selected = !list.help.is_empty() && i == list.row as usize;
            if selected {
                self.focus_bar(x - 8, t, w + 8, h, true);
            } else {
                self.metal_row(x, t, w, h - 1);
            }
            self.skill_strip((x, t + h / 2, w, h), entry, info, selected);
        }
        self.learnable(x, y + n * h, w, &list.learnable);
        self.floating_help(717, 437, 524, &list.help);
    }

    pub(super) fn skill_change(&mut self, list: &crate::inventory::List, confirming: bool) {
        let (x, w) = (57, 424);
        let last = list.entries.len() - 1;
        let focus = list
            .entries
            .iter()
            .position(|e| e.marker == crate::inventory::Marker::Inspected)
            .unwrap_or(last);
        let row = usize::from(list.row);
        // Keep the two relevant skills above the reply box. The other
        // rows return if the player chooses Reconsider.
        let n = if confirming { 1 } else { last };
        let h = if n > 6 { 32 } else { 40 };
        let y = if confirming { 68 } else { 114 };
        let bottom = y + n as i32 * h;
        let new = bottom + 49;
        self.panel(x - 15, y - 45, w + 30, new + h - y + 64);
        self.center(x, y - 13, w, 25., AQUA, crate::i18n::SKILLS);
        for i in 0..n {
            let k = if confirming { row } else { i };
            let top = y + h * i as i32;
            let selected = !confirming && k == focus;
            if selected {
                self.focus_bar(x - 13, top, w + 13, h, true);
            } else {
                self.metal_row(x, top, w, h);
                if k == row {
                    self.rect(x, top, 5, h, 0xffcd5e);
                }
            }
            self.skill_strip(
                (x, top + h / 2, w, h),
                &list.entries[k],
                &list.skills[k],
                selected,
            );
        }
        self.center(x, bottom + 32, w, 24., AQUA, crate::i18n::CHANGED_SKILL);
        let selected = confirming || focus == last;
        if selected {
            self.focus_bar(x - 13, new - 3, w + 13, h + 6, true);
        } else {
            self.metal_row(x, new, w, h);
        }
        self.skill_strip(
            (x, new + h / 2, w, h),
            &list.entries[last],
            &list.skills[last],
            selected,
        );
        if !confirming {
            self.floating_help(x - 15, new + h + 23, w + 30, &list.help);
        }
    }
}
