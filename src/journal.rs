//! Both variants of the live quest log share the quest record tables.
use crate::{
    data::{half, table, text},
    game::{word, words},
    inventory::{Entry, List},
};
use zakuro_core::memory::Memory;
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
                return Some(text(&words::<108>(m, row + 8)?));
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
    let start = selected.saturating_sub(1).min(total.saturating_sub(4));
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
        let detail = if flags & 8 != 0 {
            "Done"
        } else if flags & 2 != 0 {
            "NEW   Active"
        } else {
            "Active"
        };
        entries.push(Entry {
            id,
            name,
            detail: detail.into(),
            icon: None,
        });
    }
    Some(List {
        mode: MODE,
        heading: if main {
            "Main quests"
        } else {
            "Challenge quests"
        }
        .into(),
        entries,
        start: start as u16,
        total: total as u16,
        row: (selected - start) as u8,
        ready: word(&q, 4) == 2 || !main,
        ..Default::default()
    })
}
