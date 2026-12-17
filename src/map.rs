//! Decode automap coverage from the title's source atlas. Layout, discovery
//! state, party position and points of interest come from navigation records.
use crate::{
    data::{half, place},
    game::{word, words},
};
use std::collections::BTreeSet;
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};
use zakuro_fs::Title;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

pub fn decompress(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 17 {
        return None;
    }
    let mut n = (word(bytes, 0) >> 8) as usize;
    let mut stream = bytes[4..].iter().copied().map(usize::from);
    if n == 0 {
        n = word(bytes.get(4..8)?, 0) as usize;
        stream.nth(3)?;
    }
    if n > 32 * 1024 * 1024 {
        return None;
    }
    let mut data = Vec::with_capacity(n);
    while data.len() < n {
        let flags = stream.next()?;
        for k in 0..8 {
            if data.len() >= n {
                break;
            }
            let b = stream.next()?;
            if flags & (128 >> k) == 0 {
                data.push(b as u8);
                continue;
            }
            let (len, tail) = match b >> 4 {
                0 => {
                    let b = (b << 8) + stream.next()?;
                    ((b >> 4) + 17, b & 15)
                }
                1 => {
                    let b = ((b & 15) << 16) + (stream.next()? << 8) + stream.next()?;
                    ((b >> 4) + 273, b & 15)
                }
                len => (len + 1, b & 15),
            };
            let distance = (tail << 8) + stream.next()? + 1;
            if distance > data.len() || len > n - data.len() {
                return None;
            }
            for _ in 0..len {
                data.push(data[data.len() - distance])
            }
        }
    }
    Some(data)
}
pub struct Atlas {
    pub id: u32,
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}
// The travel controller publishes the map before the first field HUD.
// Speculate only on immutable artwork. Coordinates, discovery and the
// choice of which atlas to show still come from the live field record.
#[derive(Default)]
pub struct PendingAtlas {
    requested: Option<u32>,
    worker: Option<std::thread::JoinHandle<Option<Atlas>>>,
}

impl PendingAtlas {
    pub fn prepare(&mut self, system: &zakuro_core::System, current: Option<&Atlas>) {
        if self.worker.as_ref().is_some_and(|job| !job.is_finished()) {
            return;
        }
        let m = &system.memory;
        let Some(base) = m
            .plain_read32(0x587f28)
            .filter(|a| (0x100000..0x40000000).contains(a))
        else {
            return;
        };
        let Some(id) = m.plain_read32(base + 40).filter(|i| (1..100).contains(i)) else {
            return;
        };
        if self.requested == Some(id)
            || current.is_some_and(|a| a.id == id)
            || m.plain_read32(base + 12) != Some(id)
        {
            return;
        }
        self.requested = Some(id);
        self.worker = system.title.as_ref().and_then(|title| {
            let bytes = Atlas::source(title, id)?.into_owned();
            std::thread::Builder::new()
                .name("map atlas".into())
                .spawn(move || Atlas::decode(&bytes, id))
                .ok()
        });
    }

    pub fn take(&mut self, id: u32) -> Option<Atlas> {
        if self.requested != Some(id) || !self.worker.as_ref()?.is_finished() {
            return None;
        }
        self.requested = None;
        self.worker
            .take()?
            .join()
            .ok()
            .flatten()
            .filter(|a| a.id == id)
    }
}

impl Atlas {
    pub fn load(title: &Title, id: u32) -> Option<Self> {
        Self::decode(&Self::source(title, id)?, id)
    }

    fn source(title: &Title, id: u32) -> Option<std::borrow::Cow<'_, [u8]>> {
        if !(1..100).contains(&id) {
            return None;
        }
        let path = format!("tex/stex/automap/am{id:03}.cmp");
        let override_bytes = title
            .layered
            .as_ref()
            .and_then(|l| l.modded_files(|p| p.eq_ignore_ascii_case(&path)).pop());
        if let Some((_, replacement)) = override_bytes {
            return Some(replacement.into());
        }
        let file = title.romfs.as_ref()?.lookup(&path).ok()?;
        Some(title.read_romfs(&file, 0, file.data_size as usize)?.into())
    }

    fn decode(bytes: &[u8], id: u32) -> Option<Self> {
        let data = decompress(bytes)?;
        if data.len() < 128 || &data[0..4] != b"STEX" || word(&data, 20) != 0x8034 {
            return None;
        }
        let (w, h) = (word(&data, 12), word(&data, 16));
        if w == 0 || w > 4096 || h == 0 || h > 4096 {
            return None;
        }
        let tex = data.get(word(&data, 32) as usize..)?;
        if tex.len() < w as usize * h as usize * 2 {
            return None;
        }
        let mut pixels = vec![[0; 4]; (w * h) as usize];
        let format = TextureFormat::Rgba5551;
        if !zakuro_gpu::raster::decode_texture(format, w, h, tex, &mut pixels) {
            for (i, out) in pixels.iter_mut().enumerate() {
                *out = sample_texel(tex, format, w, i as u32 % w, i as u32 / w);
            }
        }
        Some(Self {
            id,
            width: w,
            height: h,
            pixels,
        })
    }
    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if !(0..self.width as i32).contains(&x) || !(0..self.height as i32).contains(&y) {
            return None;
        }
        let p = self.pixels[(y as u32 * self.width + x as u32) as usize];
        (p[3] > 0).then_some(p)
    }
    pub fn path(&self, x: i32, y: i32) -> bool {
        self.pixel(x, y).is_some()
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Room {
    pub cat: u8,
    pub x: i32,
    pub y: i32,
    u: i32,
    v: i32,
    pub w: i32,
    pub h: i32,
    flip_x: bool,
    flip_y: bool,
    pub fog: bool,
}
impl Room {
    fn new(cat: u8, x: i32, y: i32, (u, v, sw, sh): (i32, i32, i32, i32)) -> Option<Self> {
        let (w, h) = (sw & 0x7fff, sh & 0x7fff);
        if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
            return None;
        }
        Some(Self {
            cat,
            x,
            y,
            u,
            v,
            w,
            h,
            flip_x: sw & 0x8000 != 0,
            flip_y: sh & 0x8000 != 0,
            fog: !matches!(cat, 0xbb..=0xbe | 0xa6),
        })
    }

    // The Cosmic Egg reuses passage sprites. Fog cells and camera anchors
    // stay in room coordinates even when both atlas axes run backwards.
    pub fn path(&self, atlas: &Atlas, dx: i32, dy: i32) -> bool {
        if !(0..self.w).contains(&dx) || !(0..self.h).contains(&dy) {
            return false;
        }
        let x = if self.flip_x { self.w - 1 - dx } else { dx };
        let y = if self.flip_y { self.h - 1 - dy } else { dy };
        atlas.path(self.u + x, self.v + y)
    }
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Marker {
    pub index: u8,
    pub cat: u8,
    pub kind: u16,
    pub sprite: Option<(i32, i32, i32, i32)>,
    pub x: i32,
    pub y: i32,
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct MapFeature {
    pub gate: bool,
    pub rect: [i32; 4],
    pub crop: [i32; 4],
}
// The field renderer remains active while collecting relics. The bottom
// help slots switch to B/A and the exploration shortcuts must then go away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum FieldKeys {
    Walking,
    // Scripted crossings allow Mapper and camera control but lock Camp
    // and field attacks until the event starts.
    Story,
    World,
    Confirm,
    Crawl,
    Trap { remaining: u8, effort: u8 },
    Off,
}
impl FieldKeys {
    fn read(mem: &Memory) -> Option<Self> {
        // The sprite outlives the input window. Scene 31 also owns the
        // tutorial (phase 99) and recovery, which have no escape action.
        let scene = mem.plain_read32(0x581288);
        let kind = scene.and_then(|p| mem.plain_read32(p));
        if let Some(scene) = scene.filter(|_| kind == Some(31)) {
            let phase = mem.plain_read32(scene.checked_add(4)?)?;
            let tick = mem.plain_read32(scene.checked_add(8)?)?;
            if phase != 2 || tick == 0 {
                return Some(Self::Off);
            }
            let trap = mem.plain_read32(0x587f0c)?;
            let ptr = mem.plain_read32(trap.checked_add(0x38)?)?;
            let rules = words::<8>(mem, ptr)?;
            let effort = mem.plain_read32(scene.checked_add(0x26c)?)?;
            return Some(Self::trap(tick, effort, half(&rules, 2), half(&rules, 4)));
        }
        let base = mem.plain_read32(0x57f0c8)?;
        let b = words::<60>(mem, base.checked_add(0x5ac)?)?;
        if b[52] != 1 || b[55] != 0 {
            return None;
        }
        let keys = Self::decode(word(&b, 8), word(&b, 12), word(&b, 16), word(&b, 20));
        // The crawl camera frames the player on the left and the entry
        // arrow across the top. Only move the map during the B/A prompt.
        Some(if keys == Self::Confirm && kind == Some(9) {
            Self::Crawl
        } else {
            keys
        })
    }
    fn trap(tick: u32, score: u32, limit: u16, goal: u16) -> Self {
        let limit = u32::from(limit).max(1);
        let goal = u32::from(goal).max(1);
        Self::Trap {
            remaining: (limit.saturating_sub(tick) * 100 / limit) as u8,
            effort: (score.min(goal) * 100 / goal) as u8,
        }
    }
    pub fn trapped(self) -> bool {
        matches!(self, Self::Trap { .. })
    }
    fn decode(y: u32, x: u32, b: u32, a: u32) -> Self {
        match (y, x, b, a) {
            (0x1e0004, 0x490003, 0x510002, 0x10001) => Self::Walking,
            (0x1e0004, _, 0x510002, 0x10001) => Self::World,
            (0x510012, 0x510012, 0x510002, 0x10001) => Self::Story,
            (_, _, 0x20002, 0x10001) => Self::Confirm,
            _ => Self::Off,
        }
    }
    pub fn exploration(self) -> bool {
        matches!(self, Self::Walking | Self::Story | Self::World)
    }
    // The chart never follows a projected interaction sign across the screen.
    pub const CHART: (i32, i32) = (994, 123);
    pub fn slots(self) -> impl Iterator<Item = (i32, i32, Pad, &'static str)> {
        let keys: &[(Pad, &str)] = match self {
            Self::Walking => &[
                (Pad::ZL, crate::i18n::MAP),
                (Pad::Y, crate::i18n::CAMP),
                (Pad::X, crate::i18n::ATTACK),
                (Pad::B, crate::i18n::CAMERA),
            ],
            Self::Story => &[(Pad::ZL, crate::i18n::MAP), (Pad::B, crate::i18n::CAMERA)],
            Self::World => &[
                (Pad::ZL, crate::i18n::MAP),
                (Pad::Y, crate::i18n::CAMP),
                (Pad::B, crate::i18n::CAMERA),
            ],
            Self::Confirm | Self::Crawl | Self::Off => &[],
            Self::Trap { .. } => &[(Pad::X, crate::i18n::TAP_RAPIDLY)],
        };
        let (l, t) = Self::CHART;
        keys.iter().enumerate().map(move |(i, &(key, label))| {
            let x = l + 126 * (i as i32 % 2);
            let y = t + 192 + 37 * (i as i32 / 2);
            (x, y, key, label)
        })
    }
    pub fn slot_width(self) -> i32 {
        if self.trapped() {
            252
        } else {
            126
        }
    }
    pub fn overlaps_chart(l: f32, t: f32, r: f32, b: f32) -> bool {
        let (x, y) = Self::CHART;
        l < (x + 258) as f32 && r >= (x - 6) as f32 && t < (y + 192) as f32 && b >= (y - 45) as f32
    }
    #[cfg(test)]
    pub fn hit(self, x: f32, y: f32) -> Option<Pad> {
        self.visible_hit(x, y, false)
    }
    pub fn visible_hit(self, x: f32, y: f32, compact: bool) -> Option<Pad> {
        let (l, t) = Self::CHART;
        if self.exploration()
            && ((l - 6) as f32..(l + 258) as f32).contains(&x)
            && ((t - 45) as f32..(t + 192) as f32).contains(&y)
        {
            return Some(Pad::ZL);
        }
        if compact && self.exploration() {
            return None;
        }
        self.slots()
            .find(|&(l, t, _, _)| {
                (l as f32..(l + self.slot_width()) as f32).contains(&x)
                    && (t as f32..(t + 37) as f32).contains(&y)
            })
            .map(|(_, _, k, _)| k)
    }
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Map {
    pub keys: FieldKeys,
    pub world: Option<crate::region::Region>,
    #[serde(skip)]
    pub(super) caption: Option<[u8; 128]>,
    pub open: bool,
    pub scanning: Option<(u8, bool)>,
    pub pan: (i32, i32),
    pub close: bool,
    pub goal: bool,
    pub unknown_goal: bool,
    pub floor: i8,
    pub floors: Floors,
    pub home: i8,
    pub id: u32,
    pub section: u32,
    pub cat: u8,
    pub heading: i32,
    pub x: i32,
    pub y: i32,
    pub rooms: Vec<Room>,
    pub features: Vec<MapFeature>,
    pub markers: Vec<Marker>,
    pub explored: BTreeSet<(u8, i32, i32)>,
}

// Mapper layers are ordered by the controller. Their signed IDs can
// skip zero and need not match the floor numbers in the place names.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Floors {
    up: bool,
    down: bool,
}
impl Floors {
    fn read(bytes: &[u8; 132], current: i8) -> Self {
        let n = word(bytes, 128) as usize;
        if !(1..=32).contains(&n) {
            return Self::default();
        }
        let mut list = bytes[..4 * n]
            .chunks_exact(4)
            .filter(|v| half(v, 0) == 1)
            .map(|v| half(v, 2) as i16);
        match list.position(|v| v == i16::from(current)) {
            Some(i) => Self {
                up: i > 0,
                down: list.next().is_some(),
            },
            None => Self::default(),
        }
    }
    pub fn allows(&self, key: Pad) -> bool {
        match key {
            Pad::UP => self.up,
            Pad::DOWN => self.down,
            _ => true,
        }
    }
}
// The current floor can have a story-specific name. The caption stays
// in memory when browsing other floors or a quest destination.
fn floor_caption(mut raw: [u8; 128]) -> Option<[u8; 128]> {
    let end = raw.iter().position(|&b| b == 0)?;
    if end == 0 {
        return None;
    }
    raw[end..].fill(0);
    Some(raw)
}

fn float(raw: &[u8], i: usize) -> Option<i32> {
    let v = f32::from_bits(word(raw, i));
    (v.is_finite() && v.abs() < 32768.).then_some(v.round() as i32)
}
/// A texture descriptor maps a source asset ID to an atlas subregion, independent of the framebuffer.
fn region(mem: &Memory, bank: u32, sprite: u16) -> Option<(i32, i32, i32, i32)> {
    let ptr = |base: u32, offset: u32| mem.plain_read32(base.checked_add(offset)?);
    let root = mem.plain_read32(0x59dbb8)?;
    let archive = ptr(root, bank.checked_mul(24)?)?;
    let group = ptr(archive, 0)?;
    let array = ptr(group, u32::from(sprite / 1000) * 32 + 4)?;
    let entries = ptr(array, 0)?;
    let rect = words::<8>(mem, entries.checked_add(u32::from(sprite % 1000) * 20)?)?;
    Some((
        half(&rect, 0) as i32,
        half(&rect, 2) as i32,
        half(&rect, 4) as i32,
        half(&rect, 6) as i32,
    ))
}
// Field actors use signed world coordinates and the section's map
// origin. Each 1000 world units spans one 24-pixel atlas cell.
fn actor_point(origin: i32, world: i16) -> i32 {
    (origin as f32 + 0.024 * world as f32) as i32
}
fn actors(m: &Memory, base: u32, id: u32, floor: i8, out: &mut Vec<Marker>) {
    let Some(slots) = words::<644>(m, base + 0x164) else {
        return;
    };
    for (i, slot) in slots[2..].chunks_exact(16).enumerate() {
        if u32::from(half(slot, 0)) != id || slot[3] == 0 || slot[6] as i8 != floor {
            continue;
        }
        let section = u32::from(slot[2]);
        if section >= 96 {
            continue;
        }
        let Some(origin) = words::<8>(m, base + 0x148c + section * 8) else {
            continue;
        };
        let (ox, oy) = (word(&origin, 0) as i32, word(&origin, 4) as i32);
        if ox.unsigned_abs() > 65536 || oy.unsigned_abs() > 65536 {
            continue;
        }
        out.push(Marker {
            index: i as u8,
            cat: slot[4],
            kind: 7013,
            sprite: region(m, 11, 7013),
            x: actor_point(ox, half(slot, 8) as i16),
            y: actor_point(oy, half(slot, 10) as i16),
        });
    }
}
#[cfg(test)]
mod actor_tests {
    #[test]
    fn location_uses_signed_xz_and_the_section_origin() {
        assert_eq!(super::actor_point(234, 810), 253);
        assert_eq!(super::actor_point(168, -2056), 118);
    }
}
// The Position caption needs more room than Goal. Share the full hit
// area with the renderer, including when a layer indicator replaces floors.
pub fn mapper_slots(world: bool, unknown: bool) -> impl Iterator<Item = (i32, i32, Pad)> {
    [Pad::UP, Pad::DOWN, Pad::Y, Pad::X, Pad::A, Pad::B]
        .into_iter()
        .zip([150, 150, 168, 130, 154, 144])
        .scan(192, |x, (key, width)| {
            let left = *x;
            *x += width;
            Some((left, width, key))
        })
        .filter(move |&(_, _, key)| {
            (!world || !matches!(key, Pad::UP | Pad::DOWN))
                && (!unknown || matches!(key, Pad::Y | Pad::X | Pad::B))
        })
}

#[test]
fn mapper_slots_follow_visible_commands() {
    let at = |world, unknown, x| {
        mapper_slots(world, unknown)
            .find(|&(left, width, _)| (left..left + width).contains(&x))
            .map(|(_, _, key)| key)
    };
    assert_eq!(at(false, false, 491), Some(Pad::DOWN));
    assert_eq!(at(true, false, 491), None);
    assert_eq!(at(true, false, 492), Some(Pad::Y));
    assert_eq!(at(false, true, 659), Some(Pad::Y));
    assert_eq!(at(false, true, 660), Some(Pad::X));
    assert_eq!(at(true, true, 790), None);
    assert_eq!(at(true, false, 943), Some(Pad::A));
    assert_eq!(at(true, true, 944), Some(Pad::B));
    assert_eq!(at(true, false, 1088), None);
}

impl Map {
    pub fn free_look(&self) -> bool {
        matches!(self.keys, FieldKeys::Walking | FieldKeys::Story)
            && !self.open
            && self.scanning.is_none()
    }
    pub fn read(m: &Memory, base: u32) -> Option<Self> {
        if !(0x100000..0x40000000).contains(&base) {
            return None;
        }
        let owner = words::<0x68>(m, m.plain_read32(0x587f28)?)?;
        let flags = m.plain_read32(0x5f15fc + 0x460)?;
        let alt = flags & 255 != 0;
        let goal = flags & 0xff0000 != 0;
        let offset = if alt { 0x3c } else { 12 };
        let display = word(&owner, 40);
        let is_region = (101..=103).contains(&display);
        let traveling = is_region && word(&owner, 12) == display && !alt && !goal;
        let offset = if is_region && !traveling {
            0x30
        } else {
            offset
        };
        let id = if is_region {
            display
        } else {
            word(&owner, offset)
        };
        let section = word(&owner, offset + 4);
        let cat = word(&owner, offset + 8) as u8;
        let close =
            m.plain_read32(m.plain_read32(0x57f69c)?.checked_add(0x4c00)?)? >> 16 & 255 == 6;
        let floor = m.plain_read32(base + 0x64)? as i8;
        let home = m.plain_read32(base + 0x20510)? as i8;
        if (!is_region && !(1..100).contains(&id))
            || section > 255
            || (!alt && !goal && word(&owner, 40) != id)
        {
            return None;
        }
        let heading = float(&owner, 24)?.rem_euclid(360);
        let (x, y) = (
            m.plain_read32(base + 0x1484)? as i32,
            m.plain_read32(base + 0x1488)? as i32,
        );
        if x.unsigned_abs() > 65536 || y.unsigned_abs() > 65536 {
            return None;
        }
        let mut rooms = Vec::new();
        let mut markers = Vec::new();
        let mut explored = BTreeSet::new();
        let room_count = m.plain_read32(base + 0x84f4)?;
        let marker_count = m.plain_read32(base + 0x7b8c)?;
        let cells = if is_region {
            0
        } else {
            m.plain_read32(base + 0x204f8)?
        };
        if room_count > 24 || marker_count > 256 || cells > 2048 {
            return None;
        }
        let mut features = Vec::new();
        let mut atlas_group = None;
        for i in 0..room_count {
            let r = words::<76>(m, base + 0x7b94 + i * 100)?;
            if half(&r, 52) == 0 {
                continue;
            }
            let Some(rect) = region(m, word(&r, 0), half(&r, 8)) else {
                continue;
            };
            let Some(room) = Room::new(r[4], float(&r, 12)?, float(&r, 16)?, rect) else {
                continue;
            };
            atlas_group = Some((word(&r, 0), half(&r, 8) / 1000));
            rooms.push(room);
        }
        for i in 0..marker_count {
            let r = words::<76>(m, base + 0x178c + i * 100)?;
            let bank = word(&r, 0);
            let kind = half(&r, 8);
            // The world controller already filters the objective list
            // by quest progress. +52 also culls to the guest viewport.
            let objective = id == 101 && bank == 11 && matches!(kind, 7119 | 7122);
            if !objective && half(&r, 52) == 0 {
                continue;
            }
            if bank != 11 {
                // Known passages use the current floor's own atlas. Seals
                // and destructible walls use Lmap_deadman in the field bank.
                let id = half(&r, 8);
                let gate = bank == 4 && id / 1000 == 42;
                if is_region || !(gate || atlas_group == Some((bank, id / 1000))) {
                    continue;
                }
                let active = half(&r, 54);
                let frame = if active / 1000 == id / 1000 {
                    active
                } else {
                    id
                };
                let Some((u, v, sw, sh)) = region(m, bank, frame) else {
                    continue;
                };
                let w = float(&r, 20).unwrap_or_default();
                let h = float(&r, 24).unwrap_or_default();
                if !(1..=512).contains(&w)
                    || !(1..=512).contains(&h)
                    || sw & 0x7fff == 0
                    || sh & 0x7fff == 0
                {
                    continue;
                }
                features.push(MapFeature {
                    gate,
                    rect: [float(&r, 12)?, float(&r, 16)?, w, h],
                    crop: [u, v, sw, sh],
                });
                continue;
            }
            let (x, y) = (
                float(&r, 12)? + float(&r, 20)? / 2,
                float(&r, 16)? + float(&r, 24)? / 2,
            );
            if markers
                .iter()
                .any(|p: &Marker| p.x == x && p.y == y && (!objective || p.kind == kind))
            {
                continue;
            }
            markers.push(Marker {
                cat: r[4],
                index: r[5],
                kind,
                // Keep the logical kind for tint, goal and name lookup. The live
                // sprite can change when the player switches scale or layer.
                sprite: region(
                    m,
                    11,
                    match half(&r, 54) {
                        n @ 7000..=7199 => n,
                        _ => kind,
                    },
                ),
                x,
                y,
            });
        }
        let world = if is_region {
            Some(crate::region::Region::read(m, id, base, &mut markers)?)
        } else {
            actors(m, base, id, floor, &mut markers);
            None
        };
        for i in 0..cells {
            let addr = base + 0x84f8 + 48 * i;
            let state = m.plain_read32(addr)?;
            if state & 0xffff != 1 {
                continue;
            }
            let data = words::<8>(m, addr + 12)?;
            explored.insert(((state >> 16) as u8, float(&data, 0)?, float(&data, 4)?));
        }
        let (x, y) = if traveling && id == 101 {
            crate::region::position(m)?
        } else if is_region && goal {
            markers
                .iter()
                .find(|m| m.kind == 7122)
                .map_or((x, y), |p| (p.x, p.y))
        } else {
            (x, y)
        };
        // While charting a new area the title advances a mirrored pair
        // of lights every four logic ticks. The scan band slides off to
        // the left on completion. The navigation task leads scanout by
        // two logic ticks, so only invalidate on visible phase changes.
        let scanning = if m.plain_read32(base + 0x12d0)? & 0xff00ff == 1 {
            let sub = m.plain_read32(base + 0x12d4)? as u8;
            let step = m.plain_read32(base + 0x12d8)? as u8;
            let exit = m.plain_read32(base + 0x12d0)? & 0xff00 != 0;
            Some((step.wrapping_add(u8::from(sub >= 2)) & 3, exit))
        } else {
            None
        };
        let open = m.plain_read32(0x5f15fc + 0x20)? & 0xff00 != 0
            && m.plain_read32(base + 0x5c)? & 255 == 5;
        let floors = if open && !is_region && display != u32::MAX {
            Floors::read(&words(m, base + 0x20528)?, floor)
        } else {
            Floors::default()
        };
        Some(Self {
            scanning,
            keys: FieldKeys::read(m).unwrap_or(FieldKeys::Off),
            caption: if !is_region && !goal && !alt && floor == home {
                words(m, base.checked_add(0x205ac)?).and_then(floor_caption)
            } else {
                None
            },
            world,
            id,
            section,
            open,
            floors,
            pan: (
                float(&owner, 0x60).unwrap_or_default(),
                float(&owner, 0x64).unwrap_or_default(),
            ),
            close,
            goal,
            // A missing quest target leaves the previous room and player
            // coordinates in memory. Neither belongs to the destination.
            unknown_goal: goal && display == u32::MAX,
            floor,
            home,
            cat,
            heading,
            x,
            y,
            rooms,
            features,
            markers,
            explored,
        })
    }
    pub fn name(&self, m: &Memory) -> String {
        if let Some(world) = &self.world {
            if self.goal {
                if let Some(m) = self.markers.iter().find(|p| p.kind == 7122) {
                    let name = world.name(m.cat, m.index, m.kind);
                    if !name.is_empty() {
                        return name.to_owned();
                    }
                }
            }
            if !self.goal && !world.area.is_empty() {
                return world.area.clone();
            }
            return place(m, self.id as u16, self.section as u16);
        }
        if let Some(raw) = &self.caption {
            let name = crate::data::text(&m.text_codec, raw);
            if !name.is_empty() {
                return name;
            }
        }
        let mut section = self.section;
        if !self.rooms.iter().any(|r| r.cat == self.cat) {
            if let (Some(room), Some(t)) = (
                self.rooms.first(),
                crate::data::table(m, 0x2b, 0).filter(|t| t.stride == 20),
            ) {
                for i in 0..t.count.min(8192) {
                    let Some(v) = words::<8>(m, t.base + t.stride * i) else {
                        break;
                    };
                    if half(&v, 0) as u32 == self.id && v[4] == room.cat {
                        section = half(&v, 2) as u32;
                        break;
                    }
                }
            }
        }
        place(m, self.id as u16, section as u16)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirrored_rooms_keep_fog_in_map_space_and_sample_inside_the_crop() {
        let mut atlas = Atlas {
            id: 26,
            width: 5,
            height: 4,
            pixels: vec![[0; 4]; 20],
        };
        atlas.pixels[6][3] = 255;
        for (w, h, x, y) in [
            (3, 2, 0, 0),
            (0x8003, 2, 2, 0),
            (3, 0x8002, 0, 1),
            (0x8003, 0x8002, 2, 1),
        ] {
            let r = Room::new(0x9c, 603, 1104, (1, 1, w, h)).unwrap();
            assert_eq!((r.x, r.y, r.w, r.h), (603, 1104, 3, 2));
            assert!(r.fog);
            for dy in -1..=2 {
                for dx in -1..=3 {
                    assert_eq!(r.path(&atlas, dx, dy), (dx, dy) == (x, y));
                }
            }
        }
        assert!(Room::new(1, 0, 0, (0, 0, 0x8000, 1)).is_none());
        assert!(Room::new(1, 0, 0, (0, 0, 1, 0x9001)).is_none());
    }
    #[test]
    fn floor_controls_follow_the_live_order_and_count() {
        let mut raw = [0; 132];
        for (row, id) in raw.chunks_exact_mut(4).zip([2i16, 1, -1, -2]) {
            row[0] = 1;
            row[2..].copy_from_slice(&id.to_le_bytes());
        }
        raw[128] = 2;
        let top = Floors::read(&raw, 2);
        assert!(!top.allows(Pad::UP) && top.allows(Pad::DOWN));
        assert!(!Floors::read(&raw, 1).allows(Pad::DOWN));
        raw[128] = 4;
        let middle = Floors::read(&raw, -1);
        assert!(middle.allows(Pad::UP) && middle.allows(Pad::DOWN));
        assert!(!Floors::read(&raw, -2).allows(Pad::DOWN));
        assert_eq!(Floors::read(&raw, 0), Floors::default());
        raw[128] = 33;
        assert_eq!(Floors::read(&raw, 2), Floors::default());
    }
    #[test]
    fn floor_caption_ignores_stale_bytes_after_a_shorter_label() {
        let mut raw = [0; 128];
        raw[..9].copy_from_slice(b"Sky Tower");
        let expected = floor_caption(raw);
        raw[10..].fill(b'X');
        assert_eq!(floor_caption(raw), expected);
        assert_eq!(
            crate::data::text(&Default::default(), &expected.unwrap()),
            "Sky Tower"
        );
        assert_eq!(floor_caption([0; 128]), None);
        assert_eq!(floor_caption([b'X'; 128]), None);
    }

    #[test]
    fn field_clicks_switch_with_the_help_controller() {
        let walk = FieldKeys::decode(0x1e0004, 0x490003, 0x510002, 0x10001);
        let prompts = FieldKeys::decode(0, 0, 0x20002, 0x10001);
        assert_eq!(walk.hit(1050., 330.), Some(Pad::ZL));
        assert_eq!(walk.hit(1170., 330.), Some(Pad::Y));
        assert_eq!(walk.hit(905., 370.), None);
        assert_eq!(walk.hit(1050., 370.), Some(Pad::X));
        assert_eq!(walk.hit(1170., 370.), Some(Pad::B));
        assert_eq!(FieldKeys::World.hit(905., 370.), None);
        assert_eq!(prompts.hit(74., 263.), None);
        assert_eq!(prompts.hit(201., 263.), None);
        assert_eq!(prompts.hit(1100., 250.), None);
        assert_eq!(prompts.hit(1170., 370.), None);
    }
    #[test]
    fn crawl_does_not_leave_invisible_confirm_or_back_buttons() {
        let keys = FieldKeys::Crawl;
        assert!(!keys.exploration());
        assert_eq!(keys.hit(74., 263.), None);
        assert_eq!(keys.hit(201., 263.), None);
        assert_eq!(keys.hit(1050., 674.), None);
        assert_eq!(keys.hit(1170., 674.), None);
        assert_eq!(keys.hit(1170., 600.), None);
    }
    #[test]
    fn chart_and_drag_targets_stay_fixed_with_compact_prompts() {
        for keys in [FieldKeys::Walking, FieldKeys::World, FieldKeys::Story] {
            for compact in [false, true] {
                assert_eq!(keys.visible_hit(1100., 204., compact), Some(Pad::ZL));
                assert_eq!(keys.visible_hit(100., 204., compact), None);
            }
            for (l, t, key, _) in keys.slots() {
                for x in [l, l + 125] {
                    assert_eq!(keys.hit(x as f32, t as f32 + 10.), Some(key));
                    assert_eq!(keys.visible_hit(x as f32, t as f32 + 10., true), None);
                }
            }
        }
        assert!(FieldKeys::overlaps_chart(965., 250., 1040., 290.));
        assert!(!FieldKeys::overlaps_chart(879., 360., 931., 392.));
        assert_eq!(FieldKeys::Confirm.visible_hit(201., 263., true), None);
    }

    #[test]
    fn crossing_allows_camera_and_map_without_camp_or_attack() {
        let keys = FieldKeys::decode(0x510012, 0x510012, 0x510002, 0x10001);
        assert!(keys.exploration());
        assert_eq!(keys.hit(1100., 230.), Some(Pad::ZL));
        assert_eq!(keys.hit(1110., 333.), Some(Pad::ZL));
        assert_eq!(keys.hit(1170., 333.), Some(Pad::B));
        assert_eq!(keys.hit(1050., 370.), None);
        assert_eq!(keys.hit(1170., 370.), None);
        assert_eq!(keys.hit(905., 370.), None);
        assert_eq!(keys.hit(1230., 333.), Some(Pad::B));
    }

    #[test]
    fn trap_consumes_only_the_escape_strip() {
        let trap = FieldKeys::trap(96, 12, 120, 12);
        assert_eq!(
            trap,
            FieldKeys::Trap {
                remaining: 20,
                effort: 100
            }
        );
        assert_eq!(
            FieldKeys::trap(145, 18, 120, 12),
            FieldKeys::Trap {
                remaining: 0,
                effort: 100
            }
        );
        assert!(!trap.exploration());
        assert_eq!(trap.hit(1000., 320.), Some(Pad::X));
        assert_eq!(trap.hit(1245., 345.), Some(Pad::X));
        assert_eq!(trap.hit(1220., 300.), None);
        assert_eq!(trap.hit(1090., 365.), None);
    }
    #[test]
    fn lz_overlap_and_truncation() {
        assert_eq!(
            decompress(&[17, 6, 0, 0, 0x20, b'a', b'b', 0x30, 1]).unwrap(),
            b"ababab"
        );
        assert_eq!(decompress(&[17, 6, 0, 0, 128, 0x50, 0]), None);
        assert_eq!(decompress(&[17, 0, 0, 0]), None);
    }
}
