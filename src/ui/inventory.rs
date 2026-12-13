use super::*;
use zakuro_core::services::hid::PadState as Pad;
impl Ui {
    fn market(&mut self, list: &crate::inventory::List, hover: Option<u8>) {
        use crate::shop;
        let (x, y, w, h) = crate::controls::geometry(crate::game::View {
            page: Page::List,
            mode: list.mode,
            ..Default::default()
        });
        let narrow = shop::fitting(list.mode);
        let dx = shop::shift(list.mode);
        if let Some((n, max)) = list.quantity {
            self.panel(462 + dx, 24, 389, 70);
            let key = if list.confirming { MUTED } else { LIGHT };
            self.keycap(477 + dx, 40, 51, 38, "−", key);
            self.center(540 + dx, 68, 234, 29., LIGHT, &format!("×{n}  /  {max}"));
            self.keycap(785 + dx, 40, 51, 38, "+", key);
        } else if list.mode != shop::APPRAISE {
            self.panel(462 + dx, 24, 389, 70);
            self.hint(465 + dx, 67, 115, Pad::L, "Prev", true);
            self.hint(580 + dx, 67, 142, Pad::X, "Sort", true);
            self.hint(722 + dx, 67, 124, Pad::R, "Next", true);
        }
        self.panel(
            x - 12,
            y - 53,
            w + 24,
            h * list.entries.len().max(1) as i32 + 68,
        );
        self.label(x + 8, y - 18, 25., AQUA, true, &list.heading, w - 73);
        if !narrow {
            self.center(x + w - 244, y - 18, 120, 22., LIGHT, "Price");
            self.center(x + w - 120, y - 18, 94, 22., LIGHT, "Have");
        } else {
            self.center(
                x + w - 64,
                y - 18,
                64,
                20.,
                PALE,
                &format!("{}/{}", list.start + list.row as u16 + 1, list.total),
            );
        }
        self.list_frame(x, y, w, h, list, true);
        for (i, e) in list.entries.iter().enumerate() {
            let top = y + h * i as i32;
            let selected = i == list.row as usize;
            if hover == Some(i as u8) {
                self.rect(x + w - 6, top, 4, h - 3, LIGHT);
            }
            if let Some(icon) = e.icon {
                let side = if narrow {
                    21
                } else if selected {
                    30
                } else {
                    25
                };
                self.affinity_icon(
                    icon,
                    x + if selected { -8 } else { 7 },
                    top + if narrow { 3 } else { (h - side) / 2 },
                    side,
                    0,
                    selected,
                );
            }
            let (value, amount) = e.detail.split_once('×').unwrap_or(("", &e.detail));
            let col = if selected { AQUA } else { LIGHT };
            if narrow {
                self.label(x + 39, top + 19, 20., col, true, &e.name, w - 42);
                self.label(x + 41, top + 42, 20., PALE, true, value.trim(), 85);
                self.label(
                    x + 132,
                    top + 42,
                    20.,
                    PALE,
                    true,
                    &format!("×{}", amount.trim()),
                    69,
                );
            } else {
                self.label(
                    x + if selected { 33 } else { 43 },
                    top + 27,
                    if selected { 29. } else { 25. },
                    col,
                    true,
                    &e.name,
                    w - 288,
                );
                self.center(x + w - 244, top + 26, 120, 24., LIGHT, value.trim());
                self.center(x + w - 120, top + 26, 94, 24., PALE, amount.trim());
            }
        }
        if narrow {
            self.panel(23, 652, 810, 66);
            self.label(43, 694, 23., LIGHT, false, &list.help.join("  "), 763);
        } else {
            self.floating_help(46, 359, 538, &list.help);
        }
        self.footer(list.mode != shop::APPRAISE, list.ready);
    }

    pub(super) fn element(&mut self, idx: u8, x: i32, y: i32, size: i32) {
        let (a, b) = if idx >= 20 {
            let v = i32::from(idx - 20);
            (68 + (v % 5) * 12, (v / 5) * 12)
        } else {
            (i32::from(idx % 5) * 12, i32::from(idx / 5) * 12)
        };
        self.art("elem", [a, b, 12, 12], [x, y, size, size], 0xffffff, 1.);
    }
    pub(super) fn camp_contents(&mut self, c: &crate::menu::Camp) -> bool {
        if !c.equipment.is_empty() {
            let (left, top, width, step) = crate::controls::GEAR_SLOTS;
            self.panel(left - 11, top - 15, width + 22, 7 * step + 33);
            for (i, e) in c.equipment.iter().enumerate() {
                let y = top + i as i32 * step;
                let selected = i as u8 == c.row;
                if selected {
                    self.cursor(left, y, width, step - 2);
                } else {
                    self.metal_row(left, y, width, step - 2);
                }
                self.element(20 + i as u8, left + 35, y + 7, 31);
                self.label(
                    left + 81,
                    y + 33,
                    25.,
                    PALE,
                    true,
                    c.entries.get(i).map_or("", |v| v.label()),
                    177,
                );
                self.label(
                    left + 280,
                    y + 33,
                    26.,
                    if selected { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    326,
                );
            }
            true
        } else if matches!(c.group, 8 | 10 | 11) {
            if c.pairs.is_empty() {
                return true;
            }
            let w = 535;
            self.panel(34, 103, w, 58 + 94 * c.pairs.len() as i32);
            self.label(59, 143, 29., AQUA, true, "Recommended", 485);
            for (i, pair) in c.pairs.iter().enumerate() {
                let y = 160 + 94 * i as i32;
                if !c.open && i as u8 == c.row {
                    self.focus_bar(42, y, w - 16, 86, true);
                } else {
                    self.metal_row(43, y, w - 18, 86);
                }
                for (j, id) in pair.portraits.iter().enumerate() {
                    self.face(*id, 56 + j as i32 * 71, y + 13, 56);
                }
                self.label(112, y + 50, 22., LIGHT, true, "+", 19);
                self.label(182, y + 50, 22., LIGHT, true, "=", 19);
                self.label(268, y + 36, 27., AQUA, true, &pair.result, 267);
                self.label(268, y + 68, 21., LIGHT, true, &pair.parents, 277);
            }
            true
        } else {
            false
        }
    }

    pub(super) fn inventory(&mut self, game: &Game, hover: Option<u8>) {
        let Some(list) = &game.list else {
            return;
        };
        if crate::database::is_page(list.mode) {
            self.database(game.view, list, hover);
            return;
        }
        let (x, y, w, h) = crate::controls::geometry(game.view);
        if list.mode == crate::camp::PARTNER {
            if game.choices.is_some() {
                return;
            }
            let cols = list.entries.len().min(4) as i32;
            let rows = list.entries.len().div_ceil(4) as i32;
            self.panel(x - 10, y - 11, w * cols + 20, h * rows + 14);
            for (i, e) in list.entries.iter().enumerate() {
                let left = x + i as i32 % 4 * w;
                let top = y + i as i32 / 4 * h;
                let on = i == usize::from(list.row);
                if on {
                    self.cursor(left, top, w - 4, h - 4);
                }
                if hover == Some(i as u8) {
                    self.rect(left, top + 3, 3, h - 9, AQUA);
                }
                self.partner_face(e.id, left + 10, top + 3, 68);
                self.label(
                    left + 86,
                    top + 29,
                    25.,
                    if on { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    w - 100,
                );
                self.label(left + 86, top + 60, 20., LIGHT, true, &e.detail, w - 96);
                if list.main_partner == Some(i as u8) {
                    self.brush(left + 9, top + 48, 68, 23, 0x338acc);
                    self.center(left + 9, top + 66, 68, 18., LIGHT, "Main");
                }
            }
            self.panel(19, 646, 1242, 68);
            for (i, line) in list.help.iter().take(2).enumerate() {
                self.label(39, 674 + 26 * i as i32, 20., PALE, false, line, 575);
            }
            self.hint(631, 688, 114, Pad::L, "Skills", true);
            self.hint(752, 688, 116, Pad::R, "Skills", true);
            self.hint(883, 688, 148, Pad::B, "Back", true);
            self.hint(1051, 688, 190, Pad::A, "Set main", game.can_confirm());
            return;
        }
        if list.mode == crate::inventory::TERMINAL {
            let height = list.entries.len() as i32 * h;
            self.panel(x - 10, y - 61, w + 20, height + 74);
            self.rect(x - 10, y - 61, w + 20, 2, RULE);
            self.label(x + 9, y - 22, 27., AQUA, true, &list.heading, w - 87);
            self.center(
                x + w - 85,
                y - 22,
                82,
                21.,
                PALE,
                &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
            );
            self.list_frame(x, y, w, h, list, true);
            for (i, e) in list.entries.iter().enumerate() {
                let t = y + i as i32 * h;
                let selected = i == list.row as usize;
                if hover == Some(i as u8) {
                    self.rect(x - 4, t, 3, h - 2, LIGHT);
                }
                self.label(
                    if selected { x - 6 } else { x + 12 },
                    t + 29,
                    if selected { 29. } else { 25. },
                    if selected { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    w - 54,
                );
            }
            self.floating_help(x - 10, y + height + 22, w + 20, &list.help);
            self.command_strip(Some("Exit"), list.ready);
            return;
        }
        if (crate::shop::APPRAISE..=139).contains(&list.mode) {
            self.market(list, hover);
            return;
        }
        if list.mode == crate::results::REPLACE {
            let bottom = y + h * list.entries.len() as i32;
            self.panel(x - 12, y - 56, w + 24, bottom - y + 66);
            self.label(x + 9, y - 20, 27., AQUA, true, &list.heading, w - 16);
            for (i, e) in list.entries.iter().enumerate() {
                let top = y + i as i32 * h;
                let new = i + 1 == list.entries.len() && !list.secondary.is_empty();
                let active = game.view.ready && list.row as usize == i;
                if active {
                    self.cursor(x, top, w, h - 1)
                } else {
                    self.metal_row(x, top, w, h - 1)
                }
                if hover == Some(i as u8) {
                    self.rect(x + w - 5, top, 4, h - 2, LIGHT)
                }
                if let Some(icon) = e.icon {
                    self.element(icon, x + 18, top + 4, 23);
                }
                let color = if active || new { AQUA } else { LIGHT };
                self.label(
                    x + 39,
                    top + 24,
                    22.,
                    color,
                    true,
                    &e.name,
                    if new { 207 } else { 275 },
                );
                if new {
                    self.label(x + 252, top + 23, 18., AQUA, true, "New", 63);
                }
                self.label(x + w - 86, top + 24, 21., PALE, true, &e.detail, 80);
            }
            self.floating_help(x - 12, bottom + 12, w + 24, &list.help);
            self.footer(false, list.ready);
            return;
        }
        if list.mode == 110 {
            self.panel(44, 62, 524, 88);
            self.label(62, 96, 23., PALE, true, &list.secondary[0], 473);
            self.label(
                64,
                132,
                27.,
                AQUA,
                true,
                &format!("Fusion    {}", list.heading),
                473,
            );
            return;
        }
        if list.mode == 108 {
            self.panel(x - 11, y - 69, w * 4 + 20, h + 83);
            self.label(x + 11, y - 25, 29., AQUA, true, &list.heading, 790);
            self.center(
                958,
                y - 25,
                198,
                24.,
                LIGHT,
                &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
            );
            for (i, entry) in list.entries.iter().enumerate() {
                let left = x + i as i32 * w;
                if list.row as usize == i {
                    self.cursor(left, y, w - 4, h);
                }
                if hover == Some(i as u8) {
                    self.rect(left, y + h - 4, w - 4, 3, LIGHT);
                }
                if entry.id != 0 {
                    self.face(entry.id, left + 29, y + 5, 211);
                } else {
                    self.center(left, y + 130, w, 60., MUTED, "?");
                }
                self.center(left, y + 243, w, 29., LIGHT, &entry.name);
                self.center(left, y + 278, w, 24., AQUA, &entry.detail);
            }
            self.help(&list.help);
            self.footer(true, true);
            return;
        }
        if list.mode == crate::journal::MODE {
            self.panel(x - 12, y - 11, 2 * w + 24, h * 2 + 21);
            for (i, e) in list.entries.iter().enumerate() {
                let left = x + (i / 2) as i32 * w;
                let top = y + h * (i % 2) as i32;
                let sel = i == list.row as usize;
                if sel {
                    self.cursor(left, top, w - 2, h - 1);
                } else {
                    self.metal_row(left, top, w - 2, h - 1);
                }
                if hover == Some(i as u8) {
                    self.rect(left + w - 4, top, 3, h - 1, LIGHT);
                }
                self.label(
                    left + 31,
                    top + 27,
                    23.,
                    if sel { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    w - 126,
                );
                self.label(
                    left + w - 91,
                    top + 27,
                    19.,
                    if matches!(e.detail.as_str(), "NEW" | "Thanks") {
                        0xe4f451
                    } else {
                        PALE
                    },
                    true,
                    &e.detail,
                    86,
                );
            }
            self.panel(902, 608, 358, 101);
            self.center(912, 635, 241, 22., AQUA, &list.heading);
            self.center(
                1153,
                635,
                94,
                20.,
                LIGHT,
                &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
            );
            for (x, y, w, key, label) in crate::journal::buttons(game.view.shortcuts) {
                match key {
                    Pad::L => {
                        self.center(x, y, 70, 21., AQUA, &self.binding(key));
                        self.center(x + 70, y, 165, 22., LIGHT, label);
                    }
                    Pad::R => self.center(x + w - 70, y, 70, 21., AQUA, &self.binding(key)),
                    _ => self.hint(x, y, w, key, label, game.view.ready),
                }
            }
            return;
        }
        if !list.secondary.is_empty() {
            let top = (y + list.entries.len() as i32 * h + 32).min(424);
            let x = if list.entries.len() <= 6 { x } else { 49 };
            self.panel(x - 14, top, w + 28, 181);
            self.label(x + 13, top + 36, 26., AQUA, true, "Inheriting", 338);
            for (i, skill) in list.secondary.iter().enumerate() {
                self.label(
                    x + 19 + 265 * (i / 4) as i32,
                    top + 71 + 30 * (i % 4) as i32,
                    23.,
                    LIGHT,
                    true,
                    skill,
                    250,
                );
            }
        }
        let search = crate::fusion::search_page(list.mode);
        if search {
            // Keep Mido and the live result count in the lower dialogue box visible.
            if list.mode == crate::fusion::SEARCH {
                self.panel(26, 445, 461, 67);
                self.hint(41, 486, 175, Pad::X, "Reset", list.ready);
                self.hint(225, 486, 243, Pad::Y, "Run search", list.ready);
            }
            self.floating_help(840, 343, 414, &list.help);
            self.panel(840, 445, 414, 67);
            self.hint(855, 486, 185, Pad::B, "Back", list.ready);
            self.hint(1040, 486, 196, Pad::A, "OK", list.ready);
        }
        self.panel(
            x - 14,
            y - 65,
            w + 28,
            list.entries.len().clamp(1, 12) as i32 * h + 79,
        );
        self.label(
            x + 12,
            y - 24,
            if search { 29. } else { 34. },
            AQUA,
            true,
            &list.heading,
            w - 180,
        );
        self.center(
            x + w - 165,
            y - 24,
            149,
            25.,
            PALE,
            &format!(
                "{} / {}",
                if list.total > 0 {
                    list.start + u16::from(list.row) + 1
                } else {
                    0
                },
                list.total
            ),
        );
        self.list_frame(x, y, w, h, list, true);
        for (i, e) in list.entries.iter().enumerate() {
            let top = y + h * i as i32;
            let mid = top + h / 2;
            let selected = i == list.row as usize;
            if hover == Some(i as u8) {
                self.rect(x + w - 5, top + 2, 3, h - 4, LIGHT);
            }
            if list.mode == crate::fusion::SEARCH {
                self.condition_row((x, top, w, h), e, selected);
                continue;
            }
            if let Some(info) = list.skills.get(i) {
                self.skill_strip((x, mid, w, h), e, info, selected);
                continue;
            }
            let mut left = x + if selected { -7 } else { 9 };
            if let Some(icon) = e.icon {
                let size = if selected { 31 } else { 26 };
                self.affinity_icon(icon, left, mid - size / 2, size, 0, selected);
                left += size + 11;
            }
            let suffix = if e.detail.is_empty() {
                0
            } else if search {
                148
            } else {
                189
            };
            self.label(
                left,
                mid + 9,
                if selected { 30. } else { 26. },
                if selected { AQUA } else { LIGHT },
                true,
                &e.name,
                x + w - left - suffix - 13,
            );
            if suffix > 0 {
                let color = match e.detail.as_str() {
                    "Bought" if list.mode == crate::camp::APP => AQUA,
                    s if list.mode == crate::camp::APP && s.starts_with("NEW") => 0xf2fd78,
                    _ => PALE,
                };
                self.label(
                    x + w - suffix,
                    mid + 9,
                    24.,
                    color,
                    true,
                    &e.detail,
                    suffix - 8,
                );
            }
        }
        if list.entries.is_empty() {
            self.center(x, y + 72, w, 28., MUTED, "No Data");
        }
        if !search {
            if crate::inventory::gear_page(list.mode) || list.mode == 106 {
                self.panel(26, 646, 785, 70);
                for (i, line) in list.help.iter().take(2).enumerate() {
                    self.label(45, 674 + 27 * i as i32, 23., LIGHT, false, line, 747);
                }
            } else {
                self.help(&list.help);
            }
            self.camp_keys(game.view);
            self.footer(true, game.view.ready)
        }
    }
    pub(super) fn floating_help(&mut self, x: i32, y: i32, w: i32, lines: &[String]) {
        if !lines.is_empty() {
            self.panel(x, y, w, 79);
            for (i, line) in lines.iter().take(2).enumerate() {
                self.label(
                    x + 18,
                    y + 31 + i as i32 * 29,
                    23.,
                    LIGHT,
                    false,
                    line,
                    w - 36,
                );
            }
        }
    }
    pub(super) fn help(&mut self, lines: &[String]) {
        if !lines.is_empty() {
            self.panel(27, 619, 782, 81);
            for (i, line) in lines.iter().take(2).enumerate() {
                self.label(49, 650 + 31 * i as i32, 24., LIGHT, false, line, 736);
            }
        }
    }
}
