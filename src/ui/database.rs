use super::*;
use crate::status::{DEMON, EQUIPMENT, ORDER};
use crate::{database::*, inventory::List};
use zakuro_core::services::hid::PadState as Pad;
// Opening a guest reader changes its unread flag. Preview only the first
// section from the same layered RomFS as the game, without dispatching A.
use std::collections::HashMap;
pub(super) struct Previews(HashMap<(u8, u16), Vec<Paragraph>>);
impl Previews {
    pub fn new(title: &zakuro_fs::Title, codec: &zakuro_core::memory::TextCodec) -> Self {
        let mut text = HashMap::new();
        for (mode, path) in [
            (NOTES, "event/HunterDataBase/HunterDataBase.mbm"),
            (INBOX, "event/PartnerTopic/PartnerTopic.mbm"),
            (crate::camp::PARTNER, "camp/partnerDescriptionMsg.mbm"),
            (TUTORIAL, "event/HowTo/HowTo.mbm"),
        ] {
            let Some(src) = super::assets::read(title, path) else {
                continue;
            };
            let Ok((start, end)) = crate::mods::message_directory(&src) else {
                continue;
            };
            for record in src[start..end].chunks_exact(16) {
                let id = crate::game::word(record, 0);
                let size = crate::game::word(record, 4) as usize;
                let indexed = matches!(mode, NOTES | TUTORIAL);
                if size == 0 || indexed && id % 10 != 0 {
                    continue;
                }
                let offset = crate::game::word(record, 8) as usize;
                let Ok(key) = u16::try_from(if indexed { id / 10 } else { id }) else {
                    continue;
                };
                let message = preview_text(&src[offset..offset + size], codec);
                if !message.is_empty() {
                    text.insert((mode, key), message);
                }
            }
        }
        Self(text)
    }
}
#[derive(Default)]
struct Paragraph {
    heading: bool,
    body: String,
}

// Drop hard wraps meant for the 3DS text area. Preserve blank lines,
// section headings and player-name substitutions.
fn preview_text(src: &[u8], codec: &zakuro_core::memory::TextCodec) -> Vec<Paragraph> {
    let mut result = Vec::new();
    let mut paragraph = Paragraph::default();
    let mut bytes = Vec::new();
    let mut words = src.chunks_exact(2);
    let mut heading = false;
    while let Some(w) = words.next() {
        match w {
            [255, 255] => break,
            [248, 1] => {
                let s = crate::data::text(codec, &bytes);
                if s.is_empty() || heading || paragraph.heading {
                    if !paragraph.body.is_empty() {
                        result.push(std::mem::take(&mut paragraph));
                    }
                } else if paragraph.body.ends_with(|c: char| c.is_ascii())
                    && !paragraph.body.ends_with('-')
                {
                    paragraph.body.push(' ');
                }
                paragraph.heading = heading;
                paragraph.body.push_str(&s);
                bytes.clear();
                heading = false;
            }
            [248, 4] => {
                if let Some(c) = words.next() {
                    heading |= bytes.is_empty() && c[0] != 0;
                }
            }
            [248, 67] => {
                words.next();
                bytes.extend_from_slice(b"<pc 0>");
            }
            _ => bytes.extend_from_slice(w),
        }
    }
    if !bytes.is_empty() {
        if !paragraph.body.is_empty() {
            paragraph.body.push(' ');
        }
        paragraph.body.push_str(&crate::data::text(codec, &bytes));
    }
    if !paragraph.body.is_empty() {
        result.push(paragraph);
    }
    result
}
#[test]
fn previews_keep_section_breaks_and_player_variables() {
    let msg = [
        248, 4, 1, 0, 0x82, 0x60, 248, 1, 0x82, 0x61, 248, 1, 0x82, 0x62, 248, 1, 248, 1, 248, 67,
        0, 0, 255, 255,
    ];
    let parts = preview_text(&msg, &zakuro_core::memory::TextCodec::ShiftJis);
    assert_eq!(parts.len(), 3);
    assert!(parts[0].heading);
    assert_eq!(parts[0].body, "A");
    assert!(!parts[1].heading);
    assert_eq!(parts[1].body, "B C");
    assert_eq!(parts[2].body, "<pc 0>");
}
impl Ui {
    pub(super) fn partner_bio(&mut self, key: u16) {
        use crate::controls::{PARTNER_LEFT as X, PARTNER_WIDTH as W};
        let Some(text) = self.previews.0.get(&(crate::camp::PARTNER, key)) else {
            return;
        };
        let paragraphs: Vec<_> = text
            .iter()
            .flat_map(|p| {
                p.body
                    .split_inclusive(['.', '。', '！', '!'])
                    .map(str::to_owned)
            })
            .collect();
        let mut px = 29.;
        let lines = loop {
            let lines = self.wrap(&paragraphs, px, true, W - 32, 5);
            if lines.len() <= 3 || px <= 22. {
                break lines;
            }
            px -= 1.;
        };
        let height = if lines.len() > 3 { 26 } else { 36 };
        let top = 212 - (lines.len() as i32 - 1) * height / 2;
        self.strip(X, 148, W, 126);
        for (i, s) in lines.iter().enumerate() {
            self.label(
                X + 16,
                top + 8 + i as i32 * height,
                px,
                LIGHT,
                true,
                s,
                W - 32,
            );
        }
    }
    pub(super) fn has_partner_bio(&self, key: u16) -> bool {
        self.previews.0.contains_key(&(crate::camp::PARTNER, key))
    }
    fn preview(&mut self, game: &Game, list: &List) {
        let Some(e) = list.entries.get(list.row as usize) else {
            return;
        };
        let Some(body) = self.previews.0.get(&(list.mode, e.id)) else {
            return;
        };
        let player = game.player.as_ref().map_or("", |p| p.name.as_str());
        let body: Vec<_> = body
            .iter()
            .map(|p| (p.heading, p.body.replace("<pc 0>", player)))
            .collect();
        let (x, y, w) = (574, 102, 670);
        self.strip(x, y, w, 522);
        self.metal_row(x + 2, y + 2, w - 4, 48);
        self.figures(x + 20, y + 34, 27., AQUA, &e.name, w - 40);
        self.rect(x, y + 50, w, 2, 0x68becc);
        let mut at = y + 90;
        for (heading, text) in body {
            if heading && at > y + 90 {
                at += 6;
            }
            for part in self.wrap(&[text], 27., heading, w - 48, 14) {
                if at > y + 498 {
                    self.center(x + w - 62, y + 514, 50, 24., AQUA, "...");
                    return;
                }
                if heading {
                    self.rect(x + 13, at - 24, 3, 25, AQUA);
                }
                self.label(
                    x + 24,
                    at,
                    27.,
                    if heading { AQUA } else { LIGHT },
                    heading,
                    &part,
                    w - 48,
                );
                at += 35;
            }
            if !heading {
                at += 10;
            }
        }
    }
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
        if matches!(view.mode, NOTES | INBOX | TUTORIAL) {
            self.preview(game, list);
        }
        if view.mode == LOG {
            self.strip(x - 14, y - 58, w + 46, h * list.entries.len() as i32 + 72);
            self.label(x + 5, y - 21, 29., AQUA, true, &list.heading, w - 180);
            self.center(
                x + w - 153,
                y - 21,
                145,
                22.,
                LIGHT,
                &format!(
                    "{}–{} / {}",
                    list.start + 1,
                    list.start + list.entries.len() as u16,
                    list.total
                ),
            );
            self.list_frame(x, y, w, h, list, false);
            for (i, e) in list.entries.iter().enumerate() {
                let top = y + i as i32 * h;
                self.label(x + 17, top + 47, 25., LIGHT, true, &e.name, w - 213);
                let wide = self.measure(&e.detail, Self::type_size(30.), true).ceil() as i32;
                self.figures(
                    x + w - 16 - wide.min(176),
                    top + 49,
                    30.,
                    AQUA,
                    &e.detail,
                    176,
                );
            }
        } else if view.mode == crate::fusion::RECOMMENDED {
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
            self.strip(PARTNER_LEFT, y - 10, PARTNER_WIDTH, height + 20);
            self.list_frame(x, y, w, h, list, true);
            for (i, (e, s)) in list.entries.iter().zip(&list.skills).enumerate() {
                let top = y + i as i32 * h;
                self.skill_strip((x, top + h / 2, w, h), e, s, i == list.row as usize);
                if hover == Some(i as u8) {
                    self.rect(x + w - 4, top, 3, h - 2, LIGHT);
                }
            }
            let footer = y + height + 10;
            self.strip(PARTNER_LEFT, footer, PARTNER_WIDTH, 126);
            self.learnable(x, footer, w, &list.learnable);
            for (i, line) in self
                .wrap(&list.help, 25., true, w - 14, 3)
                .iter()
                .enumerate()
            {
                self.label(
                    x + 7,
                    footer + 62 + 27 * i as i32,
                    25.,
                    LIGHT,
                    true,
                    line,
                    w - 14,
                );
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
            let indicator = format!("{} / {}", first + list.row as u16, list.total);
            let nw = if view.demon_data && biography(view.mode) {
                66
            } else {
                92
            };
            self.center(x + w - nw - 3, y - 21, nw, 20., PALE, &indicator);
            let selectable = !biography(view.mode);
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
                if hover == Some(i as u8) && !biography(view.mode) {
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
                    self.sheet_help(&list.help, w + 30)
                } else {
                    self.floating_help(x - 15, top, w + 30, &list.help);
                }
            } else if matches!(view.mode, ANALYZE | EQUIPMENT) {
                if view.swap_sheet {
                    self.sheet_help(&list.help, w + 30);
                } else {
                    self.floating_help(603, y + height + 19, 406, &list.help);
                }
            }
        }
        let actions = crate::database::actions(view.mode);
        let (left, top) = action_origin(view);
        if (matches!(
            view.mode,
            NOTES | INBOX | TUTORIAL | LOG | READING | ILLUSTRATED
        ) || view.swap_sheet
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
