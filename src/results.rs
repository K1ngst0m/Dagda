//! Experience displayed by the results task. Reserve XP is indexed by
//! the persistent demon slot plus one, independently of stock display order.
use crate::{
    battle::{self, Unit},
    game::{word, words},
};
use serde::Serialize;
use zakuro_core::memory::Memory;
pub const ROOT: u32 = 0x588c44;
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Gain {
    pub unit: Unit,
    pub xp: u32,
    pub progress: u32,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum Summary {
    Stock(Vec<Gain>),
    Points(u32),
    Level {
        skills: Vec<(String, Option<u8>, u8)>,
        gains: Vec<(String, Option<u8>, u8)>,
        help: Vec<String>,
    },
}
impl Summary {
    pub fn read(m: &Memory) -> Option<Self> {
        let p = m.plain_read32(ROOT)?;
        if !(0x100000..0x40000000).contains(&p) {
            return None;
        }
        let phase = m.plain_read32(p + 0x4364)?;
        let root = m.plain_read32(0x57f69c)?;
        if !(0x100000..0x40000000).contains(&root) {
            return None;
        }
        match phase {
            3..=8 => {
                let slots = words::<28>(m, root + 0x1d14)?;
                let mut stock = vec![];
                for &i in slots[..24]
                    .iter()
                    .filter(|i| **i < 24 && !slots[24..27].contains(i))
                {
                    let Some(unit) = battle::unit(m, root, i as i16) else {
                        continue;
                    };
                    // The result task advances these gauges as XP is paid
                    // and applies the level curve of each demon individually.
                    let meter = p + 0x7870 + (1 + u32::from(i)) * 0x28;
                    let xp = m.plain_read32(meter)?;
                    let progress = m.plain_read32(meter + 0x18)?.min(44);
                    stock.push(Gain { unit, xp, progress });
                }
                (!stock.is_empty()).then_some(Self::Stock(stock))
            }
            19 => Some(Self::Points(m.plain_read32(root + 0x2db8)?)),
            10..=17 => {
                let n = m.plain_read32(p + 0x74c0)?;
                if n >= 24 {
                    return None;
                }
                let block = p + 0x442c + n * 0x150;
                let i = m.plain_read32(block)? as u8;
                if i >= 24 {
                    return None;
                }
                let unit = battle::unit(m, root, i as i16)?;
                let learned = words::<20>(m, block + 0x138)?;
                let gains = (0..word(&learned, 16).min(8) as usize)
                    .filter_map(|i| {
                        let id = crate::data::half(&learned, i * 2);
                        (id != 0 && id != 0xffff).then(|| {
                            (
                                battle::skill_name(m, id),
                                crate::inventory::skill_icon(m, id),
                                crate::inventory::base_cost(m, id).unwrap_or(0),
                            )
                        })
                    })
                    .collect();
                let skills = unit
                    .skills
                    .iter()
                    .copied()
                    .map(|id| {
                        let cost = match crate::inventory::base_cost(m, id) {
                            Some(0) => 0,
                            _ => crate::inventory::skill_cost(m, i as i16, id)
                                .unwrap_or_default()
                                .clamp(0, 255) as u8,
                        };
                        (
                            battle::skill_name(m, id),
                            crate::inventory::skill_icon(m, id),
                            cost,
                        )
                    })
                    .collect();
                Some(Self::Level {
                    skills,
                    gains,
                    help: crate::menu::help(m),
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Allocation {
    pub values: [(u16, u16); 7],
    pub row: u8,
    pub remaining: u32,
    pub total: u32,
    pub ready: bool,
    pub help: Vec<String>,
}
impl Allocation {
    pub fn read(m: &Memory) -> Option<Self> {
        let p = m.plain_read32(ROOT)?;
        if !(0x100000..0x40000000).contains(&p) || m.plain_read32(p + 0x4364)? != 11 {
            return None;
        }
        let state = m.plain_read32(p + 0x436c)?;
        if !matches!(state, 3 | 4) {
            return None;
        }
        let i = m.plain_read32(p + 0x74c0)?;
        if i >= 24 {
            return None;
        }
        let slot = p + 0x442c + i * 0x150;
        if m.plain_read32(slot)? as u8 != 255 {
            return None;
        }
        let row = m.plain_read32(p + 0x7580)?;
        let remaining = m.plain_read32(p + 0x7558)?;
        let total = m.plain_read32(p + 0x755c)?;
        if row >= 5 || remaining > total || total > 999 {
            return None;
        }
        // The controller applies points immediately and keeps an original
        // record with the pre-level stats for comparison and reset.
        let old = words::<16>(m, slot + 4 + 0x1c)?;
        let live = words::<16>(m, m.plain_read32(0x57f69c)?.checked_add(0x90 + 0x1c)?)?;
        let values = std::array::from_fn(|k| {
            (
                crate::data::half(&old, k * 2),
                crate::data::half(&live, k * 2),
            )
        });
        let ready = state == 3 && remaining > 0;
        Some(Self {
            values,
            remaining,
            total,
            row: row as u8,
            ready,
            help: if ready { crate::menu::help(m) } else { vec![] },
        })
    }
}
