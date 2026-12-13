//! SearchTable.tbb describes the conditions. The game maintains a separate
//! visible row map, a saved filter record and three filtered ID lists.
use super::*;
use crate::data::{table, text, Table};

pub const SEARCH: u8 = 104;
pub const OPTIONS: u8 = 105;

const TYPES: [&str; 20] = [
    crate::i18n::PHYS,
    crate::i18n::GUN,
    crate::i18n::FIRE,
    crate::i18n::ICE,
    crate::i18n::ELEC,
    crate::i18n::FORCE,
    crate::i18n::ALMIGHTY,
    crate::i18n::LIGHT,
    crate::i18n::DARK,
    crate::i18n::HEALING,
    crate::i18n::SPECIAL,
    crate::i18n::STATUS_AILMENT,
    crate::i18n::STRENGTHEN,
    crate::i18n::WEAKEN,
    crate::i18n::OTHER,
    crate::i18n::AFFINITY,
    crate::i18n::PLEROMA,
    crate::i18n::AUTO_LIFE_AID,
    crate::i18n::AUTO_MANA_AID,
    crate::i18n::AUTO_ITEM,
];
pub const ANY: &str = crate::i18n::DON_T_SPECIFY;

fn level(i: usize) -> Option<String> {
    match i {
        0 => Some(ANY.into()),
        1 => Some("1–9".into()),
        2..=10 => Some(format!("{}–{}", i * 10 - 10, i * 10 - 1)),
        _ => None,
    }
}

fn kind(index: usize, affinity: bool) -> Option<String> {
    let i = if affinity && index >= 6 {
        index + 1
    } else {
        index
    };
    TYPES.get(i).map(|s| s.to_string())
}

pub(super) fn race(m: &Memory, id: u16) -> Option<String> {
    let t = table(m, 1, 0)?;
    if t.stride != 48 || u32::from(id) >= t.count {
        return None;
    }
    Some(text(
        &m.text_codec,
        &words::<16>(m, t.base + t.stride * u32::from(id))?,
    ))
}

fn selected(id: u32, f: &[u8; 36]) -> bool {
    match id {
        0 | 1 => half(f, 2 * id as usize) != u16::MAX,
        3 => f[23] != 0,
        4 => f[22] & 1 != 0,
        6 => f[35] != 0,
        7 => half(f, 8) != 0,
        8 => half(f, 10) != 0,
        9 => f[21] != 255,
        10 => half(f, 12) != 0,
        11 => half(f, 14) != u16::MAX,
        13 => f[19] != 0,
        14 => f[22] & 2 != 0,
        15 => f[20] != 0,
        _ => false,
    }
}

fn detail(m: &Memory, id: u32, f: &[u8; 36]) -> Option<String> {
    let toggle = |on| {
        if on {
            crate::i18n::ON.to_owned()
        } else {
            crate::i18n::OFF.to_owned()
        }
    };
    match id {
        0 | 1 if half(f, 2 * id as usize) != u16::MAX => {
            demon_name(m, half(f, 4 + 2 * id as usize))
        }
        2 | 5 | 12 => Some(
            if f[match id {
                2 => 16,
                5 => 17,
                _ => 18,
            }] != 0
            {
                "−"
            } else {
                "+"
            }
            .into(),
        ),
        3 => Some(toggle(f[23] != 0)),
        4 => Some(toggle(f[22] & 1 != 0)),
        6 => level(f[35] as usize),
        7 if half(f, 8) != 0 => race(m, half(f, 8)),
        8 if half(f, 10) != 0 => demon_name(m, half(f, 10)),
        9 if f[21] != 255 => kind(f[21] as usize, false),
        10 if half(f, 12) != 0 => Some(skill_name(m, half(f, 12))),
        11 if half(f, 14) != u16::MAX => kind(half(f, 14) as usize, true),
        13 => Some(toggle(f[19] != 0)),
        14 => Some(toggle(f[22] & 2 != 0)),
        15 => Some(toggle(f[20] != 0)),
        _ => Some(ANY.into()),
    }
}

fn name(m: &Memory, t: &Table, id: u32) -> Option<String> {
    if id >= t.count || id > 15 {
        return None;
    }
    Some(text(
        &m.text_codec,
        &words::<52>(m, t.base + t.stride * id + 8)?,
    ))
}

fn option(
    m: &Memory,
    ptr: u32,
    condition: u32,
    i: u32,
    stock: &[Option<crate::battle::Unit>],
) -> Option<Entry> {
    if i == 0 {
        return Some(Entry {
            name: ANY.into(),
            ..Default::default()
        });
    }
    let get = |offset, cap| {
        if i > cap {
            return None;
        }
        let pos = ptr + offset + 2 * (i - 1);
        Some(half(&words::<4>(m, pos & !3)?, (pos & 2) as usize))
    };
    let mut e = Entry::default();
    e.name = match condition {
        0 | 1 => stock
            .iter()
            .skip(4)
            .flatten()
            .nth((i - 1) as usize)?
            .name
            .clone(),
        6 => level(i as usize)?,
        7 => race(m, get(0xf36, 65)?)?,
        8 => demon_name(m, get(0x5d4, 1200)?)?,
        9 | 11 => kind((i - 1) as usize, condition == 11)?,
        10 => {
            e.id = get(0xfb8, 500)?;
            e.icon = skill_icon(m, e.id);
            skill_name(m, e.id)
        }
        _ => return None,
    };
    Some(e)
}

fn grid(g: &[u8], limit: u32) -> Option<(u16, u16, u8, std::ops::Range<u32>)> {
    let (n, row, start) = (word(g, 0), word(g, 4), word(g, 8));
    if n > limit || start >= n || row >= 8 || row >= n - start {
        return None;
    }
    Some((n as u16, start as u16, row as u8, start..n.min(start + 8)))
}

pub(super) fn read(m: &Memory, ptr: u32, state: u32) -> Option<List> {
    let labels = table(m, 0x24, 0)?;
    if labels.stride != 148 {
        return None;
    }
    let f = words::<36>(m, m.plain_read32(0x57f69c)?.checked_add(0x21570)?)?;
    let ids = words::<64>(m, ptr + 0x927c)?;
    let (mut total, mut start, mut row, range) = grid(&words::<12>(m, ptr + 0x518)?, 16)?;
    let condition = |i: u32| word(&ids, 4 * i as usize);
    let drop = state == 6;
    let mut entries = Vec::new();
    let heading = if drop {
        let id = condition(u32::from(start) + u32::from(row));
        let (n, s, r, indices) = grid(&words::<12>(m, ptr + 0x57c)?, 1201)?;
        (total, start, row) = (n, s, r);
        let stock = if id <= 1 {
            crate::menu::roster(m)
        } else {
            vec![]
        };
        for i in indices {
            entries.push(option(m, ptr, id, i, &stock)?);
        }
        name(m, &labels, id)?
    } else {
        for i in range {
            let id = condition(i);
            entries.push(Entry {
                id: id as u16,
                name: name(m, &labels, id)?,
                detail: detail(m, id, &f)?,
                marker: if selected(id, &f) {
                    crate::inventory::Marker::Checked
                } else {
                    Default::default()
                },
                ..Default::default()
            });
        }
        format!("{}    Lv. {}", crate::i18n::FUSION_SEARCH, limit(m)?)
    };
    Some(List {
        mode: if drop { OPTIONS } else { SEARCH },
        heading,
        row,
        start,
        total,
        entries,
        help: crate::menu::help(m),
        ready: state != 9,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn criteria_follow_scroll_and_filtered_option_counts() {
        let mut g = [0; 12];
        g[0] = 40;
        g[4] = 7;
        g[8] = 32;
        assert_eq!(grid(&g, 65), Some((40, 32, 7, 32..40)));
        g[0] = 39;
        assert!(grid(&g, 65).is_none());
        assert_eq!(level(2).as_deref(), Some("10–19"));
        assert_eq!(level(10).as_deref(), Some("90–99"));
        assert_eq!(kind(6, false).as_deref(), Some(crate::i18n::ALMIGHTY));
        assert_eq!(kind(6, true).as_deref(), Some(crate::i18n::LIGHT));
    }
}
