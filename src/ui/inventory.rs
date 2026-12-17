use super::*;
use zakuro_core::services::hid::PadState as Pad;
impl Ui {
    fn market(&mut self, game: &Game, list: &crate::inventory::List, hover: Option<u8>) {
        use crate::shop;
        let dx = shop::shift(list.mode);
        let bar = shop::bar_top(list.mode);
        if let Some((n, max)) = list.quantity {
            self.panel(462 + dx, bar, 389, 70);
            let key = if list.confirming { MUTED } else { LIGHT };
            self.keycap(477 + dx, bar + 16, 51, 38, "−", key);
            self.center(
                540 + dx,
                bar + 44,
                234,
                29.,
                LIGHT,
                &format!("×{n}  /  {max}"),
            );
            self.keycap(785 + dx, bar + 16, 51, 38, "+", key);
        }
        if game.view.shop_current {
            self.current_gear_bar(
                list,
                game.view.ready && game.view.count > 0 && list.quantity.is_none(),
            );
        } else {
            self.market_rows(list, hover, true);
        }
        if shop::browsing(list.mode) {
            for (x, y, w, key, label) in crate::actions::shop_keys(game.view) {
                self.hint(x, y + 30, w - 2, key, label, game.view.ready);
            }
        }
        if shop::fitting(list.mode) {
            self.panel(23, 652, 810, 66);
            self.label(43, 694, 23., LIGHT, false, &list.help.join("  "), 763);
        } else if shop::stock(list.mode) {
            let (left, _, width, _) = crate::controls::MARKET_STOCK;
            self.market_help(list, left, width);
        } else {
            self.floating_help(46, 359, 538, &list.help);
        }
        if game.view.shortcuts & crate::actions::NEXT != 0 {
            self.command_strip(None, crate::i18n::NEXT, true);
        } else {
            self.footer();
        }
    }

    fn market_help(&mut self, list: &crate::inventory::List, left: i32, width: i32) {
        let (_, t, _, h) = crate::controls::MARKET_STOCK;
        let bottom = t + h * list.entries.len().max(1) as i32 + 15;
        self.strip_help(left - 12, bottom, width + 24, &list.help);
    }
    fn current_gear_bar(&mut self, list: &crate::inventory::List, browsing: bool) {
        use crate::controls::{CURRENT_ARROW, CURRENT_BAR};
        let i = list.row as usize;
        let Some(e) = list.entries.get(i) else { return };
        let (x, y, w, h) = CURRENT_BAR;
        let inner = x + CURRENT_ARROW;
        let right = x + w - CURRENT_ARROW;
        self.focus_bar(x, y, w, h, true);
        if browsing && list.total > 1 {
            for (left, src) in [(x, [32, 13, 11, 6]), (right, [32, 20, 11, 7])] {
                self.metal_row(left + 5, y + 5, CURRENT_ARROW - 10, h - 10);
                self.art("list", src, [left + 8, y + 42, 23, 14], LIGHT, 1.);
            }
        }
        if let Some(icon) = e.icon {
            self.affinity_icon(icon, inner + 4, y + 8, 24, 0, true);
        }
        self.label(
            inner + 35,
            y + 29,
            24.,
            AQUA,
            true,
            &e.name,
            right - inner - 39,
        );
        self.center(
            right - 66,
            y + 58,
            64,
            19.,
            PALE,
            &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
        );
        if let Some(fit) = &list.fitting {
            if let Some(&Some(v)) = fit.preview.get(i) {
                let tint = Self::preview_tint(v, fit.value);
                self.label(
                    inner + 4,
                    y + 58,
                    20.,
                    tint,
                    true,
                    &format!("{} {} → {}", fit.stat, fit.value, v),
                    right - inner - 73,
                );
            }
        }
        self.label(
            inner + 4,
            y + 84,
            20.,
            LIGHT,
            true,
            &format!("{}  {}", crate::i18n::PRICE, e.detail),
            right - inner - 8,
        );
    }
    fn preview_tint(v: i32, current: i32) -> u32 {
        match v.cmp(&current) {
            std::cmp::Ordering::Greater => 0x9cef3b,
            std::cmp::Ordering::Less => 0xff6750,
            std::cmp::Ordering::Equal => PALE,
        }
    }
    fn market_rows(&mut self, list: &crate::inventory::List, hover: Option<u8>, focused: bool) {
        use crate::shop;
        let (x, y, w, h) = crate::controls::geometry(crate::game::View {
            page: Page::List,
            mode: list.mode,
            ..Default::default()
        });
        let narrow = shop::fitting(list.mode);
        let header = if narrow { 71 } else { 53 };
        let rows = h * list.entries.len().max(1) as i32;
        if shop::stock(list.mode) {
            self.strip(x - 12, y - header, w + 24, rows + header + 15);
        } else {
            self.panel(x - 12, y - header, w + 24, rows + header + 15);
        }
        self.label(
            x + 8,
            y - header + 28,
            24.,
            AQUA,
            true,
            &list.heading,
            if shop::stock(list.mode) { 97 } else { w - 73 },
        );
        if !narrow {
            let value = if matches!(list.mode, shop::SELL | shop::SELL_NUMBER) {
                crate::i18n::SALE_VALUE
            } else {
                crate::i18n::PRICE
            };
            self.center(x + w - 171, y - 18, 96, 22., LIGHT, value);
            self.center(x + w - 74, y - 18, 56, 22., LIGHT, crate::i18n::HAVE);
        } else if let Some(fit) = &list.fitting {
            self.center(
                x + w - 101,
                y - 43,
                100,
                20.,
                LIGHT,
                &format!("{} {}", fit.stat, fit.value),
            );
            self.label(x + 8, y - 14, 22., PALE, true, &fit.current, w - 16);
        }
        self.list_frame(x, y, w, h, list, focused);
        for (i, e) in list.entries.iter().enumerate() {
            let top = y + h * i as i32;
            let current = i == list.row as usize;
            let selected = current && focused;
            if current && !focused {
                self.rect(x + 1, top + 1, 3, h - 3, AQUA);
            }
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
                    x + if selected {
                        -8
                    } else if narrow {
                        4
                    } else {
                        7
                    },
                    top + if narrow { 3 } else { (h - side) / 2 },
                    side,
                    0,
                    selected,
                );
            }
            let (value, amount) = e.detail.split_once('×').unwrap_or(("", &e.detail));
            let col = if e.marker == crate::inventory::Marker::Unavailable {
                MUTED
            } else if current {
                AQUA
            } else {
                LIGHT
            };
            if narrow {
                self.label(
                    x + 30,
                    top + 20,
                    if selected { 25. } else { 22. },
                    col,
                    true,
                    &e.name,
                    w - 35,
                );
                if let Some(fit) = &list.fitting {
                    if let Some(&Some(v)) = fit.preview.get(i) {
                        let tint = Self::preview_tint(v, fit.value);
                        self.center(x + 3, top + 43, 58, 21., tint, &v.to_string());
                    }
                }
                self.center(x + 60, top + 43, 88, 21., LIGHT, value.trim());
                self.center(
                    x + w - 62,
                    top + 43,
                    60,
                    20.,
                    PALE,
                    &format!("×{}", amount.trim()),
                );
            } else {
                self.label(
                    x + if selected { 33 } else { 43 },
                    top + 27,
                    if selected { 29. } else { 25. },
                    col,
                    true,
                    &e.name,
                    w - 218,
                );
                self.center(x + w - 171, top + 26, 96, 24., LIGHT, value.trim());
                self.center(x + w - 74, top + 26, 56, 24., PALE, amount.trim());
            }
        }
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
            self.panel(left - 15, top - 65, width + 30, 7 * step + 80);
            self.label(
                left + 12,
                top - 24,
                34.,
                AQUA,
                true,
                crate::i18n::EQUIPMENT,
                width - 24,
            );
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
                    left + 327,
                    y + 33,
                    26.,
                    if selected { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    width - 343,
                );
            }
            true
        } else if matches!(c.group, 8 | 10 | 11) {
            let (x, t, w) = crate::controls::CATHEDRAL;
            if !c.pairs.is_empty() {
                self.recommendations(c, x, t - 26 - 76 * c.pairs.len() as i32, w, None, None);
            }
            true
        } else {
            false
        }
    }

    fn district(
        &mut self,
        view: crate::game::View,
        list: &crate::inventory::List,
        hover: Option<u8>,
    ) {
        let (x, y, w, h) = crate::controls::geometry(view);
        let row = usize::from(list.row);
        let Some(place) = list.entries.get(row) else {
            return;
        };
        let height = list.entries.len() as i32 * h;
        let left = x - 11;
        let width = w + 22;
        self.panel(left, y - 12, width, height + 26);
        if self.art.places.get(&place.id).is_some_and(Option::is_some) {
            self.rect(x + 19, 22, 330, 198, 0x050914);
            self.outline(x + 20, 23, 328, 196, 2, 0xa9d6e2);
            if let Some(Some(img)) = self.art.places.get(&place.id) {
                // Blend directly from the current preview. Reusing a
                // composited image would bake in the opening opacity.
                let dest = [x + 23, 26, 322, 190];
                let opacity = 0.33 + self.motion.slide() * 0.67;
                if !self
                    .cache
                    .scaled
                    .paint(&mut self.canvas, img, None, dest, opacity, None)
                {
                    Self::blit(&mut self.canvas, img.as_ref(), dest, opacity);
                }
            }
        }
        self.list_frame(x, y, w, h, list, true);
        for (i, e) in list.entries.iter().enumerate() {
            let mid = y + i as i32 * h + h / 2;
            let selected = i == row;
            let offset = if selected { -7 } else { 10 };
            let size = (h - if selected { 9 } else { 15 }).min(35);
            let glyph = match (e.icon, e.id) {
                (Some(1), 14) => Some((0, 0, true)),
                (Some(1 | 2), _) => Some((1, 0, true)),
                (Some(3), _) => Some((0, 1, false)),
                (Some(4), _) => Some((1, 1, false)),
                (Some(5 | 9), _) => Some((2, 3, false)),
                (Some(7), 0) => Some((3, 3, false)),
                (Some(7), 11) => Some((3, 0, true)),
                _ => None,
            };
            if let Some((a, b, blue)) = glyph {
                self.art(
                    "map",
                    [a * 15, b * 15, 14, 14],
                    [x + offset, mid - size / 2, size, size],
                    if blue { 0x10bfff } else { 0xffdf24 },
                    1.,
                );
            }
            if hover == Some(i as u8) {
                self.rect(x + w - 8, mid - h / 2 + 4, 4, h - 8, AQUA);
            }
            let l = x + offset + size + 9;
            self.label(
                l,
                mid + 9,
                if selected { 30. } else { 25. },
                if selected { AQUA } else { LIGHT },
                true,
                &e.name,
                x + w - l - 14,
            );
        }
        let top = y + height + 18;
        self.panel(left - 62, top, width + 62, 94);
        for (n, line) in self
            .wrap(&list.help, 22., false, width + 30, 3)
            .iter()
            .enumerate()
        {
            self.label(
                left - 46,
                top + 28 + n as i32 * 27,
                22.,
                LIGHT,
                false,
                line,
                width + 30,
            );
        }
        for (l, width, key, label) in crate::controls::district_keys(view) {
            self.hint(l, 685, width, key, label, view.ready);
        }
    }

    pub(super) fn inventory(&mut self, game: &Game, hover: Option<u8>) {
        let Some(list) = &game.list else {
            return;
        };
        if let Some(key) = list.partner_bio {
            self.partner_bio(key);
        }
        if crate::database::is_page(list.mode) {
            self.database(game, list, hover);
            return;
        }
        let (x, y, w, h) = crate::controls::geometry(game.view);
        if let Some(stock) = game.sort_stock.as_ref().filter(|_| game.view.sorting_stock) {
            self.market_rows(stock, None, false);
            let (left, _, width, _) = crate::controls::MARKET_STOCK;
            self.market_help(stock, left, width);
        }
        if list.mode == crate::fusion::QUESTIONS {
            self.strip(x - 14, y - 55, w + 44, 68 + h * list.entries.len() as i32);
            self.label(x + 8, y - 18, 27., AQUA, true, &list.heading, w - 138);
            self.center(
                x + w - 126,
                y - 18,
                126,
                23.,
                LIGHT,
                &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
            );
            self.list_frame(x, y, w, h, list, true);
            for (i, e) in list.entries.iter().enumerate() {
                let on = i == usize::from(list.row);
                self.figures(
                    x + 12,
                    y + i as i32 * h + 29,
                    if on { 26. } else { 23. },
                    if on || hover == Some(i as u8) {
                        AQUA
                    } else {
                        LIGHT
                    },
                    &e.name,
                    w - 22,
                );
            }
            return;
        }
        if list.mode == crate::camp::PARTNER {
            // The guest retires the question several refreshes before
            // the biography moves up and the roster can accept input.
            if game.choices.is_some() || !list.ready {
                return;
            }
            use crate::controls::{PARTNER_HELP, PARTNER_KEYS, PARTNER_WIDTH};
            let cols = i32::from(crate::controls::partner_cols(game.view.count));
            let rows = (list.entries.len() as i32 + cols - 1) / cols;
            self.strip(x, y - 5, PARTNER_WIDTH, h * rows + 9);
            for (i, e) in list.entries.iter().enumerate() {
                let left = x + i as i32 % cols * w;
                let top = y + i as i32 / cols * h;
                let on = i == usize::from(list.row);
                if on {
                    self.cursor(left, top, w - 3, h - 3);
                } else {
                    self.metal_row(left, top, w - 3, h - 3);
                }
                if hover == Some(i as u8) {
                    self.rect(left, top + 3, 3, h - 9, AQUA);
                }
                let dense = h < 70;
                let size = if dense { 56 } else { 81 };
                self.partner_icon(e.id, [left + 4, top + 4, size, h - 10], true);
                let text = left + size + 7;
                let span = w - size - 13;
                let line = if dense { 17 } else { 24 };
                let base = top + h - 9;
                self.draw_line(
                    text,
                    base - 2 * line,
                    Self::type_size(if dense { 20. } else { 26. }),
                    if on { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    span,
                    false,
                );
                let (level, hp) = e.detail.split_once("   ").unwrap_or((&e.detail, ""));
                self.label(
                    text,
                    base - line,
                    if dense { 16. } else { 19. },
                    PALE,
                    true,
                    level,
                    span,
                );
                self.figures(
                    text,
                    base,
                    Self::type_size(if dense { 16. } else { 19. }),
                    LIGHT,
                    hp,
                    span,
                );
                if list.main_partner == Some(i as u8) {
                    let height = if dense { 14 } else { 20 };
                    self.brush(left + 4, top + h - height - 5, size + 2, height, 0x136792);
                    self.center(
                        left + 4,
                        base,
                        size + 2,
                        if dense { 13. } else { 17. },
                        LIGHT,
                        crate::i18n::MAIN,
                    );
                }
            }
            let help_top = y + h * rows + 4;
            if self.motion.inspecting() {
                self.strip(x, PARTNER_HELP, PARTNER_WIDTH, 74);
                for (left, width, key, label) in PARTNER_KEYS {
                    self.hint(
                        left,
                        PARTNER_HELP + 46,
                        width,
                        key,
                        label,
                        key != Pad::A || game.can_confirm(),
                    );
                }
            } else {
                self.hints.hidden.push([x, PARTNER_HELP, PARTNER_WIDTH, 74]);
                self.strip(x, help_top, PARTNER_WIDTH, 95);
                for (i, line) in self
                    .wrap(&list.help, 28., true, PARTNER_WIDTH - 34, 3)
                    .iter()
                    .enumerate()
                {
                    self.label(
                        x + 16,
                        help_top + 29 + i as i32 * 30,
                        28.,
                        LIGHT,
                        true,
                        line,
                        PARTNER_WIDTH - 34,
                    );
                }
            }
            return;
        }
        if list.mode == crate::inventory::MIKADO {
            if game.choices.is_none() {
                self.district(game.view, list, hover);
            }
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
                    t + h / 2 + 8,
                    if selected { 29. } else { 25. },
                    if selected { AQUA } else { LIGHT },
                    true,
                    &e.name,
                    w - 54,
                );
            }
            self.floating_help(x - 10, y + height + 22, w + 20, &list.help);
            let back = if list.heading == crate::i18n::DESTINATION {
                crate::i18n::BACK
            } else {
                crate::i18n::EXIT
            };
            self.command_strip(Some(back), crate::i18n::OK, list.ready);
            return;
        }
        if (crate::shop::APPRAISE..=139).contains(&list.mode) {
            self.market(game, list, hover);
            return;
        }
        if list.mode == crate::results::REPLACE {
            let (x, y, w, h) = crate::controls::geometry(crate::game::View {
                choice: None,
                ..game.view
            });
            let bottom = y + h * list.entries.len() as i32;
            self.panel(x - 12, y - 56, w + 24, bottom - y + 66);
            self.label(x + 9, y - 20, 27., AQUA, true, &list.heading, w - 16);
            for (i, e) in list.entries.iter().enumerate() {
                let top = y + i as i32 * h;
                let new = i + 1 == list.entries.len() && !list.secondary.is_empty();
                let active = (list.ready || list.confirming || game.choices.is_some())
                    && list.row as usize == i;
                if active {
                    self.focus_bar(x, top, w, h - 1, false)
                } else {
                    self.metal_row(x, top, w, h - 1)
                }
                if hover == Some(i as u8) {
                    self.rect(x + w - 5, top, 4, h - 2, LIGHT)
                }
                let inset = if new { 64 } else { 0 } + if active { 16 } else { 0 };
                if new {
                    self.center(x + 3, top + 27, 58, 20., AQUA, crate::i18n::NEW_LABEL);
                }
                self.skill_strip(
                    (x + inset, top + h / 2, w - inset, h),
                    e,
                    &list.skills[i],
                    active,
                );
            }
            let mut top = bottom + 12;
            if !list.learnable.is_empty() {
                self.panel(x - 12, top, w + 24, 48);
                self.learnable(x, top, w, &list.learnable);
                top += 50;
            }
            self.floating_help(x - 12, top, w + 24, &list.help);
            self.skill_keys(game.view);
            return;
        }
        if list.mode == crate::fusion::CEREMONY {
            self.fusion_ceremony(list);
            return;
        }
        if matches!(
            list.mode,
            108 | crate::fusion::COMPACT | crate::fusion::RECIPE
        ) {
            self.fusion_results(game, list, hover);
            return;
        }
        if list.mode == crate::journal::MODE {
            // The acceptance question paints across the full screen before
            // the guest publishes Yes/No. Leave its first line unobstructed.
            if !list.ready {
                return;
            }
            let height = h * list.entries.len() as i32;
            self.panel(x - 14, y - 50, w + 34, height + 62);
            self.scroll_rail(
                x + w + 4,
                y,
                height,
                list.start as usize,
                list.entries.len(),
                list.total as usize,
            );
            for (i, e) in list.entries.iter().enumerate() {
                let left = x;
                let top = y + h * i as i32;
                let sel = i == list.row as usize;
                if sel {
                    self.cursor(left, top, w - 2, h - 1);
                } else {
                    self.metal_row(left, top, w - 2, h - 1);
                }
                if hover == Some(i as u8) {
                    self.rect(left + w - 4, top, 3, h - 1, LIGHT);
                }
                use crate::inventory::Marker;
                let mut title = left + 39;
                let top = top + (h - 41) / 2;
                let tag = match e.marker {
                    Marker::Fresh => Some((crate::i18n::NEW, 0xf4ff36)),
                    Marker::Thanks => Some((crate::i18n::THANKS, 0xffaf32)),
                    _ => None,
                };
                if let Some((label, color)) = tag {
                    let width = (self.pixels(label, 20.) + 10).clamp(58, 82);
                    self.rect(title, top + 6, width, 27, 0x161707);
                    self.outline(title, top + 6, width, 27, 2, color);
                    self.center(title + 3, top + 27, width - 6, 20., color, label);
                    title += width + 7;
                }
                let right = left + w - 9;
                let end = if e.detail.is_empty() {
                    right
                } else {
                    let color = if e.detail == crate::i18n::DONE {
                        0xffee55
                    } else {
                        AQUA
                    };
                    self.rect(right - 84, top + 6, 84, 27, 0x030910);
                    self.center(right - 81, top + 27, 78, 20., color, &e.detail);
                    right - 90
                };
                let color = if sel { AQUA } else { LIGHT };
                let width = end - title;
                if self.pixels(&e.name, 23.) > width {
                    let lines = self.wrap(std::slice::from_ref(&e.name), 20., true, width, 2);
                    for (line, s) in lines.iter().enumerate() {
                        let y = if lines.len() == 1 {
                            top + 28
                        } else {
                            top + 15 + line as i32 * 24
                        };
                        self.draw_line(
                            title,
                            y,
                            Self::type_size(20.),
                            color,
                            true,
                            s,
                            width,
                            false,
                        );
                    }
                } else {
                    self.draw_line(
                        title,
                        top + 29,
                        Self::type_size(25.),
                        color,
                        true,
                        &e.name,
                        width,
                        false,
                    );
                }
            }
            self.label(x + 4, y - 16, 28., AQUA, true, &list.heading, w - 100);
            self.center(
                x + w - 96,
                y - 16,
                96,
                21.,
                LIGHT,
                &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
            );
            for (x, y, w, key, label) in crate::journal::buttons(game.view.shortcuts) {
                if !self.motion.inspecting() {
                    self.hints.hidden.push([x, y - 30, w, 42]);
                    continue;
                }
                if matches!(key, Pad::L | Pad::R) {
                    let name = self.binding(key);
                    let width = (self.pixels(&name, 21.) + 14).clamp(31, 47);
                    let left = if key == Pad::L {
                        x + 5
                    } else {
                        x + w - width - 5
                    };
                    let ink = if game.view.ready { 0xffffff } else { 0x828791 };
                    self.keycap(left, y - 25, width, 32, &name, ink);
                    if key == Pad::L {
                        self.center(x + 57, y, 101, 21., LIGHT, label);
                    }
                } else {
                    self.hint(x, y, w, key, label, game.view.ready);
                }
            }
            return;
        }
        if let Some(other) = &list.other_skills {
            self.inheritance(game, list, other, hover);
            return;
        }
        if list.mode == 2 {
            self.strip(x - 14, 278, w + 28, 70 + h * list.entries.len() as i32 + 14);
            if !self.motion.inspecting() {
                self.label(x, 317, 25., AQUA, true, &list.heading, 133);
                self.center(
                    x + 132,
                    317,
                    103,
                    22.,
                    LIGHT,
                    &format!("{} / {}", list.start + u16::from(list.row) + 1, list.total),
                );
                self.rect(x + 237, 289, 1, 40, RULE);
                let lines = self.wrap(&list.help, 22., false, w - 261, 2);
                for (i, line) in lines.iter().enumerate() {
                    self.label(
                        x + 251,
                        304 + 25 * i as i32 + if lines.len() == 1 { 12 } else { 0 },
                        22.,
                        LIGHT,
                        false,
                        line,
                        w - 261,
                    );
                }
            }
            self.list_frame(x, y, w, h, list, true);
            for (i, e) in list.entries.iter().enumerate() {
                let top = y + i as i32 * h;
                self.skill_strip(
                    (x, top + h / 2, w, h),
                    e,
                    list.skills.get(i).unwrap_or(&Default::default()),
                    i == usize::from(list.row),
                );
                if hover == Some(i as u8) {
                    self.rect(x + w - 5, top + 3, 3, h - 6, LIGHT);
                }
            }
            self.camp_keys(game.view);
            self.footer();
            return;
        }
        let search = crate::fusion::search_page(list.mode);
        if search {
            // Keep Mido and the live result count in the lower dialogue box visible.
            if list.mode == crate::fusion::SEARCH && self.motion.inspecting() {
                self.hint(41, 486, 175, Pad::X, crate::i18n::RESET, list.ready);
                self.hint(225, 486, 243, Pad::Y, crate::i18n::RUN_SEARCH, list.ready);
            } else {
                self.hints.hidden.push([30, 449, 453, 60]);
                self.strip_help(
                    x - 14,
                    y + list.entries.len() as i32 * h + 14,
                    w + 28,
                    &list.help,
                );
            }
            self.hints.hidden.push([838, 449, 412, 60]);
        }
        let height = list.entries.len().clamp(1, 12) as i32 * h + 79;
        if game.view.sorting_stock {
            self.strip(x - 14, y - 65, w + 28, height);
        } else {
            self.panel(x - 14, y - 65, w + 28, height);
        }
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
            if list.mode == crate::camp::APP {
                use crate::inventory::Marker;
                let (fresh, affordable) = match e.marker {
                    Marker::App { fresh, affordable } => (fresh, affordable),
                    _ => (false, true),
                };
                if fresh {
                    self.rect(left, mid - 13, 68, 26, 0x161707);
                    self.outline(left, mid - 13, 68, 26, 2, 0xe7fb27);
                    self.center(left + 3, mid + 7, 62, 21., 0xf4ff36, crate::i18n::NEW);
                    left += 76;
                }
                let name = if !affordable {
                    MUTED
                } else if selected || e.marker == Marker::Purchased {
                    AQUA
                } else {
                    LIGHT
                };
                self.label(
                    left,
                    mid + 9,
                    if selected { 30. } else { 26. },
                    name,
                    true,
                    &e.name,
                    x + w - left - 138,
                );
                let price = x + w - 125;
                self.rect(
                    price,
                    mid - 14,
                    112,
                    28,
                    if e.marker == Marker::Purchased {
                        0x116784
                    } else {
                        0x080b10
                    },
                );
                self.center(
                    price + 3,
                    mid + 8,
                    106,
                    23.,
                    if affordable { LIGHT } else { 0xff6556 },
                    &e.detail,
                );
                continue;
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
                if e.marker == crate::inventory::Marker::Unavailable {
                    MUTED
                } else if selected {
                    AQUA
                } else {
                    LIGHT
                },
                true,
                &e.name,
                x + w - left - suffix - 13,
            );
            if suffix > 0 {
                self.label(
                    x + w - suffix,
                    mid + 9,
                    24.,
                    PALE,
                    true,
                    &e.detail,
                    suffix - 8,
                );
            }
        }
        if list.entries.is_empty() {
            self.center(x, y + 72, w, 28., MUTED, crate::i18n::NO_DATA);
        }
        if list.mode == crate::camp::APP && !list.ready {
            // Purchase text enters before the selector switches to the question.
            return;
        }
        if !search {
            if game.view.demon_data
                || game.view.swap_sheet && list.mode == 106
                || game.view.bag_sort
                || matches!(list.mode, 3 | crate::camp::APP)
            {
                self.strip_help(x - 14, y + height - 56, w + 28, &list.help);
            } else if list.mode == 109 {
                self.floating_help(30, 516, 592, &list.help);
            } else if game.view.sorting_stock {
                self.strip_help(
                    x - 14,
                    y + h * i32::from(game.view.count) + 14,
                    w + 28,
                    &list.help,
                );
            } else if crate::inventory::gear_page(list.mode) || list.mode == 106 {
                self.panel(26, 646, 785, 70);
                for (i, line) in self.wrap(&list.help, 23., false, 747, 2).iter().enumerate() {
                    self.label(45, 674 + 27 * i as i32, 23., LIGHT, false, line, 747);
                }
            } else {
                self.help(&list.help);
            }
            self.camp_keys(game.view);
            if list.mode == crate::camp::APP && self.motion.inspecting() {
                self.command_strip(None, crate::i18n::BUY, game.view.ready);
            } else {
                self.footer();
            }
        }
    }
    pub(super) fn strip_help(&mut self, x: i32, y: i32, w: i32, lines: &[String]) {
        if !lines.is_empty() {
            let wrapped = self.wrap(lines, 23., false, w - 32, 2);
            self.strip(x, y, w, 20 + 29 * wrapped.len() as i32);
            self.rect(x, y, w, 1, 0x63818d);
            for (i, line) in wrapped.iter().enumerate() {
                self.label(
                    x + 16,
                    y + 32 + 29 * i as i32,
                    23.,
                    LIGHT,
                    false,
                    line,
                    w - 32,
                );
            }
        }
    }
    pub(super) fn floating_help(&mut self, x: i32, y: i32, w: i32, lines: &[String]) {
        if !lines.is_empty() {
            self.panel(x, y, w, 79);
            for (i, line) in self.wrap(lines, 23., false, w - 36, 2).iter().enumerate() {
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
            for (i, line) in self.wrap(lines, 24., false, 736, 2).iter().enumerate() {
                self.label(49, 650 + 31 * i as i32, 24., LIGHT, false, line, 736);
            }
        }
    }
}
