//! Region maps have a separate atlas and discovery bits in the save.
//! Local floor cells may still belong to the previous map during a switch.
use crate::data::{table, text};
use crate::game::words;
use zakuro_core::memory::Memory;
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Region {
    pub names: bool,
    pub visible: Vec<(i32, i32)>,
    pub locations: Vec<(u8, u8, String)>,
    pub layer: u8,
}
fn cells(id: u32, d: &[u8]) -> Vec<(i32, i32)> {
    let (start, cols, rows) = if id == 101 {
        (0, 10, 14)
    } else {
        ((id as usize - 101) * 8, 5, 7)
    };
    (0..cols * rows)
        .filter(|&i| d[start + i / 8] & (1 << (i % 8)) != 0)
        .map(|i| (((i % cols) * 64) as i32, ((i / cols) * 64) as i32))
        .collect()
}
impl Region {
    pub fn read(m: &Memory, id: u32) -> Option<Self> {
        let save = m.plain_read32(0x57f69c)?;
        let names = m.plain_read32(save.checked_add(0x5384)?)? & 255 != 0;
        let visible = cells(id, &words::<24>(m, save.checked_add(0x4c24)?)?);
        let mut locations = vec![];
        if let Some(t) = table(m, 73, 0).filter(|v| v.stride == 76) {
            for i in 0..t.count.min(512) {
                let at = t.base + i * t.stride;
                if m.plain_read32(at + 44)? >> 16 != id {
                    continue;
                }
                let r = words::<76>(m, at)?;
                let name = text(&r[8..40]);
                for j in [68, 70, 72] {
                    if r[j] == 0 || r[j + 1] == 0 || name.is_empty() {
                        continue;
                    }
                    locations.push((r[j], r[j + 1], name.clone()))
                }
            }
        }
        let layer = m.plain_read32(save.checked_add(0x5388)?)? as u8;
        Some(Self {
            names,
            visible,
            locations,
            layer,
        })
    }
    pub fn name(&self, cat: u8, index: u8, kind: u16) -> &str {
        if kind == 7130 {
            return "";
        }
        self.locations
            .iter()
            .find(|&&(a, b, _)| cat == a && index == b)
            .map_or("", |v| v.2.as_str())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn discovery_bit_order() {
        let mut bits = [0u8; 24];
        bits[2..5].copy_from_slice(&[1, 14, 56]);
        let cells = super::cells(101, &bits);
        assert_eq!(cells.len(), 7);
        assert!(cells.contains(&(384, 64)) && cells.contains(&(320, 128)));
        bits[8] = 1;
        assert_eq!(super::cells(102, &bits), [(0, 0)]);
        assert!(super::cells(103, &bits).is_empty());
    }
}
