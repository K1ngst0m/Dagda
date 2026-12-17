use super::*;
use zakuro_core::services::hid::PadState as Pad;

impl Ui {
    pub(super) fn recommendations(
        &mut self,
        c: &crate::menu::Camp,
        x: i32,
        top: i32,
        w: i32,
        row: Option<u8>,
        hover: Option<u8>,
    ) {
        let compact = row.is_none();
        let step = if compact { 76 } else { 94 };
        if compact {
            self.strip(x, top - 42, w, 42);
            self.label(
                x + 14,
                top - 12,
                27.,
                AQUA,
                true,
                crate::i18n::RECOMMENDED,
                w / 2 - 16,
            );
            if let Some(limit) = c.fusion_limit {
                self.label(
                    x + w / 2 + 6,
                    top - 12,
                    22.,
                    LIGHT,
                    true,
                    crate::i18n::FUSION_LIMIT,
                    w / 2 - 106,
                );
                self.label(
                    x + w - 91,
                    top - 12,
                    24.,
                    LIGHT,
                    true,
                    &format!("Lv. {limit}"),
                    84,
                );
            }
            self.rect(x, top - 2, w, 2, AQUA);
        } else {
            self.panel(x - 9, top - 54, w + 18, 54 + step * c.pairs.len() as i32);
            self.label(
                x + 14,
                top - 17,
                29.,
                AQUA,
                true,
                crate::i18n::RECOMMENDED,
                w - 28,
            );
        }
        for (i, pair) in c.pairs.iter().enumerate() {
            let y = top + step * i as i32;
            if row == Some(i as u8) {
                self.focus_bar(x - 7, y - 2, w + 7, 90, true);
            } else if compact {
                self.strip(x, y, w, step);
                self.rect(x, y + step - 1, w, 1, 0x486979);
            } else {
                self.metal_row(x, y, w, step - 6);
            }
            for (j, id) in pair.portraits.iter().enumerate() {
                self.face(
                    *id,
                    x + 10 + j as i32 * 71,
                    y + if compact { 10 } else { 14 },
                    56,
                );
            }
            self.label(x + 68, y + 51, 22., LIGHT, true, "+", 19);
            self.label(x + 139, y + 51, 22., LIGHT, true, "=", 19);
            self.label(
                x + 220,
                y + 36,
                23.,
                LIGHT,
                true,
                &format!("Lv. {}", pair.level),
                76,
            );
            self.label(x + 301, y + 36, 28., AQUA, true, &pair.result, w - 311);
            let badge = compact && pair.new;
            self.label(
                x + 220,
                y + 65,
                22.,
                LIGHT,
                true,
                &pair.parents,
                w - 228 - if badge { 66 } else { 0 },
            );
            if badge {
                self.rect(x + w - 68, y + 41, 60, 28, 0x080909);
                self.outline(x + w - 68, y + 41, 60, 28, 1, 0xfffa00);
                self.center(x + w - 66, y + 63, 56, 21., 0xfffa00, crate::i18n::NEW);
            }
            if hover == Some(i as u8) {
                self.rect(x + w - 5, y + 3, 4, 80, AQUA);
            }
        }
    }
    pub(super) fn fusion_ceremony(&mut self, list: &crate::inventory::List) {
        let n = list.entries.len() as i32;
        let w = (n.min(4) * 180).max(360);
        self.panel(28, 22, w + 22, 61 + 57 * ((n + 3) / 4));
        let accident = list.heading == crate::i18n::FUSION_ERROR;
        if accident {
            self.metal_row(40, 30, w - 2, 40);
            self.shade(40, 30, w - 2, 40, 0x98060b, 190);
            self.outline(40, 30, w - 2, 40, 2, 0xff594a);
            self.center(48, 60, w - 18, 28., LIGHT, &list.heading);
        } else {
            self.label(48, 59, 26., AQUA, true, crate::i18n::FUSION, 104);
            self.label(159, 59, 29., LIGHT, true, &list.heading, w - 128);
        }
        for (i, entry) in list.entries.iter().enumerate() {
            let x = 40 + 180 * (i as i32 % 4);
            let y = 72 + 57 * (i as i32 / 4);
            self.metal_row(x, y, 178, 54);
            self.face(entry.id, x + 2, y + 2, 50);
            if accident {
                self.outline(x, y, 178, 54, 2, 0xd64339);
            }
            self.label(x + 55, y + 35, 23., LIGHT, true, &entry.name, 119);
        }
        if list.ready {
            let (x, y, width) = crate::fusion::SKIP_BUTTON;
            self.hint(x, y + 32, width, Pad::X, crate::i18n::SKIP, true);
        }
    }

    pub(super) fn inheritance(
        &mut self,
        game: &Game,
        active: &crate::inventory::List,
        other: &crate::inventory::List,
        hover: Option<u8>,
    ) {
        let inherited = if active.mode == crate::fusion::INHERIT {
            active
        } else {
            other
        };
        // During transfer the parent cursor remains in memory, but the
        // destination cell on the left is the only highlighted row.
        for (focused, list) in [(false, other), (active.ready, active)] {
            let (x, y, w, h) = crate::controls::geometry(crate::game::View {
                mode: list.mode,
                count: list.entries.len() as u8,
                ..game.view
            });
            let slots = list.mode == crate::fusion::INHERIT;
            let n = list.entries.len();
            self.panel(x - 14, y - 56, w + 28, 69 + h * n as i32);
            self.label(
                x + 10,
                y - 20,
                28.,
                if focused { AQUA } else { LIGHT },
                true,
                &list.heading,
                w - 112,
            );
            // The destination cursor can stay on the last slot of the previous
            // fusion even after the game has cleared all inherited skills.
            let count = if slots {
                list.entries.iter().filter(|skill| skill.id != 0).count()
            } else {
                usize::from(list.start) + usize::from(list.row) + 1
            };
            self.center(
                x + w - 102,
                y - 20,
                99,
                22.,
                LIGHT,
                &format!("{count} / {}", list.total),
            );
            self.list_frame(x, y, w, h, list, focused);
            for (i, e) in list.entries.iter().enumerate() {
                let t = y + i as i32 * h;
                let selected = focused && i == usize::from(list.row);
                if !active.ready && slots && i == usize::from(list.row) {
                    self.shade(x, t, w - 3, h, 0x18dafe, 173);
                } else if active.ready && !focused && i == usize::from(list.row) {
                    self.outline(x, t, w - 3, h, 2, AQUA);
                }
                if focused && hover == Some(i as u8) {
                    self.rect(x + w - 6, t, 4, h, AQUA);
                }
                if active.ready
                    && !slots
                    && e.id != 0
                    && inherited.entries.iter().any(|v| v.id == e.id)
                {
                    self.shade(x, t + 2, w - 3, h - 4, 0x0188b1, 108);
                }
                self.skill_strip(
                    (x, t + h / 2, w - 4, h),
                    e,
                    list.skills.get(i).unwrap_or(&Default::default()),
                    selected,
                );
            }
        }
        // The destination column has at most eight rows. Keep its markers
        // underneath it even when the parent column scrolls to row ten.
        let (_, y, _, step) = crate::controls::geometry(crate::game::View {
            mode: inherited.mode,
            ..game.view
        });
        let learn_y = y + 13 + step * inherited.entries.len() as i32;
        use crate::controls::{INHERIT_WIDTH, PARTY_X, RESULT_RIGHT};
        self.strip(PARTY_X, learn_y, INHERIT_WIDTH, 50);
        self.learnable(PARTY_X, learn_y, INHERIT_WIDTH, &active.learnable);
        self.sheet_help(&active.help, RESULT_RIGHT - PARTY_X);
        self.camp_keys(game.view);
        self.footer();
    }

    pub(super) fn fusion_results(
        &mut self,
        game: &Game,
        list: &crate::inventory::List,
        hover: Option<u8>,
    ) {
        let (x, y, w, h) = crate::controls::geometry(game.view);
        let compact = list.mode == crate::fusion::COMPACT;
        let recipe = list.mode == crate::fusion::RECIPE;
        let width = if compact || recipe {
            w
        } else {
            i32::from(game.view.count.max(2)) * w
        };
        let height = if compact || recipe {
            h * list.entries.len() as i32
        } else {
            h
        };
        if compact {
            self.strip(x - 11, y - 59, width + 22, height + 68);
        } else {
            self.panel(x - 11, y - 69, width + 22, height + 83);
        }
        self.label(
            x + 11,
            y - 25,
            27.,
            AQUA,
            true,
            &list.heading,
            width - if recipe { 20 } else { 160 },
        );
        if !recipe {
            self.center(
                x + width - 148,
                y - 25,
                133,
                24.,
                LIGHT,
                &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
            );
        }
        for (i, entry) in list.entries.iter().enumerate() {
            let left = if compact || recipe {
                x
            } else {
                x + i as i32 * w
            };
            let top = if compact || recipe {
                y + i as i32 * h
            } else {
                y
            };
            let active = !recipe && list.row as usize == i;
            let size = if compact || recipe { h - 6 } else { 211 };
            let mid = if compact || recipe {
                left + size / 2 + 13
            } else {
                left + w / 2
            };
            if active {
                self.cursor(left, top, w - 4, h - 1);
            } else {
                self.metal_row(left, top, w - 4, h - 1);
            }
            if !recipe && hover == Some(i as u8) {
                self.rect(left, top + h - 4, w - 4, 3, LIGHT);
            }
            if entry.id != 0 {
                self.face(entry.id, mid - size / 2, top + 3, size);
            } else {
                self.center(
                    mid - size / 2,
                    top + size * 2 / 3,
                    size,
                    if recipe { 35. } else { 52. },
                    MUTED,
                    "?",
                );
            }
            if compact || recipe {
                self.label(
                    left + size + 24,
                    top + h / 2 + 9,
                    26.,
                    LIGHT,
                    true,
                    &entry.name,
                    w / 2 - size - 35,
                );
                self.label(
                    left + w / 2,
                    top + h / 2 + 8,
                    22.,
                    AQUA,
                    true,
                    &entry.detail,
                    w / 2 - if recipe { 14 } else { 88 },
                );
            } else {
                self.center(left, top + 243, w, 29., LIGHT, &entry.name);
                self.center(left, top + 278, w, 24., AQUA, &entry.detail);
            }
            if let Some(label) = list.secondary.get(i).filter(|s| !s.is_empty()) {
                let l = left + w - 80;
                let t = top + (h - 26) / 2;
                self.rect(l, t, 65, 26, 0x101710);
                self.outline(l, t, 65, 26, 2, 0xc3eb37);
                self.center(l, t + 20, 65, 19., 0xeeff64, label);
            }
        }
        if recipe {
            self.floating_help(664, 478, 586, &list.help);
        } else if compact {
            self.strip_help(x - 11, y + height + 9, width + 22, &list.help);
        } else if game.view.count <= 2 {
            self.floating_help(707, 414, 544, &list.help);
        } else {
            self.floating_help(30, 452, 770, &list.help);
        }
        self.camp_keys(game.view);
        self.footer();
    }

    pub(super) fn fusion(&mut self, game: &Game, hover: Option<u8>) {
        let Some(s) = game.camp.as_ref().and_then(|c| c.fusion.as_ref()) else {
            return;
        };
        if game.choices.is_some() {
            return;
        }
        let (l, t, w, h, cap) = crate::fusion::grid(game.view.mode, game.view.count);
        let offset = game.view.row.saturating_sub(4) / 8 * 8;
        let bottom = t + h * i32::from(cap.min(game.view.count).div_ceil(4));
        self.strip(l - 5, t - 42, w * 4 + 10, bottom - t + 47);
        self.label(l + 8, t - 14, 23., AQUA, true, crate::i18n::FUSION, 125);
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
            if game.view.row == n {
                self.focus_bar(x - 2, y - 2, w + 1, h, true);
            } else {
                self.metal_row(x, y, w - 3, h - 4);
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
                    let edge = h - 7;
                    self.face(u.portrait, x + 3, y + 2, edge);
                    self.label(
                        x + edge + 7,
                        y + h / 2 + 6,
                        21.,
                        if pinned { 0xffd044 } else { LIGHT },
                        true,
                        &u.name,
                        w - edge - 14,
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
                        if pinned {
                            crate::i18n::FIRST_SLOT
                        } else {
                            crate::i18n::PARTY
                        },
                        58,
                    );
                }
            } else {
                self.center(
                    x + 26,
                    y + h / 2 + 6,
                    w - 34,
                    20.,
                    MUTED,
                    crate::i18n::EMPTY,
                );
            }
        }
        if self.motion.inspecting() {
            for (i, (k, name)) in crate::fusion::SHORTCUTS.into_iter().enumerate() {
                self.hint(l + w * i as i32, 650, w - 7, k, name, true);
            }
        } else {
            self.hints.hidden.push([l, 617, w * 4, 64]);
            self.strip_help(l - 5, bottom + 6, w * 4 + 10, &game.help);
        }
    }
}

impl Ui {
    pub(super) fn condition_row(
        &mut self,
        (x, y, w, h): (i32, i32, i32, i32),
        e: &crate::inventory::Entry,
        active: bool,
    ) {
        let mid = y + h / 2;
        let left = if active { x - 9 } else { x + 8 };
        let toggle = matches!(e.id, 3 | 4 | 13..=15);
        if matches!(e.id, 2 | 5 | 12) {
            self.outline(left, mid - 12, 24, 24, 2, AQUA);
            self.center(left + 1, mid + 8, 22, 25., AQUA, &e.detail);
            self.center(x + 33, mid + 9, w - 68, 25., LIGHT, &e.name);
            return;
        }
        if active && toggle {
            self.rect(x - 13, y + 2, w + 8, h - 4, 0x51d9fa);
        }
        let checked = e.marker == crate::inventory::Marker::Checked;
        self.rect(left, mid - 10, 21, 21, 0x040609);
        self.outline(left, mid - 10, 21, 21, 2, 0x78909a);
        if checked {
            for i in 0..7 {
                self.rect(left + 2 + i, mid - 4 + i, 4, 5, 0xe13224);
            }
            for i in 0..16 {
                self.rect(left + 8 + i, mid + 2 - i, 4, 5, 0xff3627);
            }
        }
        let color = if active && toggle {
            0x06101b
        } else if active {
            AQUA
        } else {
            LIGHT
        };
        self.label(
            left + 31,
            mid + 9,
            if active { 27. } else { 24. },
            color,
            true,
            &e.name,
            if toggle { w - 52 } else { 160 },
        );
        if !toggle {
            let l = x + 201;
            self.shade(l, mid - 14, w - 208, 29, 0x000000, 205);
            self.label(l + 6, mid + 8, 24., LIGHT, true, &e.detail, w - 247);
            self.outline(x + w - 32, mid - 12, 22, 25, 1, 0xcddae6);
            self.art(
                "list",
                [32, 20, 11, 7],
                [x + w - 30, mid - 5, 18, 12],
                LIGHT,
                1.,
            );
        }
    }
}
