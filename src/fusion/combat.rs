//! Demon Fusion Lite uses the party selector and a temporary status sheet.
//! There is no Cathedral menu or inheritance editor during combat.
use super::{word, words, List, Memory};

const FIRST: u8 = 27;
pub const PLACE: u8 = 29;
pub const SKILLS: u8 = 166;

pub fn picking(mode: u8) -> bool {
    (FIRST..=PLACE).contains(&mode)
}

fn panel(m: &Memory, state: u32) -> Option<u32> {
    let p = m
        .plain_read32(0x57f268)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    (m.plain_read32(p + 0x1c)? == state && m.plain_read32(p + 0x28)? == 7).then_some(p)
}

fn materials(data: &[u8; 12]) -> Option<(u8, [u16; 2])> {
    let count = word(data, 8);
    if count > 2 {
        return None;
    }
    let mut ids = [0; 2];
    for (i, id) in ids.iter_mut().enumerate() {
        let value = word(data, 4 * i);
        if i < count as usize {
            if !(1..=0x500).contains(&value) {
                return None;
            }
            *id = value as u16;
        } else if value != u32::MAX {
            return None;
        }
    }
    Some((FIRST + count as u8, ids))
}

pub fn picker(m: &Memory) -> Option<(u8, [u16; 2])> {
    let p = panel(m, 8)?;
    materials(&words::<12>(m, p + 0xe7c)?)
}

pub fn preview(m: &Memory) -> Option<List> {
    let p = panel(m, 11)?;
    if m.plain_read32(p + 0x24)? != 23 || m.plain_read32(p + 0xe84)? != 2 {
        return None;
    }
    let status = m
        .plain_read32(0x588fe8)
        .filter(|p| (0x100000..0x40000000).contains(p))?;
    let key = m.plain_read32(status + 0x598)?;
    match key >> 16 {
        5 => {
            let mut profile = crate::database::status_tab(m, status, 5)?;
            profile.mode = super::BIO;
            Some(profile)
        }
        6 => {
            let slots = words::<16>(m, status + 0x59c)?;
            let n = m.plain_read32(status + 0x608)?;
            let row = m.plain_read32(status + 0x60c)?;
            if n > 8 || row >= n {
                return None;
            }
            let mut preview = super::skills(m, key as u16, &slots, n as usize, row, 0, false)?;
            preview.mode = SKILLS;
            // This status sheet explicitly displays 0 MP for passive abilities.
            for (entry, info) in preview.entries.iter().zip(&mut preview.skills) {
                if entry.id >= 401 {
                    info.cost = Some(0);
                }
            }
            preview.learnable = crate::inventory::learnable(m, status)?;
            Some(preview)
        }
        _ => None,
    }
}

#[test]
fn battle_fusion_tracks_both_species_independently_of_party_order() {
    let mut data = [0xff; 12];
    data[8..].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(materials(&data), Some((FIRST, [0, 0])));
    data[0..4].copy_from_slice(&155u32.to_le_bytes());
    data[8] = 1;
    assert_eq!(materials(&data), Some((FIRST + 1, [155, 0])));
    data[4..8].copy_from_slice(&606u32.to_le_bytes());
    data[8] = 2;
    assert_eq!(materials(&data), Some((PLACE, [155, 606])));
    data[8] = 3;
    assert_eq!(materials(&data), None);
    assert_eq!(materials(&[0; 12]), None);
}
