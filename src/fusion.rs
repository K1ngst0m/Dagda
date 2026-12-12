use crate::{
    battle::{demon_model, demon_name},
    game::{word, words},
    inventory::List,
};
use zakuro_core::memory::Memory;
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
pub struct Pair {
    pub portraits: [u16; 3],
    pub result: String,
    pub parents: String,
}
fn pair(m: &Memory, p: u32) -> Option<Pair> {
    let raw = words::<8>(m, p)?;
    let [a, b] = [word(&raw, 0), word(&raw, 4)];
    let [left, right, result] = [
        (a & 32767) as u16,
        ((a >> 15) & 32767) as u16,
        ((b >> 2) & 32767) as u16,
    ];
    if result == 0 {
        return None;
    }
    let portraits = [left, right, result].map(|id| {
        demon_model(m, id)
            .and_then(|v| v.checked_add(1))
            .unwrap_or(0)
    });
    Some(Pair {
        portraits,
        result: demon_name(m, result)?,
        parents: format!("{}  +  {}", demon_name(m, left)?, demon_name(m, right)?),
    })
}
pub fn recommendations(m: &Memory) -> Vec<Pair> {
    let Some(p) = m
        .plain_read32(0x57f290)
        .filter(|v| (0x100000..0x40000000).contains(v))
    else {
        return vec![];
    };
    (0..3).filter_map(|i| pair(m, p + 0x9078 + i * 8)).collect()
}
use crate::{
    battle::skill_name,
    data::half,
    inventory::{skill_icon, Entry},
};
fn skills(m: &Memory, slots: &[u8], n: usize, row: u32, start: u32, editing: bool) -> Option<List> {
    if row >= 10 || n > 96 || start as usize > n {
        return None;
    }
    let mut entries = vec![];
    for i in start as usize..(n + usize::from(editing)).min(start as usize + 10) {
        if i == n {
            entries.push(Entry {
                name: "End".into(),
                ..Default::default()
            });
            continue;
        }
        let id = half(slots, i * 2);
        let cost = crate::inventory::base_cost(m, id);
        entries.push(Entry {
            id,
            name: if id == 0 {
                "—".into()
            } else {
                skill_name(m, id)
            },
            icon: skill_icon(m, id),
            detail: cost
                .filter(|&v| v > 0)
                .map_or(String::new(), |v| format!("{v} MP")),
        });
    }
    Some(List {
        mode: if editing { 103 } else { PREVIEW },
        heading: if editing {
            "Parent skills"
        } else {
            "Fusion skills"
        }
        .into(),
        row: row as u8,
        start: start as u16,
        total: (n + usize::from(editing)) as u16,
        ready: row < entries.len() as u32,
        entries,
        help: crate::menu::help(m),
        ..Default::default()
    })
}

pub const PREVIEW: u8 = 102;
pub const BIO: u8 = 158;
pub fn list(m: &Memory) -> Option<List> {
    let ptr = m
        .plain_read32(0x57f290)
        .filter(|v| (0x100000..0x40000000).contains(v))?;
    let state = m.plain_read32(ptr + 0x400)?;
    match state {
        11 | 27 => {
            let special = state == 27;
            let cursor = words::<12>(m, ptr + if special { 0x8ecc } else { 0x61f4 })?;
            let n = word(&cursor, 0) as usize;
            let pos = (word(&cursor, 4) + word(&cursor, 8)) as usize;
            if n > 508 || pos >= n {
                return None;
            }
            let start = (pos / 4) * 4;
            let ids = words::<1016>(m, ptr + 0x62a0)?;
            let limit = m.plain_read32(ptr + 0x90a4)?;
            let mut entries = vec![];
            for i in start..n.min(start + 4) {
                let id = half(&ids, i * 2);
                let record = crate::battle::demon_record(m, id)?;
                let level = m.plain_read32(record + 4)? >> 16;
                let hidden = special && level > limit;
                let name = if hidden {
                    "???".into()
                } else {
                    demon_name(m, id)?
                };
                entries.push(Entry {
                    id: if hidden {
                        0
                    } else {
                        demon_model(m, id)?.checked_add(1)?
                    },
                    name,
                    detail: format!("Lv. {level}"),
                    icon: None,
                });
            }
            Some(List {
                mode: 108,
                heading: if special { "Special fusion" } else { "Results" }.into(),
                row: (pos - start) as u8,
                start: start as u16,
                total: n as u16,
                entries,
                help: crate::menu::help(m),
                ready: true,
                ..Default::default()
            })
        }
        13 => {
            let grid = words::<12>(m, ptr + 0x67e8)?;
            let total = word(&grid, 0);
            let row = word(&grid, 4);
            let start = word(&grid, 8);
            if total > 1501 || start + row >= total {
                return None;
            }
            let mut entries = vec![];
            let mut heading = String::new();
            for i in start..total.min(start + 10) {
                let a = ptr + 0x6832 + i * 2;
                let idx = half(&words::<4>(m, a & !3)?, (a & 2) as usize) as u32;
                if idx >= 1501 {
                    return None;
                }
                let p = pair(m, ptr + 0x13b8 + 8 * idx)?;
                heading = p.result;
                entries.push(Entry {
                    name: p.parents,
                    ..Default::default()
                });
            }
            Some(List {
                mode: 109,
                heading: format!("Combine   /   {heading}"),
                row: row as u8,
                start: start as u16,
                total: total as u16,
                entries,
                help: crate::menu::help(m),
                ready: true,
                ..Default::default()
            })
        }
        24 => {
            let p = pair(m, ptr + 0x13b8)?;
            Some(List {
                mode: 110,
                heading: p.result,
                secondary: vec![p.parents],
                ..Default::default()
            })
        }
        19 => {
            let s = words::<16>(m, ptr + 0x8b60)?;
            let status = m.plain_read32(0x588fe8)?;
            if m.plain_read32(status.checked_add(0x518)?)? == 0x18 {
                let mut profile = crate::database::status_tab(m, status, 5)?;
                profile.mode = BIO;
                return Some(profile);
            }
            let cursor = words::<12>(m, status.checked_add(0x608)?)?;
            let mut preview = skills(
                m,
                &s,
                (word(&cursor, 0) as usize).min(8),
                word(&cursor, 4),
                0,
                false,
            )?;
            preview.learnable = crate::inventory::learnable(m, status)?;
            Some(preview)
        }
        15 => {
            let s = words::<0x350>(m, ptr + 0x8b60)?;
            let mut l = skills(
                m,
                &s[16..],
                word(&s, 0x320) as usize,
                word(&s, 0x2d4),
                word(&s, 0x2d8),
                true,
            )?;
            for i in 0..word(&s, 0x324).min(8) {
                let id = half(&s, i as usize * 2);
                l.secondary.push(if id == 0 {
                    "- - -".into()
                } else {
                    skill_name(m, id)
                });
            }
            Some(l)
        }
        5 | 6 => {
            let drop = state == 6;
            let grid = words::<12>(m, ptr + if drop { 0x57c } else { 0x518 })?;
            let n = word(&grid, 0);
            let mut names = if drop {
                vec!["Don't specify".to_owned()]
            } else {
                vec![
                    "Demon to include".into(),
                    "Demon to exclude".into(),
                    "More".into(),
                ]
            };
            if drop {
                names.extend(
                    crate::menu::roster(m)
                        .into_iter()
                        .skip(4)
                        .flatten()
                        .map(|u| u.name),
                );
            }
            if !drop && n >= 6 {
                names.extend([
                    "Top 10".into(),
                    "New demons only".into(),
                    "Even more".into(),
                ]);
                if n > 6 {
                    names.extend([
                        "Race".into(),
                        "Level".into(),
                        "Skill".into(),
                        "Element".into(),
                        "Cost".into(),
                    ]);
                }
                names.truncate(n as usize);
            }
            let total = names.len() as u16;
            let start = word(&grid, 8) as u16;
            let row = word(&grid, 4) as u8;
            let entries = names
                .into_iter()
                .skip(start as usize)
                .take(10)
                .map(|name| Entry {
                    name,
                    ..Default::default()
                })
                .collect();
            Some(List {
                mode: if drop { 105 } else { 104 },
                heading: if drop {
                    "Select demon"
                } else {
                    "Fusion search"
                }
                .into(),
                row,
                start,
                total,
                entries,
                help: crate::menu::help(m),
                ready: n > 0 && u16::from(row) + start < total,
                ..Default::default()
            })
        }
        _ => None,
    }
}

pub fn book(m: &Memory, register: bool) -> Option<List> {
    let p = m
        .plain_read32(0x57f0bc)
        .filter(|v| (0x100000..0x40000000).contains(v))?;
    let grid = words::<12>(m, p + 0x41cc)?;
    let n = word(&grid, 0);
    let row = word(&grid, 4);
    let start = word(&grid, 8);
    if n > 1000 || row >= 11 || row + start >= n {
        return None;
    }
    let mut entries = vec![];
    for i in start..n.min(start + 11) {
        let raw = words::<32>(m, p + 0x49e8 + i * 32)?;
        let id = half(&raw, 0);
        let name = demon_name(m, id).unwrap_or_else(|| "???".into());
        let price = word(&raw, 8);
        let level = half(&raw, 12);
        entries.push(Entry {
            id,
            name,
            detail: if register {
                format!("Lv. {level}")
            } else {
                format!("Lv. {level}    {price}")
            },
            icon: None,
        });
    }
    Some(List {
        mode: 107,
        heading: if register { "Register" } else { "Compendium" }.into(),
        row: row as u8,
        start: start as u16,
        total: n as u16,
        entries,
        ready: true,
        help: crate::menu::help(m),
        ..Default::default()
    })
}

// Basic fusion uses the shared party cursor. The party controller builds
// a per-slot table of prospective offspring after the first selection.
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
pub struct Selection {
    pub first: Option<u16>,
    pub result: Option<(String, u16)>,
    pub message: bool,
    pub compact: bool,
}
pub const FIRST: u8 = 130;
pub const SECOND: u8 = 131;
pub const COMPACT_FIRST: u8 = 132;
pub const COMPACT_SECOND: u8 = 133;
pub fn grid(mode: u8, count: u8) -> (i32, i32, i32, i32, u8) {
    if matches!(mode, COMPACT_FIRST | COMPACT_SECOND) {
        (
            616,
            578 - i32::from(count.min(28).div_ceil(4)) * 39,
            160,
            39,
            28,
        )
    } else {
        (616, 578 - 3 * 59, 160, 59, 12)
    }
}
use zakuro_core::services::hid::PadState as Pad;
pub const SHORTCUTS: [(Pad, &str); 4] = [
    (Pad::L, "Profile"),
    (Pad::R, "Skill"),
    (Pad::Y, "Zoom"),
    (Pad::X, "Sort"),
];
impl Selection {
    pub fn mode(&self) -> u8 {
        match (self.compact, self.first.is_some()) {
            (false, false) => FIRST,
            (false, true) => SECOND,
            (true, false) => COMPACT_FIRST,
            (true, true) => COMPACT_SECOND,
        }
    }
}

pub fn selection(m: &Memory) -> Option<Selection> {
    let fusion = m.plain_read32(0x57f290)?;
    let p = m.plain_read32(0x57f268)?;
    if m.plain_read32(fusion.checked_add(0x400)?)? != 30 {
        return None;
    }
    let phase = m.plain_read32(p.checked_add(0x1c)?)?;
    if !matches!(phase, 8 | 13) {
        return None;
    }
    let first = u16::try_from(m.plain_read32(p.checked_add(0xe7c)?)?).ok();
    let result = first.and_then(|_| {
        let (row, _) = crate::menu::panel_cursor(m)?;
        let pos = u32::from(row) * 2;
        let data = m.plain_read32(p.checked_add(0x103c + (pos & !3))?)?;
        let id = (data >> (8 * (pos & 2))) as u16;
        if id == 0 || id == 0xffff {
            return None;
        }
        let level = (m.plain_read32(crate::battle::demon_record(m, id)? + 4)? >> 16) as u16;
        Some((demon_name(m, id)?, level))
    });
    Some(Selection {
        first,
        result,
        message: phase == 13,
        compact: m.plain_read32(p.checked_add(0x40)?)? & 0xff0000 != 0,
    })
}
