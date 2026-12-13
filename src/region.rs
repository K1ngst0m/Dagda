//! Region maps have a separate atlas and discovery bits in the save.
//! Local floor cells may still belong to the previous map during a switch.
use crate::data::{half, table, text};
use crate::game::{word, words};
use crate::map::Marker;
use zakuro_core::memory::Memory;
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Region {
    pub area: String,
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
// Tokyo uses a world-space projection, separate from the local room
// origins. The two scale factors are the f32 constants in the mapper.
fn tokyo(x: f32, z: f32) -> Option<(i32, i32)> {
    let u = (x + 25400.) * f32::from_bits(0x3c8b05b8);
    let v = (z + 16400.) * f32::from_bits(0x3c8a55a6);
    (u.abs() < 65536. && v.abs() < 65536.).then_some((u as i32, v as i32))
}
pub fn position(m: &Memory) -> Option<(i32, i32)> {
    let actor = m.plain_read32(0x581288)?;
    let pos = words::<12>(m, actor.checked_add(0x1c)?)?;
    tokyo(f32::from_bits(word(&pos, 0)), f32::from_bits(word(&pos, 8)))
}

// MapNextPoint gives every temple the same quest title. MapYuka has
// the individual place names in nested rectangles, landmark first,
// then neighborhood. Test the site pin, not the offset quest arrow.
fn site_bounds(row: &[u8; 24]) -> Option<(i32, i32, i32, i32)> {
    let coord = |i| half(row, i) as i16 as f32;
    let (l, t) = tokyo(coord(4), coord(8))?;
    let (r, b) = tokyo(coord(10), coord(12))?;
    Some((l, t, r, b))
}

fn site_names(m: &Memory, markers: &[Marker]) -> Option<Vec<(u8, u8, String)>> {
    let mut sites: Vec<_> = markers.iter().filter(|p| p.kind == 7119).collect();
    let mut out = Vec::new();
    if sites.is_empty() {
        return Some(out);
    }
    let areas = table(m, 44, 0).filter(|t| t.stride == 24)?;
    let names = table(m, 44, 2).filter(|t| t.stride == 32)?;
    for i in 0..areas.count.min(8192) {
        let addr = areas.base + areas.stride * i;
        // Tokyo (101), any section, area-name rectangle (6).
        if m.plain_read32(addr)? & 0xff00ff != (101 | (6 << 16)) {
            continue;
        }
        let row = words::<24>(m, addr)?;
        let index = u32::from(half(&row, 18));
        if index == 0 || index >= names.count {
            continue;
        }
        let (l, t, r, b) = site_bounds(&row)?;
        sites.retain(|p| {
            if !(l..=r).contains(&p.x) || !(t..=b).contains(&p.y) {
                return true;
            }
            let Some(bytes) = words::<32>(m, names.base + names.stride * index) else {
                return true;
            };
            let name = text(&m.text_codec, &bytes);
            if name.is_empty() {
                return true;
            }
            out.push((p.cat, p.index, name));
            false
        });
        if sites.is_empty() {
            break;
        }
    }
    Some(out)
}

fn order_goals(markers: &mut [Marker], locations: &[(u8, u8, String)]) {
    markers.sort_by_key(|p| {
        if p.kind == 7122 {
            locations
                .iter()
                .position(|s| (s.0, s.1) == (p.cat, p.index))
                .unwrap_or(usize::MAX)
        } else {
            usize::MAX
        }
    });
}

impl Region {
    pub fn read(m: &Memory, id: u32, base: u32, markers: &mut Vec<Marker>) -> Option<Self> {
        let save = m.plain_read32(0x57f69c)?;
        let names = m.plain_read32(save.checked_add(0x5384)?)? & 255 != 0;
        let visible = cells(id, &words::<24>(m, save.checked_add(0x4c24)?)?);
        let sites = if id == 101 {
            site_names(m, markers).unwrap_or_default()
        } else {
            vec![]
        };
        let mut locations = vec![];
        let mut paired = Vec::new();
        if let Some(t) = table(m, 73, 0).filter(|v| v.stride == 76) {
            for i in 0..t.count.min(512) {
                let at = t.base + i * t.stride;
                if m.plain_read32(at + 44)? >> 16 != id {
                    continue;
                }
                let r = words::<76>(m, at)?;
                let name = if let Some(site) = sites
                    .iter()
                    .find(|&&(cat, index, _)| (cat, index) == (r[70], r[71]))
                {
                    if markers
                        .iter()
                        .any(|p| p.kind == 7122 && (p.cat, p.index) == (r[68], r[69]))
                    {
                        paired.push((site.0, site.1));
                    }
                    site.2.clone()
                } else {
                    text(&m.text_codec, &r[8..40])
                };
                for j in [68, 70, 72] {
                    if r[j] == 0 || r[j + 1] == 0 || name.is_empty() {
                        continue;
                    }
                    locations.push((r[j], r[j + 1], name.clone()))
                }
            }
        }
        // The objective's entry comes before its site in MapNextPoint.
        // Preserve that order for Goal regardless of which markers
        // currently fit on the guest display.
        if !paired.is_empty() {
            markers.retain(|p| p.kind != 7119 || !paired.contains(&(p.cat, p.index)));
            order_goals(markers, &locations);
        }
        let layer = m.plain_read32(save.checked_add(0x5388)?)? as u8;
        Some(Self {
            area: text(&m.text_codec, &words::<64>(m, base + 0x205ac)?),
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
    fn goal_follows_quest_order_and_skips_an_absent_site() {
        let marker = |index, kind| super::Marker {
            index,
            kind,
            cat: 179,
            x: 0,
            y: 0,
            sprite: None,
        };
        let mut pins = [
            marker(55, 7119),
            marker(76, 7122),
            marker(78, 7122),
            marker(80, 7122),
        ];
        let entries = [80, 78, 76].map(|i| (179, i, String::new()));
        super::order_goals(&mut pins, &entries);
        assert_eq!(pins.each_ref().map(|p| p.index), [80, 78, 76, 55]);
        pins[1..].reverse();
        super::order_goals(&mut pins[1..], &entries);
        assert_eq!(pins[1].index, 78);
    }
    #[test]
    fn tokyo_travel() {
        assert_eq!(super::tokyo(45., -3068.), Some((431, 225)));
        assert_eq!(super::tokyo(-168.8, -4814.2), Some((428, 195)));
        assert_eq!(super::tokyo(f32::NAN, 0.), None);
    }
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
