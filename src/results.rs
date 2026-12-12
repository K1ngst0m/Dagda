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
pub struct Reward {
    pub name: String,
    pub icon: Option<u8>,
    pub count: u32,
}
fn rewards(m: &Memory, p: u32, phase: u32) -> Option<Vec<Reward>> {
    // The result task keeps six IDs followed by six quantities. During
    // phase 3 its counter gates when each item first becomes visible.
    let n = if phase == 3 {
        m.plain_read32(p + 0x437c)?.min(6)
    } else {
        6
    };
    let raw = words::<48>(m, p + 0x43f0)?;
    let mut rewards = Vec::new();
    for i in 0..n as usize {
        let id = word(&raw, 4 * i);
        if id == 0 {
            continue;
        }
        let item = crate::inventory::item(m, id.try_into().ok()?)?;
        if item.name.is_empty() {
            return None;
        }
        rewards.push(Reward {
            name: item.name,
            icon: item.icon,
            count: word(&raw, 24 + 4 * i),
        });
    }
    Some(rewards)
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum Summary {
    Stock {
        entries: Vec<Gain>,
        partners: Vec<Gain>,
        rewards: Vec<Reward>,
    },
    Points(u32),
    Level {
        skills: Vec<(String, Option<u8>, u8)>,
        gains: Vec<(String, Option<u8>, u8)>,
        help: Vec<String>,
    },
}
// The preferred partner takes the first payout meter even when that
// partner is not stored in slot zero. Disabled slots still occupy a meter.
fn partner_order(selected: Option<usize>) -> impl Iterator<Item = usize> {
    selected
        .into_iter()
        .chain((0..12).filter(move |i| Some(*i) != selected))
}
fn reserve_partners(m: &Memory, root: u32, result: u32) -> Option<Vec<Gain>> {
    use crate::data::half;
    let preferred = m.plain_read32(root + 0x2cd8)? as u16;
    let slots = words::<{ 12 * 0x134 }>(m, root + 0x1e68)?;
    let selected = slots
        .chunks_exact(0x134)
        .position(|s| preferred != 0 && half(s, 0x12c) == preferred);
    let mut partners = Vec::new();
    for (meter, slot) in partner_order(selected).enumerate() {
        let s = &slots[slot * 0x134..];
        if Some(slot) == selected || word(s, 0x130) & 1 == 0 || half(s, 0x60) & 0x406 != 0 {
            continue;
        }
        let id = half(s, 0x62);
        let Some(name) = battle::demon_name(m, id) else {
            continue;
        };
        let gauge = result + 0x7870 + (25 + meter as u32) * 0x28;
        partners.push(Gain {
            unit: Unit {
                id,
                name,
                level: half(s, 0x64),
                ..Default::default()
            },
            xp: m.plain_read32(gauge)?,
            progress: (m.plain_read32(gauge + 0x18)? & 0xffff).min(44),
        });
    }
    Some(partners)
}

#[test]
fn selected_partner_owns_first_meter() {
    assert_eq!(
        partner_order(None).collect::<Vec<_>>(),
        (0..12).collect::<Vec<_>>()
    );
    assert_eq!(
        partner_order(Some(2)).collect::<Vec<_>>(),
        [2, 0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11]
    );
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
                    let progress = (m.plain_read32(meter + 0x18)? & 0xffff).min(44);
                    stock.push(Gain { unit, xp, progress });
                }
                let partners = reserve_partners(m, root, p).unwrap_or_default();
                (!stock.is_empty() || !partners.is_empty()).then_some(Self::Stock {
                    rewards: rewards(m, p, phase)?,
                    entries: stock,
                    partners,
                })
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

pub const REPLACE: u8 = 140;

/// While an inherited skill is being replaced the status widget holds a
/// staged copy. The persistent demon still has the previous skills.
pub fn replacement(m: &Memory) -> Option<crate::inventory::List> {
    use crate::inventory::{base_cost, skill_cost, skill_icon, Entry, List};
    let p = m
        .plain_read32(ROOT)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    if m.plain_read32(p + 0x4364)? != 15 {
        return None;
    }
    let phase = m.plain_read32(p + 0x436c)?;
    if !matches!(phase, 3 | 6..=8) {
        return None;
    }
    let index = m.plain_read32(p + 0x74c0)?;
    if index >= 24 {
        return None;
    }
    let id = m.plain_read32(p + 0x442c + index * 0x150)? as u8;
    if id >= 24 {
        return None;
    }
    let status = m.plain_read32(0x588fe8)?;
    let s = words::<0x78>(m, status.checked_add(0x59c)?)?;
    let count = word(&s, 0x6c);
    let row = word(&s, 0x70);
    if !(1..=9).contains(&count) || row >= count {
        return None;
    }
    let mut entries = vec![];
    for i in 0..count as usize {
        let skill = if i == 8 {
            0
        } else {
            crate::data::half(&s, i * 2)
        };
        let new = skill == 0;
        let skill = if new {
            crate::data::half(&s, 0x30)
        } else {
            skill
        };
        if skill == 0 || skill == 0xffff || (new && i + 1 != count as usize) {
            return None;
        }
        let cost = match base_cost(m, skill) {
            Some(0) => 0,
            _ => skill_cost(m, id as i16, skill).unwrap_or_default(),
        };
        entries.push(Entry {
            id: skill,
            name: battle::skill_name(m, skill),
            icon: skill_icon(m, skill),
            detail: format!("{cost} MP"),
        });
    }
    let pending = count == 9 || crate::data::half(&s, 2 * (count as usize - 1)) == 0;
    Some(List {
        mode: REPLACE,
        heading: if pending {
            "Select skill to forget"
        } else {
            "Skills"
        }
        .into(),
        entries,
        row: row as u8,
        total: count as u16,
        ready: phase == 6,
        help: crate::menu::help(m),
        secondary: if pending {
            vec!["New skill".into()]
        } else {
            vec![]
        },
        ..Default::default()
    })
}
