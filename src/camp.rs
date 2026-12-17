//! Secondary Camp controllers with their own input, cursor and resource lifetimes.
use crate::{
    battle::demon_name,
    data::{half, table, text},
    game::{word, words},
    inventory::{Entry, List},
    menu::{bit, help},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

pub const PARTNER: u8 = 111;
pub const APP: u8 = 112;

// The original partner selector uses four columns. Choose a valid neighboring
// source even when its last row has fewer than four occupied cells.
fn partner_step(row: u8, count: u8, target: u8) -> (u8, Pad) {
    if target % 4 != 0 && (target > row || target % 4 == 3 || target + 1 == count) {
        (target - 1, Pad::RIGHT)
    } else if target % 4 < 3 && target + 1 < count {
        (target + 1, Pad::LEFT)
    } else {
        (target - 4, Pad::DOWN)
    }
}
pub fn seek_partner(m: &mut Memory, row: u8, count: u8, target: u8) -> Option<Pad> {
    let p = m.plain_read32(0x57f260)?;
    let menu = words::<0x348>(m, p)?;
    if !(2..=12).contains(&count)
        || target >= count
        || row >= count
        || word(&menu, 8) != 3
        || word(&menu, 0x324) != u32::from(count)
        || word(&menu, 0x2f4) != u32::from(row)
        || word(&menu, 0x2b0) != u32::from(count)
        || word(&menu, 0x2a0) != 4
        || word(&menu, 0x2a8) != u32::from(row % 4)
        || word(&menu, 0x2b4) != u32::from(row / 4)
        || word(&menu, 0x280) != u32::from(row / 4)
        || !m.is_writable(p + 0x280, 0x3c)
    {
        return None;
    }
    let (start, button) = partner_step(row, count, target);
    let col = u32::from(start % 4).to_le_bytes();
    // Seed the two live axes and their remembered row/column. Leave
    // the published selection (+0x2f4), active partner and roster alone.
    m.write_bytes(p + 0x2a8, &col);
    m.write_bytes(p + 0x2b4, &u32::from(start / 4).to_le_bytes());
    m.write_bytes(p + 0x2b8, &col);
    m.write_bytes(p + 0x280, &u32::from(start / 4).to_le_bytes());
    Some(button)
}

#[test]
fn partner_steps_only_visit_the_requested_slot() {
    for n in 2..=12 {
        for from in 0..n {
            for to in 0..n {
                let (slot, button) = partner_step(from, n, to);
                assert!(slot < n);
                let result = match button {
                    Pad::LEFT => {
                        assert_ne!(slot % 4, 0);
                        slot - 1
                    }
                    Pad::RIGHT => {
                        assert_ne!(slot % 4, 3);
                        slot + 1
                    }
                    Pad::DOWN => slot + 4,
                    _ => unreachable!(),
                };
                assert_eq!(result, to);
            }
        }
    }
}

// Message numbers follow the character, not the order they joined.
fn biography(id: u16) -> Option<u16> {
    Some(match id {
        0x318..=0x31c => id - 0x317,
        0x31e | 0x316 | 0x32f => 6,
        0x31d => 7,
        0x317 => 8,
        0x29d | 0x31f => 9,
        0x315 => 10,
        _ => return None,
    })
}
pub fn partners(m: &Memory) -> Option<List> {
    let base = m.plain_read32(0x57f69c)?;
    let menu = words::<0x348>(m, m.plain_read32(0x57f260)?)?;
    let total = word(&menu, 0x324);
    let row = word(&menu, 0x2f4);
    if !(1..=12).contains(&total) || row >= total {
        return None;
    }
    if word(&menu, 8) == 4 {
        // The partner selector stays alive on the skill tab. Only the
        // shared status task has the current skill index and its MP cost.
        let status = m.plain_read32(0x588fe8)?;
        if (0x100000..0x40000000).contains(&status) && m.plain_read32(status + 0x518)? == 3 {
            let slot = word(&menu, 0x2c4 + 4 * row as usize);
            if slot >= 12 {
                return None;
            }
            let id = m.plain_read32(base.checked_add(0x1e68 + 0x134 * slot + 0x60)?)? >> 16;
            let mut list = crate::database::status_tab(m, status, 3)?;
            list.mode = crate::database::PARTNER_SKILLS;
            list.partner_bio = biography(id as u16);
            list.learnable = crate::inventory::learnable(m, status)?;
            return Some(list);
        }
        // The status task opens several ticks after the roster releases
        // its cursor. Retain the biography alone during the handoff.
    }
    let mut entries = Vec::new();
    for i in 0..total {
        let slot = word(&menu, 0x2c4 + 4 * i as usize);
        if slot >= 12 {
            return None;
        }
        let data = words::<0x68>(m, base.checked_add(0x1e68 + 0x134 * slot)?)?;
        let id = half(&data, 0x62);
        let name = demon_name(m, id)?;
        let level = half(&data, 0x64);
        let hp = half(&data, 0x2a);
        let max = half(&data, 0xe).max(half(&data, 0x1c));
        entries.push(Entry {
            marker: Default::default(),
            id,
            name,
            detail: format!("Lv {level}   HP {hp}/{max}"),
            icon: None,
        });
    }
    Some(List {
        heading: crate::i18n::PARTNER.into(),
        mode: PARTNER,
        partner_bio: biography(entries[row as usize].id),
        main_partner: u8::try_from(word(&menu, 0x328))
            .ok()
            .filter(|&i| u32::from(i) < total),
        entries,
        row: row as u8,
        total: total as u16,
        ready: word(&menu, 8) == 3,
        help: help(m),
        ..Default::default()
    })
}

fn app(m: &Memory, id: u16) -> Option<[u8; 64]> {
    // Four late-game apps and the default row live in .rodata.
    let fixed = match id {
        139 => 0x531018,
        140 => 0x531058,
        129 => 0x531098,
        128 => 0x5310d8,
        0 => 0x531118,
        _ => 0,
    };
    if fixed != 0 {
        return words(m, fixed);
    }
    let t = table(m, 11, 0)?;
    if t.stride != 64 {
        return None;
    }
    let mut lo = 0;
    let mut hi = t.count;
    while lo < hi {
        let i = lo + (hi - lo) / 2;
        let p = t.base + i * t.stride;
        match (m.plain_read32(p + 32)? as u16).cmp(&id) {
            std::cmp::Ordering::Equal => return words(m, p),
            std::cmp::Ordering::Greater => hi = i,
            std::cmp::Ordering::Less => lo = i + 1,
        }
    }
    None
}
pub fn apps(m: &Memory) -> Option<List> {
    let menu = words::<0x2b8>(m, m.plain_read32(0x57f238)?)?;
    let total = word(&menu, 0x2a8);
    let row = word(&menu, 0x30);
    let start = word(&menu, 0x34);
    if total > 141 || row >= 10 || start >= total || start + row >= total {
        return None;
    }
    let save = m.plain_read32(0x57f69c)?;
    if !(0x100000..0x40000000).contains(&save) {
        return None;
    }
    let points = m.plain_read32(save + 0x2db8)?;
    let level = m.plain_read32(save + 0xf0)? >> 16;
    let mut entries = Vec::new();
    for i in start..(start + 10).min(total) {
        let id = u16::try_from(word(&menu, 0x74 + i as usize * 4)).ok()?;
        if id > 140 {
            return None;
        }
        let data = app(m, id)?;
        let name = text(&m.text_codec, &data[..32]);
        let cost = half(&data, 0x26);
        let owned = bit(m, save + 0x2d68, id);
        let available = level >= u32::from(half(&data, 0x2a) >> 6)
            && (0..3).all(|i| {
                bit(m, save + 0x5558, half(&data, 0x2c + 2 * i))
                    && bit(m, save + 0x2d68, half(&data, 0x32 + 2 * i))
            });
        let new_flag = m
            .plain_read32(save + 0x28360 + 4 * ((16 + id as u32) / 32))
            .unwrap_or_default()
            & (1 << ((16 + id as u32) % 32))
            != 0;
        let detail = if owned {
            crate::i18n::BOUGHT.to_owned()
        } else if !available {
            "???".to_owned()
        } else {
            format!("{cost} AP")
        };
        entries.push(Entry {
            marker: if owned {
                crate::inventory::Marker::Purchased
            } else {
                crate::inventory::Marker::App {
                    fresh: new_flag,
                    affordable: available && u32::from(cost) <= points,
                }
            },
            id,
            name,
            detail,
            icon: None,
        });
    }
    let selected = entries[row as usize].id;
    let mut lines = Vec::new();
    for i in 0..word(&menu, 0x2b0).min(256) {
        let p = word(&menu, 0x2ac).checked_add(96 * i)?;
        if m.plain_read32(p)? as u16 == selected {
            let data = words::<96>(m, p)?;
            lines.extend(
                data[2..]
                    .split(|b| *b == b'\n')
                    .map(|v| text(&m.text_codec, v))
                    .filter(|v| !v.is_empty())
                    .take(2),
            );
            break;
        }
    }
    Some(List {
        heading: crate::i18n::app_points(points),
        mode: APP,
        entries,
        row: row as u8,
        total: total as u16,
        start: start as u16,
        ready: word(&menu, 8) == 3,
        help: lines,
        ..Default::default()
    })
}
