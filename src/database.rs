//! Database lists follow the live controllers. Selection indices are relative
//! to the visible window. Reading the static tables in file order would expose
//! locked entries and discard the player's sort order.
use crate::fusion::{BOOK, PREVIOUS, REGISTER};
use crate::{
    battle::{demon_name, demon_record},
    data::{half, table, text},
    game::{word, words},
    inventory::{Entry, List},
    menu::{help, player},
};
use zakuro_core::memory::Memory;
pub const ANALYZE: u8 = 141;
pub const NOTES: u8 = 142;
pub const INBOX: u8 = 143;
pub const LOG: u8 = 144;
pub const TUTORIAL: u8 = 145;
pub const READING: u8 = 146;
pub const ILLUSTRATED: u8 = 147;
pub const PROFILE: u8 = 148;
pub const SKILLS: u8 = 149;
pub const PARTNER_SKILLS: u8 = 155;
pub fn is_page(mode: u8) -> bool {
    (ANALYZE..=crate::status::ORDER).contains(&mode)
        || matches!(
            mode,
            PARTNER_SKILLS | BOOK | REGISTER | PREVIOUS | crate::fusion::RECOMMENDED
        )
        || skill_page(mode)
        || biography(mode)
}
pub fn skill_page(mode: u8) -> bool {
    matches!(
        mode,
        SKILLS
            | DEMON
            | HERO
            | crate::status::QUICK
            | crate::status::VIEW_HERO
            | crate::fusion::combat::SKILLS
            | crate::fusion::PREVIEW
    )
}
pub fn biography(mode: u8) -> bool {
    matches!(mode, PROFILE | crate::fusion::BIO)
}

fn root(m: &Memory, addr: u32) -> Option<u32> {
    m.plain_read32(addr)
        .filter(|p| (0x100000..0x40000000).contains(p))
}
fn window(total: u32, start: u32, row: u32, cap: u32, limit: u32) -> Option<std::ops::Range<u32>> {
    (total <= limit && start < total && row < cap && row < total - start)
        .then(|| start..total.min(start + cap))
}
pub(super) fn grid(mode: u8, heading: &str, total: u32, start: u32, row: u32) -> List {
    List {
        mode,
        heading: heading.into(),
        total: total as u16,
        start: start as u16,
        row: row as u8,
        ready: true,
        ..Default::default()
    }
}
fn reading(heading: &str, illustrated: bool) -> List {
    List {
        mode: if illustrated { ILLUSTRATED } else { READING },
        heading: heading.into(),
        ready: true,
        ..Default::default()
    }
}
fn marked(m: &Memory, addr: u32) -> bool {
    m.plain_read32(addr & !3)
        .is_some_and(|v| v >> (8 * (addr & 3)) & 2 != 0)
}
fn catalog(m: &Memory, tutorial: bool) -> Option<List> {
    let save = root(m, 0x57f69c)?;
    let (root_addr, slot, mode, title) = if tutorial {
        (0x57f240, 70, TUTORIAL, crate::i18n::HOW_TO)
    } else {
        (0x57f244, 69, NOTES, crate::i18n::NOTES)
    };
    let p = root(m, root_addr)?;
    let t = table(m, slot, 0)?;
    let state = m.plain_read32(p + 4)? as u8;
    let (total, scroll, cursor, ids, limit) = if tutorial {
        (0x1a8, 0x1f0, 0x1f4, 0x18, 52)
    } else {
        (0xac, 0xf8, 0xf4, 0x408, 300)
    };
    let total = m.plain_read32(p + total)?;
    let start = m.plain_read32(p + scroll)?;
    let row = m.plain_read32(p + cursor)?;
    let mut list = grid(mode, title, total, start, row);
    for i in window(total, start, row, 10, limit)? {
        let raw = m.plain_read32(p + ids + (i & !1) * 2)?;
        let id = (raw >> (16 * (i & 1))) as u16;

        if u32::from(id) >= t.count {
            return None;
        }
        let at = t.base + t.stride * (id as u32);
        let (mut name, new, image) = if tutorial && t.stride == 68 {
            let r = words::<68>(m, at)?;
            (
                text(&m.text_codec, &r[4..40]),
                marked(m, save + 0x2831c + id as u32),
                false,
            )
        } else if !tutorial && t.stride == 124 {
            let r = words::<124>(m, at)?;
            (
                text(&m.text_codec, &r[16..54]),
                marked(m, save + 0x280c4 + 2 * id as u32),
                half(&r, 6) != 0,
            )
        } else {
            return None;
        };
        if name == "<pc 0>" {
            name = player(m)?.name;
        }
        if i == start + row && (if tutorial { state == 6 } else { state == 7 }) {
            return Some(reading(title, image));
        }
        let detail = match (new, image) {
            (true, true) => crate::i18n::NEW_IMAGE,
            (true, false) => crate::i18n::NEW,
            (false, true) => crate::i18n::IMAGE,
            _ => "",
        };
        list.entries.push(Entry {
            marker: if new {
                crate::inventory::Marker::Fresh
            } else {
                Default::default()
            },
            id,
            name,
            detail: detail.into(),
            icon: None,
        });
    }
    list.ready = state == 3;
    Some(list)
}
// PartnerTopic sender codes take a different order from the party.
// USA v2 0x3f74a8 dispatch, resolved through GuestParamData section 0.
// The two portraits of both Toki and Hallelujah have distinct IDs.
pub fn mail_sender(code: u8) -> Option<u16> {
    [792, 796, 794, 795, 798, 791, 790, 797, 793, 669]
        .get(usize::from(code))
        .copied()
}

fn inbox(m: &Memory) -> Option<List> {
    let p = root(m, 0x57f258)?;
    let t = table(m, 68, 0).filter(|t| t.stride == 52)?;
    let state = m.plain_read32(p + 0x14)?;
    if state == 7 {
        return Some(reading(crate::i18n::INBOX, false));
    }
    let save = root(m, 0x57f69c)?;
    // The grid recentres the cursor as it scrolls. +0x40 is a flag,
    // +0x4c is the number of visible rows, and +0x54 is the message ID.
    let total = m.plain_read32(p + 0x74)?;
    let start = m.plain_read32(p + 0x48)?;
    let row = m.plain_read32(p + 0x44)?;
    let visible = m.plain_read32(p + 0x4c)?;
    let mut list = grid(INBOX, crate::i18n::INBOX, total, start, row);
    for i in window(total, start, row, visible.min(4), 100)? {
        // Halfword zero is reserved. The message number printed on a
        // subject can repeat across routes, so key read state by record ID.
        let n = i + 1;
        let id = (m.plain_read32(p + 0x5e4 + (n & !1) * 2)? >> (16 * (n & 1))) as u16;
        if id >= 100 || u32::from(id) >= t.count {
            return None;
        }
        let r = words::<52>(m, t.base + 52 * u32::from(id))?;
        let sender = match r[3] {
            10 => text(&m.text_codec, &words::<8>(m, 0x52d3e8)?),
            code => mail_sender(code)
                .and_then(|id| demon_name(m, id))
                .unwrap_or_default(),
        };
        let unread = marked(m, save + 0x28060 + u32::from(id));
        list.entries.push(Entry {
            marker: if unread {
                crate::inventory::Marker::Fresh
            } else {
                Default::default()
            },
            id,
            name: format!("No.{:02}  {}", r[2], text(&m.text_codec, &r[4..50])),
            detail: sender,
            icon: Some(r[3]),
        });
    }
    list.ready = state == 3;
    Some(list)
}
fn log(m: &Memory) -> Option<List> {
    let p = root(m, 0x57f278)?;
    let t = table(m, 55, 0).filter(|t| t.stride == 64)?;
    let total = m.plain_read32(p + 0x2f8)?;
    let start = m.plain_read32(p + 0x300)?;
    let mut list = grid(LOG, crate::i18n::PLAY_LOG, total, start, 0);
    for i in window(total, start, 0, 5, 46)? {
        let id = (m.plain_read32(p + 0x688 + (i & !1) * 2)? >> (16 * (i & 1))) as u16;
        if id as u32 >= t.count {
            return None;
        }
        let r = words::<64>(m, t.base + 64 * u32::from(id))?;
        let v = m.plain_read32(p + 0x35c + 4 * id as u32)?;
        let suffix = text(&m.text_codec, &r[55..63]);
        let detail = if r[63] == 1 {
            format!("{}H {}M", v / 3600, v / 60 % 60)
        } else if suffix == "0" {
            v.to_string()
        } else {
            format!("{v} {suffix}")
        };
        list.entries.push(Entry {
            marker: Default::default(),
            id,
            name: text(&m.text_codec, &r[2..55]),
            detail,
            icon: None,
        });
    }
    Some(list)
}
fn rotating_ids(buf: &[u8], selected: u16, row: usize, n: usize) -> Option<Vec<u16>> {
    // The ten visible IDs occupy a rotating cache with five empty
    // slots. The rotation depends on scroll direction, not page number.
    let ids = (0..15)
        .map(|i| half(buf, i * 2))
        .filter(|id| !matches!(*id, 0 | 0xffff))
        .collect::<Vec<_>>();
    let pos = ids.iter().position(|&id| id == selected)?;
    if n > ids.len() || row >= n {
        return None;
    }
    let first = pos + ids.len() - row;
    Some((first..first + n).map(|i| ids[i % ids.len()]).collect())
}
fn alignment(value: u8) -> Option<&'static str> {
    match value {
        1 => Some(crate::i18n::NEUTRAL),
        4 => Some(crate::i18n::LAW),
        5 => Some(crate::i18n::CHAOS),
        _ => None,
    }
}

// Even the undiscovered profile shows the alignment in the title bar.
// Read the active demon table so roster and battle variants agree.
pub(super) fn profile(m: &Memory, id: u16, title: &str, count: u32, start: u32) -> List {
    let mut list = grid(PROFILE, title, count, start, 0);
    if let Some(label) = demon_record(m, id)
        .and_then(|r| m.plain_read32(r + 8))
        .and_then(|word| alignment((word >> 8) as u8))
    {
        list.secondary.push(label.to_owned());
    }
    list
}
// A new story partner publishes the skill sheet without opening Camp.
// The status cursor underneath the Yes/No window does not own input.
fn offer_sheet(task: u32, key: u32, count: u32) -> bool {
    // Here the upper half reports the populated skill count. The
    // lower half is empty, unlike a demon's level-up skill sheet.
    task == 3 && (1..=8).contains(&count) && key == count << 16
}

#[test]
fn story_partner_sheet_checks_the_actual_skill_count_and_owner() {
    for n in 1..=8 {
        assert!(offer_sheet(3, n << 16, n));
    }
    assert!(!offer_sheet(3, (6 << 16) | 155, 6));
    assert!(!offer_sheet(3, 6 << 16, 7));
    assert!(!offer_sheet(3, 0, 0));
    assert!(!offer_sheet(3, 9 << 16, 9));
    assert!(!offer_sheet(14, 6 << 16, 6));
}

pub fn partner_offer(m: &Memory, introduction: bool) -> Option<List> {
    let status = root(m, 0x588fe8)?;
    if !offer_sheet(
        m.plain_read32(status + 0x518)?,
        m.plain_read32(status + 0x598)?,
        m.plain_read32(status + 0x608)?,
    ) {
        return None;
    }
    let mut list = status_tab(m, status, 3)?;
    list.learnable = crate::inventory::learnable(m, status)?;
    list.ready = false;
    if !introduction {
        list.help.clear();
    }
    // This sheet also displays a 0 MP badge for passive abilities.
    Some(list)
}

pub fn status_tab(m: &Memory, status: u32, tab: u16) -> Option<List> {
    let id = m.plain_read32(status + 0x598)? as u16;
    if tab == 5 {
        let count = m.plain_read32(status + 0x23dc)?;
        let start = m.plain_read32(status + 0x23e4)?;
        if !(1..=80).contains(&count) || start >= count {
            return None;
        }
        let mut list = profile(m, id, &demon_name(m, id)?, count, start);
        let lines =
            crate::menu::logical_lines(m, m.plain_read32(status + 0x23b8)?, count as usize)?;
        for name in lines.into_iter().skip(start as usize).take(10) {
            list.entries.push(Entry {
                name,
                ..Default::default()
            });
        }
        return Some(list);
    }
    if tab != 3 {
        return None;
    }
    let total = m.plain_read32(status + 0x608)?;
    let row = m.plain_read32(status + 0x60c)?;
    let mut list = grid(SKILLS, crate::i18n::SKILLS, total, 0, row);
    let skills = words::<16>(m, status + 0x59c)?;
    for i in window(total, 0, row, 8, 8)? {
        let skill = half(&skills, i as usize * 2);
        let cost = crate::inventory::base_cost(m, skill).unwrap_or_default();
        list.skills.push(crate::inventory::SkillInfo {
            cost: Some(cost.into()),
            ..Default::default()
        });
        list.entries.push(Entry {
            marker: Default::default(),
            id: skill,
            name: crate::battle::skill_name(m, skill),
            detail: String::new(),
            icon: crate::inventory::skill_icon(m, skill),
        })
    }
    list.help = help(m);
    Some(list)
}
fn analyze(m: &Memory) -> Option<List> {
    let p = root(m, root(m, 0x57f0a0)?)?;
    let ctl = words::<0xb8>(m, p)?;
    let total = word(&ctl, 0x4c);
    let start = word(&ctl, 0x54);
    let row = word(&ctl, 0x50);
    let mut list = grid(ANALYZE, crate::i18n::ANALYZE_LABEL, total, start, row);
    let status = root(m, 0x588fe8)?;
    let key = m.plain_read32(status + 0x598)?;
    if word(&ctl, 0x14) == 4 {
        // The upper half of the unit key changes with the skill set.
        // Read the active task just as the party status screen does.
        return match m.plain_read32(status + 0x518)? {
            3 => status_tab(m, status, 3),
            0x18 => status_tab(m, status, 5),
            _ => None,
        };
    }
    let n = window(total, start, row, 10, 1024)?.len();
    for id in rotating_ids(&ctl[0x98..], key as u16, row as usize, n)? {
        let record = demon_record(m, id)?;
        let level = m.plain_read32(record + 4)? >> 16;
        list.entries.push(Entry {
            marker: Default::default(),
            id,
            name: demon_name(m, id)?,
            detail: level.to_string(),
            icon: None,
        });
    }
    list.help = help(m);
    Some(list)
}
pub fn read(m: &Memory, state: u32) -> Option<List> {
    match state {
        80 => catalog(m, false),
        81 => inbox(m),
        82 => catalog(m, true),
        47 => log(m),
        36 => analyze(m),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn profile_alignment_uses_the_demon_table_codes() {
        assert_eq!(super::alignment(1), Some(crate::i18n::NEUTRAL));
        assert_eq!(super::alignment(4), Some(crate::i18n::LAW));
        assert_eq!(super::alignment(5), Some(crate::i18n::CHAOS));
        assert_eq!(super::alignment(0), None);
    }
    #[test]
    fn cache_follows_the_selected_demon_in_both_directions() {
        let slots = [
            11u16, 12, 13, 14, 15, 6, 7, 8, 9, 10, 65535, 65535, 65535, 65535, 65535,
        ];
        let bytes = slots
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        for (id, row) in [(6, 0), (15, 9), (13, 7)] {
            assert_eq!(
                super::rotating_ids(&bytes, id, row, 10),
                Some((6..16).collect())
            );
        }
    }
    #[test]
    fn list_boundaries() {
        assert_eq!(super::window(40, 6, 8, 10, 300), Some(6..16));
        assert_eq!(super::window(14, 4, 9, 10, 52), Some(4..14));
        for (start, row) in [(4, 10), (15, 0), (u32::MAX, 0), (0, u32::MAX)] {
            assert!(super::window(14, start, row, 10, 52).is_none());
        }
    }
}

use crate::status::{DEMON, EQUIPMENT, HERO, ORDER};
use zakuro_core::services::hid::PadState as Pad;
pub fn actions(mode: u8) -> &'static [(Pad, &'static str)] {
    match mode {
        crate::fusion::RECOMMENDED => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::SKILL_LABEL),
            (Pad::B, crate::i18n::BACK),
            (Pad::A, crate::i18n::OK),
        ],
        BOOK => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::SKILL_LABEL),
            (Pad::Y, crate::i18n::SWITCH),
            (Pad::X, crate::i18n::SORT),
            (Pad::B, crate::i18n::BACK),
            (Pad::A, crate::i18n::SUMMON),
        ],
        REGISTER => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::SKILL_LABEL),
            (Pad::Y, crate::i18n::BOOK_OLD),
            (Pad::X, crate::i18n::REGISTER_ALL),
            (Pad::B, crate::i18n::BACK),
            (Pad::A, crate::i18n::REGISTER),
        ],
        PREVIOUS => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::SKILL_LABEL),
            (Pad::Y, crate::i18n::NEW_LABEL),
            (Pad::X, crate::i18n::REGISTER_ALL),
            (Pad::B, crate::i18n::BACK),
            (Pad::A, crate::i18n::REGISTER),
        ],
        ILLUSTRATED => &[
            (Pad::L, crate::i18n::IMAGE),
            (Pad::Y, crate::i18n::DOWN),
            (Pad::X, crate::i18n::UP),
            (Pad::B, crate::i18n::BACK),
        ],
        READING => &[
            (Pad::Y, crate::i18n::DOWN),
            (Pad::X, crate::i18n::UP),
            (Pad::B, crate::i18n::BACK),
        ],
        LOG => &[
            (Pad::UP, crate::i18n::PREV),
            (Pad::DOWN, crate::i18n::NEXT),
            (Pad::B, crate::i18n::BACK),
        ],
        PARTNER_SKILLS => &[
            (Pad::LEFT, crate::i18n::PREV),
            (Pad::RIGHT, crate::i18n::NEXT),
            (Pad::L, crate::i18n::ALL),
            (Pad::R, crate::i18n::ALL),
            (Pad::B, crate::i18n::BACK),
        ],
        ANALYZE => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::SKILL_LABEL),
            (Pad::X, crate::i18n::SORT),
            (Pad::B, crate::i18n::BACK),
        ],
        crate::fusion::combat::SKILLS => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::PROFILE),
            (Pad::B, crate::i18n::CANCEL),
            (Pad::A, crate::i18n::FUSION),
        ],
        crate::fusion::PREVIEW => &[
            (Pad::L, crate::i18n::PROFILE),
            (Pad::R, crate::i18n::PROFILE),
            (Pad::X, crate::i18n::CHANGE_SKILLS),
            (Pad::B, crate::i18n::CANCEL),
            (Pad::A, crate::i18n::FUSION),
        ],
        crate::fusion::BIO => &[
            (Pad::L, crate::i18n::SKILL_LABEL),
            (Pad::R, crate::i18n::SKILL_LABEL),
            (Pad::B, crate::i18n::BACK),
            (Pad::A, crate::i18n::FUSION),
        ],
        crate::status::QUICK => &[
            (Pad::L, crate::i18n::ALL),
            (Pad::R, crate::i18n::ALL),
            (Pad::Y, crate::i18n::ORDER),
            (Pad::B, crate::i18n::BACK),
        ],
        crate::status::VIEW_HERO => &[
            (Pad::L, crate::i18n::ALL),
            (Pad::R, crate::i18n::EQUIP),
            (Pad::B, crate::i18n::BACK),
        ],
        DEMON => &[
            (Pad::L, crate::i18n::ALL),
            (Pad::R, crate::i18n::PROFILE),
            (Pad::Y, crate::i18n::ORDER),
            (Pad::B, crate::i18n::BACK),
        ],
        HERO => &[
            (Pad::L, crate::i18n::ALL),
            (Pad::R, crate::i18n::EQUIP),
            (Pad::Y, crate::i18n::ORDER),
            (Pad::B, crate::i18n::BACK),
        ],
        EQUIPMENT => &[
            (Pad::L, crate::i18n::SKILLS),
            (Pad::R, crate::i18n::ALL),
            (Pad::B, crate::i18n::BACK),
        ],
        ORDER => &[(Pad::B, crate::i18n::CANCEL), (Pad::A, crate::i18n::OK)],
        PROFILE => &[
            (Pad::L, crate::i18n::SKILL_LABEL),
            (Pad::R, crate::i18n::ALL),
            (Pad::B, crate::i18n::BACK),
        ],
        SKILLS => &[
            (Pad::L, crate::i18n::ALL),
            (Pad::R, crate::i18n::PROFILE),
            (Pad::B, crate::i18n::BACK),
        ],
        NOTES => &[
            (Pad::X, crate::i18n::SORT),
            (Pad::B, crate::i18n::BACK),
            (Pad::A, crate::i18n::OK),
        ],
        _ => &[(Pad::B, crate::i18n::BACK), (Pad::A, crate::i18n::OK)],
    }
}

pub fn action_origin(view: crate::game::View) -> (i32, i32) {
    if view.swap_sheet {
        (crate::controls::PARTY_X, 283)
    } else if view.demon_data
        || matches!(
            view.mode,
            crate::fusion::BOOK | crate::fusion::REGISTER | crate::fusion::PREVIOUS
        )
    {
        // An explicitly requested legend must leave the native page tabs clear.
        (actions_left(view.mode), 602)
    } else {
        (actions_left(view.mode), 666)
    }
}

pub fn actions_left(mode: u8) -> i32 {
    let width = actions(mode).len() as i32 * 155;
    if skill_page(mode)
        || biography(mode)
        || matches!(mode, ANALYZE | EQUIPMENT | ORDER | PARTNER_SKILLS)
    {
        640 - width / 2
    } else {
        1250 - width
    }
}
