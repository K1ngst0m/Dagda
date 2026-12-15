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
    pub raised: bool,
    pub flash: u8,
}
impl Gain {
    fn read(m: &Memory, mut unit: Unit, gauge: u32) -> Option<Self> {
        // During the roll the live unit still has the old level. At the
        // end the task resets the accumulated levels and commits the save.
        let data = words::<0x24>(m, gauge)?;
        let before = crate::data::half(&data, 0x20);
        let gained = crate::data::half(&data, 0x1a);
        if before != 0 && gained <= 99 {
            unit.level = unit.level.max(before.saturating_add(gained));
        }
        Some(Self {
            raised: before != 0 && unit.level > before,
            flash: if data[0x1e] != 0 {
                data[0x1c].min(24)
            } else {
                0
            },
            unit,
            xp: word(&data, 0),
            progress: u32::from(crate::data::half(&data, 0x18)).min(44),
        })
    }
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Reward {
    pub name: String,
    pub icon: Option<u8>,
    pub count: u32,
    pub new: bool,
}
fn rewards(m: &Memory, p: u32, phase: u32) -> Option<Vec<Reward>> {
    // The result task keeps six IDs followed by six quantities. During
    // phase 3 its counter gates when each item first becomes visible.
    let n = if phase == 3 {
        m.plain_read32(p + 0x437c)?.min(6)
    } else {
        6
    };
    let raw = words::<56>(m, p + 0x43f0)?;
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
            new: raw[48 + i] == 1,
        });
    }
    Some(rewards)
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum Summary {
    Stock {
        entrance: u8,
        entries: Vec<Gain>,
        partners: Vec<Gain>,
        rewards: Vec<Reward>,
        last_card: usize,
    },
    Points(u32),
    Level {
        slot: u8,
        list: crate::inventory::List,
    },
}
// Use empty active slots when available. On a crowded results page the
// reserve grid becomes narrower before reducing the in-game card size.
pub fn reserve_columns(last_card: usize, stock: usize, partners: usize) -> usize {
    let limit = if last_card <= 1 || stock + partners > 24 {
        4
    } else {
        3
    };
    stock.max(partners).clamp(1, limit)
}
pub fn card_scale(results: Option<&Summary>) -> f32 {
    let Some(Summary::Stock {
        entries,
        partners,
        last_card,
        ..
    }) = results
    else {
        return 1.;
    };
    let columns = reserve_columns(*last_card, entries.len(), partners.len());
    let right = 98. + *last_card as f32 * 95.;
    let room = (1280. - 40. - 135. * columns as f32 - 152.) / 3.;
    ((room - 13.) / (right - 13.)).min(1.)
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
        partners.push(Gain::read(
            m,
            Unit {
                id,
                name,
                level: half(s, 0x64),
                ..Default::default()
            },
            gauge,
        )?);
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
            2..=8 => {
                // The entrance runs for 17 ticks before the same counter
                // starts revealing items. The last partner can still be moving.
                let entrance = match phase {
                    2 => m.plain_read32(p + 0x437c)?.min(17) as u8,
                    3 => 17 + m.plain_read32(p + 0x437c)?.min(4) as u8,
                    _ => 21,
                };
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
                    stock.push(Gain::read(m, unit, meter)?);
                }
                let partners = reserve_partners(m, root, p).unwrap_or_default();
                (!stock.is_empty() || !partners.is_empty()).then_some(Self::Stock {
                    entrance,
                    rewards: if phase == 2 {
                        Vec::new()
                    } else {
                        rewards(m, p, phase)?
                    },
                    last_card: slots[24..27]
                        .iter()
                        .rposition(|&slot| slot < 24)
                        .map_or(0, |i| i + 1),
                    entries: stock,
                    partners,
                })
            }
            19 => Some(Self::Points(m.plain_read32(root + 0x2db8)?)),
            10..=17 | 20 => {
                let n = m.plain_read32(p + 0x74c0)?;
                if n >= 37 {
                    return None;
                }
                let slot = m.plain_read32(p + 0x442c + n * 0x150)? as u8;
                if !(matches!(slot, 0..=23) && phase != 20
                    || matches!(slot, 25..=36) && phase == 20)
                {
                    return None;
                }
                // The status strip is authoritative even in the short
                // interval between a skill being shown and being saved.
                // Unrevealed skills contribute their element, never a name.
                let status = m.plain_read32(0x588fe8)?;
                if !(0x100000..0x40000000).contains(&status) {
                    return None;
                }
                let mut list = crate::database::status_tab(m, status, 3)?;
                if slot < 24 {
                    stage_skills(m, status, &mut list)?;
                } else {
                    // Partner abilities have no MP gauge.
                    list.skills.clear();
                }
                list.learnable = crate::inventory::learnable(m, status)?;
                Some(Self::Level { slot, list })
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
// On evolution (previous result state 13) discarded skills are offered
// again in sequence. The first one occupies the head of the future-skill
// queue. Ordinary level-ups also stage a separate skill at +0x5cc.
fn offered(s: &[u8; 0x78], from_queue: bool) -> Option<u16> {
    let offset = if from_queue { 0x20 } else { 0x30 };
    let id = crate::data::half(s, offset);
    (!matches!(id, 0 | 0xffff)).then_some(id)
}

#[test]
fn evolution_and_level_up_have_distinct_pending_skills() {
    let mut s = [0; 0x78];
    s[0x20] = 157;
    s[0x22] = 19;
    assert_eq!(offered(&s, true), Some(157));
    assert_eq!(offered(&s, false), None);
    s[0x20] = 19;
    s[0x30] = 101;
    assert_eq!(offered(&s, true), Some(19));
    assert_eq!(offered(&s, false), Some(101));
}

// The status widget already has the new species during evolution. The
// party's learned ranks do not yet include the pending skill.
fn stage_skills(m: &Memory, status: u32, list: &mut crate::inventory::List) -> Option<()> {
    let species = m.plain_read32(status.checked_add(0x598)?)? as u16;
    list.skills = list
        .entries
        .iter()
        .map(|entry| {
            // Passives have no active-skill table row. The result sheet
            // explicitly shows zero MP for them.
            if entry.id >= 401 && entry.id != u16::MAX {
                return crate::inventory::SkillInfo {
                    cost: Some(0),
                    ..Default::default()
                };
            }
            if species == u16::MAX {
                return crate::status::skill(m, Some(-1), entry.id);
            }
            crate::inventory::preview_skill(m, species, entry.id).unwrap_or_default()
        })
        .collect();
    Some(())
}

// A story event can offer a skill to the protagonist outside a battle.
// The skill sheet owns input, then waits for the discard question.
fn story_phase(task: u32, origin: u32, owner: u32, count: u32) -> Option<bool> {
    if origin != 0x20 || !(2..=9).contains(&count) || owner != (count << 16) | 0xffff {
        return None;
    }
    match task {
        7 => Some(true),
        10 => Some(false),
        _ => None,
    }
}

#[test]
fn story_skill_is_bound_to_the_active_hero_sheet() {
    let hero = 0x0007_ffff;
    assert_eq!(story_phase(7, 32, hero, 7), Some(true));
    assert_eq!(story_phase(10, 32, hero, 7), Some(false));
    assert_eq!(story_phase(7, 32, 0x0009_ffff, 9), Some(true));
    assert_eq!(story_phase(7, 32, 0x0007_0000, 7), None);
    assert_eq!(story_phase(7, 3, hero, 7), None);
    assert_eq!(story_phase(12, 32, hero, 7), None);
    assert_eq!(story_phase(7, 32, hero, 6), None);
}

fn result_phase(m: &Memory, p: u32) -> Option<(bool, bool)> {
    if !(0x100000..0x40000000).contains(&p) {
        return None;
    }
    if m.plain_read32(p + 0x4364)? != 15 {
        return None;
    }
    let evolution = m.plain_read32(p + 0x4368)? == 13;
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
    Some((phase == 6, evolution))
}

/// The sheet stages a copy. The persistent roster still has the previous skills.
pub fn replacement(m: &Memory) -> Option<crate::inventory::List> {
    use crate::inventory::{skill_icon, Entry, List};
    let p = m.plain_read32(ROOT)?;
    let status = m
        .plain_read32(0x588fe8)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    let story = p == 0;
    let (ready, from_queue) = if story {
        let ready = story_phase(
            m.plain_read32(status + 0x518)?,
            m.plain_read32(status + 0x520)?,
            m.plain_read32(status + 0x598)?,
            m.plain_read32(status + 0x608)?,
        )?;
        (ready, true)
    } else {
        result_phase(m, p)?
    };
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
        let skill = if new { offered(&s, from_queue)? } else { skill };
        if skill == 0 || skill == 0xffff || (new && i + 1 != count as usize) {
            return None;
        }
        entries.push(Entry {
            marker: Default::default(),
            id: skill,
            name: battle::skill_name(m, skill),
            icon: skill_icon(m, skill),
            ..Default::default()
        });
    }
    let pending = count == 9 || crate::data::half(&s, 2 * (count as usize - 1)) == 0;
    if story && !pending {
        return None;
    }
    let mut list = List {
        mode: REPLACE,
        heading: if pending {
            crate::i18n::SELECT_SKILL_TO_FORGET
        } else {
            crate::i18n::SKILLS
        }
        .into(),
        entries,
        row: row as u8,
        total: count as u16,
        ready,
        confirming: story && !ready,
        learnable: if pending {
            (1..8)
                .map(|i| crate::data::half(&s, 0x20 + 2 * i))
                .filter(|id| !matches!(id, 0 | 0xffff))
                .map(|id| skill_icon(m, id))
                .collect()
        } else {
            vec![]
        },
        help: crate::menu::help(m),
        secondary: if pending {
            vec![crate::i18n::NEW_SKILL.into()]
        } else {
            vec![]
        },
        ..Default::default()
    };
    stage_skills(m, status, &mut list)?;
    Some(list)
}
