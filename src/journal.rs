//! Both variants of the live quest log share the quest record tables.
use crate::{
    data::{half, table, text},
    game::{word, words},
    inventory::{Entry, List},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};
pub const MODE: u8 = 100;
fn name(m: &Memory, id: u16) -> Option<String> {
    for slot in [0x1b, 0x1c] {
        let Some(t) = table(m, slot, 0) else { continue };
        if t.stride != 0x134 {
            continue;
        }
        for i in 0..t.count.min(400) {
            let row = t.base + i * t.stride;
            if m.plain_read32(row)? as u16 == id {
                return Some(text(&m.text_codec, &words::<108>(m, row + 8)?));
            }
        }
    }
    None
}
pub fn read(m: &Memory) -> Option<List> {
    let q = words::<0xd50>(m, m.plain_read32(0x57f28c)?)?;
    let main = q[0x90c] != 0;
    let (grid, ids, max) = if main {
        (0x948, 0xa10, 99)
    } else {
        (0x9ac, 0xad6, 250)
    };
    let total = word(&q, grid + 28) as usize;
    let selected = word(&q, grid + 32) as usize + word(&q, grid + 36) as usize;
    if total > max || selected >= total {
        return None;
    }
    // Keep all four click targets stable while the pad moves to a row.
    let start = selected / 4 * 4;
    let mut entries = vec![];
    let base = m.plain_read32(0x57f69c)?.checked_add(0x57f8)?;
    for i in start..total.min(start + 4) {
        let id = half(&q, ids + 2 * i);
        let name = name(m, id).unwrap_or_else(|| format!("#{id}"));
        let flags = if id < 400 {
            m.plain_read32(base.checked_add(4 * u32::from(id))?)?
        } else {
            0
        };
        entries.push(Entry {
            marker: if flags & 0x18_0000 == 0x08_0000 || flags & 0x28 == 0x20 {
                crate::inventory::Marker::Fresh
            } else {
                Default::default()
            },
            id,
            name,
            detail: status(flags).into(),
            icon: None,
        });
    }
    Some(List {
        mode: MODE,
        heading: if main {
            crate::i18n::MAIN_QUESTS
        } else {
            crate::i18n::CHALLENGE_QUESTS
        }
        .into(),
        entries,
        start: start as u16,
        total: total as u16,
        row: (selected - start) as u8,
        ready: word(&q, 4) == 2,
        ..Default::default()
    })
}

// A thank-you letter has separate received and read bits. The active
// bit (2) remains set after the player has visited an open quest.
fn status(flags: u32) -> &'static str {
    if flags & 0x18_0000 == 0x08_0000 {
        crate::i18n::THANKS
    } else if flags & 8 != 0 {
        crate::i18n::DONE
    } else if flags & 0x20 != 0 {
        crate::i18n::NEW
    } else {
        crate::i18n::ACTIVE
    }
}

pub fn shortcuts(m: &Memory) -> Option<u16> {
    let p = m.plain_read32(0x57f0c8)?;
    let slots = words::<60>(m, p.checked_add(0x5ac)?)?;
    if slots[52] != 1 || slots[55] != 0 {
        return None;
    }
    let page = match word(&slots, 0) {
        0x300015 => 1,
        0x2e0015 => 2,
        0x540015 => 3,
        0x2f0015 => 4,
        _ => 0,
    };
    Some(
        page | (u16::from(word(&slots, 12) == 0xb0003) << 3)
            | (u16::from(word(&slots, 16) == 0x20002) << 4),
    )
}

pub fn buttons(mask: u16) -> impl Iterator<Item = (i32, i32, i32, Pad, &'static str)> {
    let label = [
        "",
        crate::i18n::BRIEF,
        crate::i18n::INFO,
        crate::i18n::THANKS,
        crate::i18n::NOTE,
    ]
    .get(usize::from(mask & 7))
    .copied()
    .unwrap_or("");
    [
        (!label.is_empty()).then_some((925, 665, 140, Pad::L, label)),
        (!label.is_empty()).then_some((1090, 665, 140, Pad::R, label)),
        (mask & 8 != 0).then_some((925, 695, 140, Pad::X, crate::i18n::SORT)),
        (mask & 16 != 0).then_some((1090, 695, 140, Pad::B, crate::i18n::BACK)),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quest_and_message_read_states_are_independent() {
        assert_eq!(status(0x23), crate::i18n::NEW);
        assert_eq!(status(3), crate::i18n::ACTIVE);
        assert_eq!(status(0x28_001d), crate::i18n::THANKS);
        assert_eq!(status(0x38_001d), crate::i18n::DONE);
        assert_eq!(status(0x51d), crate::i18n::DONE);
        assert_eq!(buttons(16).map(|b| b.3).collect::<Vec<_>>(), [Pad::B]);
    }
}
