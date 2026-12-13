//! The party selector remains alive during inspection. Its selected unit
//! is not the active cursor while a status tab or skill editor has focus.
use crate::{
    battle::skill_name,
    data::half,
    database::{self, grid},
    game::{word, words},
    inventory::{self, Entry, List},
    menu::help,
};
use zakuro_core::memory::Memory;
pub const EQUIPMENT: u8 = 150;
pub const HERO: u8 = 151;
pub const DEMON: u8 = 152;
pub const ORDER: u8 = 153;
pub const QUICK: u8 = 156;
pub const VIEW_HERO: u8 = 157;

fn skill(m: &Memory, user: Option<i16>, id: u16) -> inventory::SkillInfo {
    let base = inventory::base_cost(m, id).unwrap_or_default();
    let cost = if base == 0 {
        0
    } else {
        user.and_then(|idx| inventory::skill_cost(m, idx, id))
            .unwrap_or(i32::from(base))
    };
    inventory::SkillInfo {
        rank: user
            .and_then(|u| inventory::skill_rank(m, u, id))
            .unwrap_or_default(),
        cost: Some(cost as u32),
        caster: None,
    }
}
fn ordering(m: &Memory, status: u32, save: u32) -> Option<List> {
    let work = words::<0xc0>(m, status + 0x24ac)?;
    let count = word(&work, 0x40);
    let current = word(&work, 0x74);
    let pinned = word(&work, 0x48);
    if !(1..=8).contains(&count) || current > count || word(&work, 0x70) != count + 1 {
        return None;
    }
    // The quick order editor for the hero supplies no party pointer.
    // Its displayed costs are the base costs in the skill table.
    let slot = match word(&work, 0x50).checked_sub(save).unwrap_or(u32::MAX) {
        0x90 => Some(-1),
        x if x >= 0xf4 && (x - 0xf4) % 0x12c == 0 && (x - 0xf4) / 0x12c < 24 => {
            Some(((x - 0xf4) / 0x12c) as i16)
        }
        _ => None,
    };
    let mut list = grid(ORDER, "Change Skill Order", count + 1, 0, current);
    for i in 0..count {
        let id = half(&work, 8 * i as usize);
        // Unassigned, unlocked slots remain selectable move targets.
        let mut e = if matches!(id, 0 | 0xffff) {
            list.skills.push(Default::default());
            Entry {
                name: "– – –".into(),
                ..Default::default()
            }
        } else {
            list.skills.push(skill(m, slot, id));
            Entry {
                id,
                name: skill_name(m, id),
                icon: inventory::skill_icon(m, id),
                ..Default::default()
            }
        };
        if i == pinned {
            e.detail = "Move".into()
        }
        list.entries.push(e)
    }
    list.entries.push(Entry {
        name: "End".into(),
        ..Default::default()
    });
    list.help = help(m);
    list.ready = word(&work, 0xb8) == 1;
    Some(list)
}
pub fn party(m: &Memory) -> Option<List> {
    let p = m
        .plain_read32(0x588fe8)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    let save = m
        .plain_read32(0x57f69c)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    let id = m.plain_read32(p + 0x598)? as u16;
    match m.plain_read32(p + 0x518)? {
        0x1f => ordering(m, p, save),
        0x18 => database::status_tab(m, p, 5),
        0x13 => {
            let row = m.plain_read32(p + 0x69c)?;
            if row >= 7 {
                return None;
            }
            let mut list = grid(EQUIPMENT, "Equipment", 7, 0, row);
            list.entries = inventory::equipment(m)?;
            for (i, e) in list.entries.iter_mut().enumerate() {
                e.detail = [
                    "Weapon",
                    "Gun",
                    "Ammo",
                    "Headgear",
                    "Armor",
                    "Legs",
                    "Accessory",
                ][i]
                    .into();
            }
            list.help = help(m);
            Some(list)
        }
        3 => {
            let mut list = database::status_tab(m, p, 3)?;
            let hero = id == u16::MAX;
            let user = if hero {
                Some(-1)
            } else {
                (0..24i16).find(|i| {
                    m.plain_read32(save + 0xf4 + 0x12c * (*i as u32) + 0x60)
                        .is_some_and(|w| w >> 16 == u32::from(id))
                })
            };
            list.mode = if hero { HERO } else { DEMON };
            list.skills = list.entries.iter().map(|e| skill(m, user, e.id)).collect();
            if !hero {
                list.learnable = inventory::learnable(m, p)?;
            }
            Some(list)
        }
        _ => None,
    }
}
