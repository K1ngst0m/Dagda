//! Battle UI state from the active command object and the live player/stock records.
use crate::{
    data::{half, table, text},
    game::{word, words},
};
use serde::Serialize;
use zakuro_core::memory::Memory;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Unit {
    pub name: String,
    pub id: u16,
    pub portrait: u16,
    pub level: u16,
    pub hp: u16,
    pub max_hp: u16,
    pub mp: u16,
    pub max_mp: u16,
    pub skills: Vec<u16>,
}

// Status portraits use the model field, not the demon id. Slot zero is the player.
pub fn demon_model(m: &Memory, id: u16) -> Option<u16> {
    Some(m.plain_read32(demon_record(m, id)? + 0x9c)? as u16)
}
pub fn demon_record(m: &Memory, id: u16) -> Option<u32> {
    let t = table(m, 0, 0)?;
    if t.stride != 0xb4 {
        return None;
    }
    let mut low = 0;
    let mut high = t.count;
    while low < high {
        let mid = low + (high - low) / 2;
        let row = t.base + mid * t.stride;
        match (m.plain_read32(row)? as u16).cmp(&id) {
            std::cmp::Ordering::Equal => return Some(row),
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Less => low = mid + 1,
        }
    }
    None
}
pub fn demon_name(m: &Memory, id: u16) -> Option<String> {
    let t = table(m, 1, 1)?;
    if t.stride != 32 || id as u32 >= t.count {
        return None;
    }
    let s = text(&words::<32>(m, t.base + t.stride * id as u32)?);
    (!s.is_empty()).then_some(s)
}
pub fn skill_name(m: &Memory, id: u16) -> String {
    let p = m.plain_read32(0x57f7d4 + id as u32 * 4).unwrap_or(0);
    let s = words::<68>(m, p & !3)
        .map(|bytes| text(&bytes[(p & 3) as usize..]))
        .unwrap_or_default();
    if s.is_empty() {
        format!("Skill {id}")
    } else {
        s
    }
}
pub fn unit(m: &Memory, root: u32, index: i16) -> Option<Unit> {
    let hero = index == -1;
    let at = match index {
        -1 => root.checked_add(0x90)?,
        0..=23 => root.checked_add(0xf4 + index as u32 * 0x12c)?,
        _ => return None,
    };
    let s = words::<0x68>(m, at)?;
    let id = if hero { 0 } else { half(&s, 0x62) };
    let level = half(&s, if hero { 0x62 } else { 0x64 });
    if (!hero && id == 0) || !(1..=999).contains(&level) {
        return None;
    }
    Some(Unit {
        name: if hero {
            text(&s[0x4c..0x5e])
        } else {
            demon_name(m, id).unwrap_or_else(|| format!("#{id}"))
        },
        level,
        id,
        portrait: if hero {
            0
        } else {
            demon_model(m, id)
                .and_then(|v| v.checked_add(1))
                .unwrap_or(u16::MAX)
        },
        hp: half(&s, 0x2a),
        max_hp: half(&s, 0x1c).max(half(&s, 0x0e)),
        mp: half(&s, 0x2c),
        max_mp: half(&s, 0x1e).max(half(&s, 0x10)),
        skills: (0..8)
            .map(|i| half(&s, 0x34 + i * 2))
            .filter(|id| *id != 0 && *id != 0xffff)
            .collect(),
    })
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Battle {
    pub mode: u8,
    pub actor: u8,
    pub party: [Option<Unit>; 4],
    pub partner: Option<Unit>,
    pub impacts: [i32; 5],
    pub rows: Vec<String>,
    pub row: u8,
    pub cost: u32,
    pub skill: Option<String>,
    pub offset: u16,
    pub total: u16,
}
// The battle controller retains pre-hit health separately from the save.
// Its five effect slots include the partner. The displayed amount can
// exceed remaining health on a lethal hit or the healing cap.
fn impact(old: u16, new: u16, shown: u32) -> i32 {
    if old == u16::MAX || !(1..=99999).contains(&shown) {
        return 0;
    }
    match old.cmp(&new) {
        std::cmp::Ordering::Greater => -(shown as i32),
        std::cmp::Ordering::Less => shown as i32,
        std::cmp::Ordering::Equal => 0,
    }
}
fn partner(m: &Memory, save: u32, id: u16) -> Option<Unit> {
    if id == 0 || id == u16::MAX {
        return None;
    }
    for i in 0..12 {
        let ptr = save.checked_add(0x1e68 + i * 0x134)?;
        if u32::from(id) != m.plain_read32(ptr.checked_add(0x60)?)? >> 16 {
            continue;
        }
        let s = words::<0x68>(m, ptr)?;
        let max_hp = half(&s, 0x0e).max(half(&s, 0x1c));
        if max_hp == 0 {
            return None;
        }
        return Some(Unit {
            name: demon_name(m, id)?,
            id,
            level: half(&s, 0x64),
            hp: half(&s, 0x2a),
            max_hp,
            ..Default::default()
        });
    }
    None
}
impl Battle {
    pub fn visible(&self) -> bool {
        !self.rows.is_empty()
            || (self.party.iter().any(Option::is_some)
                && matches!(self.mode, 1..=25 | 28..=32 | 34 | 41 | 45))
    }
    fn read_effects(&mut self, m: &Memory, save: u32) -> Option<()> {
        let hud = m.plain_read32(0x57a9c8)?;
        let fx = words::<0x158>(m, hud.checked_add(0x699c)?)?;
        self.partner = partner(m, save, half(&fx, 0x154));
        for (i, unit) in self
            .party
            .iter()
            .chain(std::iter::once(&self.partner))
            .enumerate()
        {
            if let Some(u) = unit.as_ref().filter(|_| fx[i] != 0) {
                self.impacts[i] = impact(half(&fx, 0x11a + i * 2), u.hp, word(&fx, 12 + i * 4));
            }
        }
        Some(())
    }

    pub fn read(m: &Memory, ptr: u32) -> Option<Self> {
        let root = m.plain_read32(0x57f69c)?;
        // The target party cursor lies beyond the fourth list, at +0x424.
        let cmd = words::<{ 0x3dc + 0x48 + 4 }>(m, ptr.checked_add(0x3800)?)?;
        let slots = words::<12>(m, ptr.checked_add(0x4210)?)?;
        let actor = word(&cmd, 0x90) as usize;
        let mode = u8::try_from(word(&cmd, 0x7c)).ok()?;
        if actor > 4 || mode > 80 {
            return None;
        }
        let party = std::array::from_fn(|i| unit(m, root, half(&slots, i * 2) as i16));
        let mut b = Battle {
            mode,
            actor: actor as u8,
            party,
            ..Default::default()
        };
        b.read_effects(m, root);
        // The fifth actor is the partner. The command object keeps this
        // index throughout the subsequent enemy phase, with no input grid.
        if actor == 4 {
            return Some(b);
        }
        let list = &cmd[0xbc + actor * 100..];
        let grid = &cmd[0x24c..];
        let selected = word(grid, 0x20).saturating_add(word(grid, 0x24));
        let skill_count = word(grid, 0x10);
        let skills = || {
            let mut rows = vec!["Attack".to_owned()];
            if let Some(u) = &b.party[actor] {
                if actor == 0 && skill_count as usize == u.skills.len() + 2 {
                    rows.push("Shoot".into());
                }
                rows.extend(u.skills.iter().map(|&id| skill_name(m, id)));
            }
            rows
        };
        match mode {
            1 => {
                let count = word(list, 0x38);
                b.row = word(list, 0x48) as u8;
                let entries: &[&str] = match (actor, count) {
                    (0, 6) => &["Skill", "Item", "Talk", "Swap", "Flee", "Next"],
                    (_, 4) => &["Skill", "Swap", "Flee", "Next"],
                    _ => &[],
                };
                b.rows = entries.iter().map(|s| s.to_string()).collect();
            }
            8 => {
                b.rows = skills();
                b.row = selected as u8;
                if b.rows.len() != skill_count as usize {
                    b.rows.clear()
                }
                b.cost = (m.plain_read32(ptr.checked_add(0x3c9c)?)? as i32)
                    .saturating_neg()
                    .clamp(0, 9999) as u32;
            }
            10 => {
                let g = &cmd[0x314..];
                let start = word(g, 0x24);
                let total = word(g, 0x1c);
                if total > 124 || start >= total {
                    return None;
                }
                b.row = word(g, 0x20) as u8;
                b.offset = start as u16;
                b.total = total as u16;
                for i in start..(start + word(g, 0x18).min(10)).min(total) {
                    let addr = ptr.checked_add(0x3ca8 + i * 2)?;
                    let id = half(&words::<4>(m, addr & !3)?, (addr & 2) as usize);
                    let row = crate::inventory::item(m, id)?;
                    b.rows.push(format!("{}     {}", row.name, row.detail));
                }
            }
            12 => {
                let g = &cmd[0x378..];
                b.row = word(g, 0x20) as u8;
                let unlocked = m.plain_read32(root.checked_add(0x2d6c)?)?;
                for (bit, label) in [(14, "Scout"), (18, "Fundraise"), (19, "Trade")] {
                    if unlocked & (1 << bit) != 0 {
                        b.rows.push(label.into());
                    }
                }
                if word(g, 0x1c) as usize != b.rows.len() {
                    b.rows.clear();
                }
            }
            22 | 34 | 45 => {
                b.row = word(&cmd, 0x3dc + 0x48) as u8;
                b.rows = b
                    .party
                    .iter()
                    .map(|u| {
                        u.as_ref()
                            .map_or_else(|| "Empty".to_string(), |u| u.name.clone())
                    })
                    .collect();
            }
            19 => {
                let count = m.plain_read32(ptr.checked_add(0x4850)?)?;
                let mut active = None;
                if (1..=12).contains(&count) {
                    for i in 0..count {
                        let e = words::<64>(m, ptr.checked_add(0x4858 + 64 * i)?)?;
                        if word(&e, 0x3c) == 1 {
                            active = Some(i as u8);
                        }
                        let id = half(&e, 0);
                        b.rows
                            .push(demon_name(m, id).unwrap_or_else(|| format!("#{id}")));
                    }
                }
                if let Some(row) = active {
                    b.row = row
                } else {
                    b.rows.clear()
                }
                if word(list, 0x48) == 0 {
                    b.skill = skills().get(selected as usize).cloned();
                }
            }
            _ => {}
        }
        if let Some(u) = &b.party[actor] {
            if mode == 8 && b.row > 0 {
                let first = skill_count.saturating_sub(u.skills.len() as u32);
                if let Some(&id) = (b.row as u32)
                    .checked_sub(first)
                    .and_then(|i| u.skills.get(i as usize))
                {
                    if let Some(cost) =
                        crate::inventory::skill_cost(m, half(&slots, 2 * actor) as i16, id)
                    {
                        b.cost = cost as u32;
                    }
                }
            }
        }
        if b.row as usize >= b.rows.len() {
            b.rows.clear();
        }
        Some(b)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn signed_display_values_include_overkill_and_overheal() {
        assert_eq!(super::impact(44, 0, 52), -52);
        assert_eq!(super::impact(87, 125, 60), 60);
        assert_eq!(super::impact(87, 87, 60), 0);
        assert_eq!(super::impact(u16::MAX, 1, 8), 0);
    }
}
