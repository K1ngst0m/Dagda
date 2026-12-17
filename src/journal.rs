//! Both variants of the live quest log share the quest record tables.
use crate::{
    data::{half, table, text},
    game::{word, words},
    inventory::{Entry, List, Marker},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};
pub const MODE: u8 = 100;
pub const LEFT: i32 = 468;
pub const TOP: i32 = 46;
pub const ROW_H: i32 = 55;
pub const BODY_H: i32 = 612;
// Reserve the ten visible rows at the same scale as their hit regions.
// Give the original request sheet all remaining width up to the point
// where its text would exceed the available height.
pub fn layout(width: f32, height: f32, scale: f32) -> (f32, f32, f32) {
    let scale = (scale * 1.08).min(height / 720.).min(width / 1280.);
    let paper = (width - (LEFT + 16) as f32 * scale).min(990. * scale);
    let inset = (width - ((LEFT + 16) as f32 * scale + paper)) * 0.5;
    (inset, scale, paper)
}
pub const ROWS: usize = 10;
fn name(m: &Memory, id: u16) -> Option<String> {
    if let Some(row) = crate::dlc::record(m, 0x384, 0x134, 0, id) {
        return Some(text(&m.text_codec, &words::<108>(m, row.checked_add(8)?)?));
    }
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
    // Follow the guest's single scroll window. Left/right page by a
    // screenful; only up/down move one row within it.
    let row = word(&q, grid + 32) as usize;
    let start = word(&q, grid + 36) as usize;
    if total > max || start >= total || row >= ROWS.min(total - start) {
        return None;
    }
    let mut entries = vec![];
    let base = m.plain_read32(0x57f69c)?.checked_add(0x57f8)?;
    for i in start..total.min(start + ROWS) {
        let id = half(&q, ids + 2 * i);
        let name = name(m, id).unwrap_or_else(|| format!("#{id}"));
        let flags = if id < 400 {
            m.plain_read32(base.checked_add(4 * u32::from(id))?)?
        } else {
            0
        };
        let (marker, progress) = status(main, flags);
        entries.push(Entry {
            marker,
            id,
            name,
            detail: progress.into(),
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
        row: row as u8,
        ready: word(&q, 4) == 2,
        ..Default::default()
    })
}

// The left marker describes unread mail or a new assignment. The right
// column is independent. Open challenges leave that column empty.
fn status(main: bool, flags: u32) -> (Marker, &'static str) {
    let marker = if flags & 0x18_0000 == 0x08_0000 {
        Marker::Thanks
    } else if flags & 0x28 == 0x20 {
        Marker::Fresh
    } else {
        Marker::Normal
    };
    let progress = if flags & 8 != 0 {
        crate::i18n::DONE
    } else if main {
        crate::i18n::ACTIVE
    } else {
        ""
    };
    (marker, progress)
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
        (!label.is_empty()).then_some((20, 684, 57, Pad::L, label)),
        (!label.is_empty()).then_some((178, 684, 57, Pad::R, label)),
        (mask & 8 != 0).then_some((238, 684, 104, Pad::X, crate::i18n::SORT)),
        (mask & 16 != 0).then_some((345, 684, 104, Pad::B, crate::i18n::BACK)),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quest_and_message_read_states_are_independent() {
        use crate::i18n::{ACTIVE, DONE};
        assert_eq!(status(true, 0x263), (Marker::Fresh, ACTIVE));
        assert_eq!(status(true, 3), (Marker::Normal, ACTIVE));
        assert_eq!(status(false, 0x23), (Marker::Fresh, ""));
        assert_eq!(status(false, 3), (Marker::Normal, ""));
        assert_eq!(status(false, 0x28_001d), (Marker::Thanks, DONE));
        assert_eq!(status(false, 0x38_001d), (Marker::Normal, DONE));
        assert_eq!(status(true, 0x51d), (Marker::Normal, DONE));
        assert_eq!(buttons(16).map(|b| b.3).collect::<Vec<_>>(), [Pad::B]);
    }
}
