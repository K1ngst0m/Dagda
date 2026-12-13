//! Read the in-memory game tables, including replacements already loaded by RomFS.
use crate::game::{word, words};
use serde::Serialize;
use zakuro_core::memory::Memory;

pub fn half(s: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(s[i..i + 2].try_into().unwrap())
}
pub fn text(data: &[u8]) -> String {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    let utf8 = std::str::from_utf8(&data[..end]);
    let s = match utf8 {
        Ok(valid) => std::borrow::Cow::Borrowed(valid),
        Err(_) => {
            encoding_rs::SHIFT_JIS
                .decode_without_bom_handling(&data[..end])
                .0
        }
    };
    s.replace(['\n', '\r'], " ")
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '\u{3000}' => ' ',
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            other if utf8.is_err() => crate::mods::charset::decode(other),
            other => other,
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

pub struct Table {
    pub base: u32,
    pub count: u32,
    pub stride: u32,
}
pub fn table(m: &Memory, slot: u32, section: u32) -> Option<Table> {
    if slot >= 80 || section >= 256 {
        return None;
    }
    let desc = words::<16>(m, 0x5e2214 + 16 * slot)?;
    let file = word(&desc, 4);
    let end = file.checked_add(word(&desc, 8))?;
    let header = words::<12>(m, file)?;
    if &header[..4] != b"TBCR" || section >= word(&header, 8) {
        return None;
    }
    let delta = m.plain_read32(file.checked_add(12 + 4 * section)?)?;
    let start = file.checked_add(word(&header, 4))?.checked_add(delta)?;
    let info = words::<16>(m, start)?;
    let base = start.checked_add(16)?;
    let size = word(&info, 4);
    let stride = word(&info, 8);
    if &info[..4] != b"TBL1" || stride == 0 || base.checked_add(size)? > end {
        return None;
    }
    Some(Table {
        base,
        count: size / stride,
        stride,
    })
}

// The area lookup at 0x2b7af0 substitutes a title literal for the two
// observation platforms. A save slot can refer to either floor while
// the active mapper belongs to a different location.
fn sky_platform(kind: u16, sub: u16) -> bool {
    kind == 10 && matches!(sub, 9 | 10)
}

pub fn place(m: &Memory, kind: u16, sub: u16) -> String {
    if kind == 0 {
        return String::new();
    }
    let kind = if (200..300).contains(&kind) {
        203
    } else {
        kind
    };
    let mut names = Vec::new();
    if let Some(t) = table(m, 0x2e, 2) {
        for i in 0..t.count.min(4096) {
            let Some(row) = words::<0x24>(m, t.base + t.stride * i) else {
                break;
            };
            let id = half(&row, 32);
            if id == u16::MAX {
                break;
            }
            if id == kind {
                let platform = sky_platform(kind, sub)
                    .then(|| words::<20>(m, 0x2b7bb8))
                    .flatten();
                names.push(text(
                    platform
                        .as_ref()
                        .map_or(&row[..32], |label| label.as_slice()),
                ));
                break;
            }
        }
    }
    if kind == 24 && sub < 12 {
        if let Some(p) = m
            .plain_read32(0x532210 + sub as u32 * 4)
            .and_then(|a| words::<64>(m, a))
        {
            names.push(text(&p));
        }
    } else if kind < 102 {
        for i in 0..999 {
            let row = 0x582364 + i * 0x5c;
            let Some(id) = m.plain_read32(row) else { break };
            if id == u32::MAX {
                break;
            }
            if id == kind as u32 && m.plain_read32(row + 4) == Some(sub as u32) {
                if let Some(label) = words::<64>(m, row + 0x1c) {
                    names.push(text(&label))
                }
                break;
            }
        }
    }
    names.retain(|n| !n.is_empty());
    if names.is_empty() {
        format!("Area {kind:03} / {sub:02}")
    } else {
        names.join(" ")
    }
}

pub fn difficulty(m: &Memory, id: u8) -> Option<String> {
    let t = table(m, 0x36, 0)?;
    difficulty_label(&words::<96>(m, t.base)?, id)
}
pub fn difficulty_label(bytes: &[u8], id: u8) -> Option<String> {
    let offset = 0x1e + 12 * [2usize, 1, 3, 0, 4].get(id as usize)?;
    let name = text(bytes.get(offset..offset + 12)?);
    (!name.is_empty()).then_some(name)
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub place: String,
    pub seconds: u32,
    pub level: u16,
    pub difficulty: String,
    pub cycle: u16,
    pub valid: bool,
}
impl Slot {
    pub fn read(m: &Memory, header: &[u8]) -> Self {
        let name = text(&header[..18]);
        let level = half(header, 0x64);
        let valid = !name.is_empty() && !name.contains('\u{fffd}') && (1..=999).contains(&level);
        Self {
            name,
            place: place(m, half(header, 0x58), half(header, 0x5a)),
            seconds: word(header, 0x50),
            level,
            difficulty: difficulty(m, header[0x63]).unwrap_or_default(),
            cycle: half(header, 0x66),
            valid,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sky_tower_name_only_applies_to_observation_platforms() {
        assert!(sky_platform(10, 9));
        assert!(sky_platform(10, 10));
        assert!(!sky_platform(10, 8));
        assert!(!sky_platform(10, 11));
        assert!(!sky_platform(9, 10));
    }
    #[test]
    fn decode_width_and_zero_termination() {
        assert_eq!(
            text(&[0x82, 0x60, 0x82, 0x81, 0x81, 0x40, 0x82, 0x50, 0, 0xff]),
            "Aa 1"
        );
    }
}
