//! Native widgets are laid out from state. Only standalone resource files are
//! decoded here. Read from the same overlaid title as the guest.
use crate::{data::half, game::word, map::decompress};
use std::collections::HashMap;
use tiny_skia::{Pixmap, PremultipliedColorU8};
use zakuro_fs::Title;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

pub(crate) use mido::art::{read, texture};
use mido::{art::premultiply, cache::Assets};

fn stex(d: &[u8]) -> Option<Pixmap> {
    decode(d, None)
}
fn decode(d: &[u8], cache: Option<(&Assets, &str)>) -> Option<Pixmap> {
    let (w, h, bytes) = mido::art::decode_sheet(d, cache)?;
    Pixmap::from_vec(bytes, tiny_skia::IntSize::from_wh(w, h)?)
}
fn portrait_source(title: &Title, id: u16) -> Option<Vec<u8>> {
    let key = match id {
        0 => "pc001".to_owned(),
        _ => format!("en{:03}", id - 1),
    };
    read(title, &format!("tex/stex/stbustup/st_bu_{key}.cmp"))
}

pub(crate) fn portrait_hash(title: &Title, id: u16, pack: &zakuro_gpu::pack::Pack) -> Option<u64> {
    let file = portrait_source(title, id)?;
    let raw = if file.first() == Some(&17) {
        decompress(&file)?
    } else {
        file
    };
    let (fmt, w, h, pixels) = texture(&raw)?;
    pack.predict(pixels, fmt, w, h)
}

// The party menu uses the same bust sheets as battle, including stock units
// that have never appeared on the field. TTD groups point into variable-length
// runs of sprite records. The first tile gives the portrait's focal rectangle.
fn roster_faces(d: &[u8]) -> Option<HashMap<u16, [u8; 2]>> {
    if d.get(..12)? != b"201\0stbustup" || d.len() < 48 {
        return None;
    }
    let sprites = word(d, 28) as usize;
    let index = word(d, 36) as usize;
    let count = word(d, 40).min(65536) as usize;
    let records = d.get(sprites..index)?;
    let groups = d.get(index..)?.get(..count * 16)?;
    let faces = groups
        .chunks_exact(16)
        .enumerate()
        .filter_map(|(id, g)| {
            let offset = (word(g, 0) as usize).checked_mul(20)?.checked_add(20)?;
            let tile = records.get(offset..)?.get(..8)?;
            let (x, y, w, h) = (half(tile, 0), half(tile, 2), half(tile, 4), half(tile, 6));
            if !(81..=96).contains(&w) || !(100..=150).contains(&h) || x > 175 || y > 175 {
                return None;
            }
            Some((id as u16, [x as u8, y as u8]))
        })
        .collect();
    Some(faces)
}

// The second record is a face crop. The other records compose the
// painting in original top-screen coordinates, including negative origins.
fn bust_records(d: &[u8], id: u16) -> Option<&[u8]> {
    if d.get(..12)? != b"201\0stbustup" || d.len() < 48 || u32::from(id) >= word(d, 40) {
        return None;
    }
    let index = word(d, 36) as usize;
    let group = d.get(index..)?.get(usize::from(id) * 16..)?.get(..16)?;
    let count = usize::from(group[12]);
    if count < 2 {
        return None;
    }
    let at = (word(group, 0) as usize).checked_mul(20)?;
    let records = d
        .get(word(d, 28) as usize..index)?
        .get(at..)?
        .get(..count * 20)?;
    Some(records)
}

// Assemble a cropped 400x240 painting for the one state where the guest
// draws no portrait. Copy each tile before filtering to avoid atlas seams.
fn assemble_bust(d: &[u8], id: u16, img: &Pixmap) -> Option<Pixmap> {
    let records = bust_records(d, id)?;
    let k = img.width() / 256;
    if k == 0 || img.width() != 256 * k || img.height() != 256 * k {
        return None;
    }
    let mut pose = Pixmap::new(400 * k, 240 * k)?;
    for (i, tile) in records.chunks_exact(20).enumerate() {
        if i == 1 {
            continue;
        }
        let [u, v, w, h] = [0, 2, 4, 6].map(|a| u32::from(half(tile, a)) * k);
        if u + w > img.width() || v + h > img.height() {
            return None;
        }
        let [x, y] = [8, 10].map(|a| i32::from(half(tile, a) as i16) * k as i32);
        let tile = img.clone_rect(tiny_skia::IntRect::from_xywh(u as i32, v as i32, w, h)?)?;
        // The guest's portrait origin is two texels right of the TTD
        // origin, regardless of the density of a replacement texture.
        pose.draw_pixmap(
            x + 2 * k as i32,
            y,
            tile.as_ref(),
            &Default::default(),
            tiny_skia::Transform::identity(),
            None,
        );
    }
    Some(pose)
}

// Measure the assembled silhouette, not its packed texture rectangle.
fn split_bust(d: &[u8], id: u16, img: &Pixmap) -> Option<crate::projection::BookPose> {
    let records = bust_records(d, id)?;
    if records.len() < 60 || img.width() != 256 || img.height() != 256 {
        return None;
    }
    let mut bounds = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    let mut bust = bounds;
    // The 256-high canvas starts at y=-16. Measure the upper three
    // quarters independently to find legs that trail below the torso.
    const WAIST: i32 = -16 + 192;
    for (i, tile) in records.chunks_exact(20).enumerate() {
        if i == 1 {
            continue;
        }
        let [u, v, w, h] = [0, 2, 4, 6].map(|k| usize::from(half(tile, k)));
        if u + w > 256 || v + h > 256 {
            return None;
        }
        let [x, y] = [8, 10].map(|k| i32::from(half(tile, k) as i16));
        for row in 0..h {
            let start = (row + v) * 256 + u;
            let pixels = &img.pixels()[start..start + w];
            let Some(first) = pixels.iter().position(|p| p.alpha() >= 48) else {
                continue;
            };
            let last = pixels.iter().rposition(|p| p.alpha() >= 48)?;
            let py = y + row as i32;
            let extend = |rect: &mut [i32; 4]| {
                rect[0] = rect[0].min(x + first as i32);
                rect[1] = rect[1].min(py);
                rect[2] = rect[2].max(x + last as i32 + 1);
                rect[3] = rect[3].max(py + 1);
            };
            extend(&mut bounds);
            if py < WAIST {
                extend(&mut bust);
            }
        }
    }
    if bounds[0] >= bounds[2] {
        return None;
    }
    // A trailing leg can extend well beyond a waist-up painting. Use
    // the bottom rail to frame it only if that recovers substantial width.
    let framed = bounds[1] <= -15
        && bounds[3] >= 239
        && bust[3] == WAIST
        && (bounds[2] - bounds[0]) * 4 > (bust[2] - bust[0]) * 5;
    if framed {
        bounds = bust;
    }
    // The compendium places the pose two guest pixels right of its TTD origin.
    Some(crate::projection::BookPose {
        bounds: [
            bounds[0] as f32 + 2.,
            bounds[1] as f32,
            bounds[2] as f32 + 2.,
            bounds[3] as f32,
        ],
        framed,
    })
}

#[test]
fn book_pose_uses_tile_destinations_and_skips_the_face_crop() {
    let mut d = [0u8; 48 + 20 * 4 + 16];
    d[..12].copy_from_slice(b"201\0stbustup");
    for (at, n) in [(28, 48u32), (36, 128), (40, 1), (140, 4)] {
        d[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    for (record, values) in d[48..128].chunks_exact_mut(20).zip([
        [56i16, 0, 200, 256, 200, -16],
        [117, 31, 91, 145, 0, 0],
        [0, 102, 56, 154, 144, 86],
        [0, 0, 48, 44, 96, 196],
    ]) {
        for (b, v) in record.chunks_exact_mut(2).zip(values) {
            b.copy_from_slice(&v.to_le_bytes());
        }
    }
    let mut img = Pixmap::new(256, 256).unwrap();
    for (x, y) in [(117, 31), (193, 0), (198, 255), (11, 191), (1, 43)] {
        img.data_mut()[4 * (256 * y + x) + 3] = 255;
    }
    let painting = assemble_bust(&d, 0, &img).unwrap();
    for (x, y) in [(344, 239), (157, 175), (99, 239)] {
        assert_eq!(painting.pixel(x, y).unwrap().alpha(), 255);
    }
    // The face crop at record 1 must not be pasted into the top left.
    assert_eq!(painting.pixel(2, 0).unwrap().alpha(), 0);
    let pose = split_bust(&d, 0, &img).unwrap();
    assert!(pose.framed);
    assert_eq!(pose.bounds, [157., -16., 340., 176.]);
    assert!(split_bust(&d[..143], 0, &img).is_none());
    assert!(split_bust(&d, 1, &img).is_none());
    d[48] = 57;
    assert!(split_bust(&d, 0, &img).is_none());
}

#[test]
fn roster_uses_the_group_index_even_with_extra_sprite_tiles() {
    let mut data = [0u8; 48 + 5 * 20 + 3 * 16];
    data[..12].copy_from_slice(b"201\0stbustup");
    for (at, value) in [
        (28, 48u32),
        (36, 148),
        (40, 3),
        (148, 3),
        (164, 0),
        (180, u32::MAX),
    ] {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (at, x, y) in [(68, 0, 18), (128, 142, 10)] {
        data[at..at + 8].copy_from_slice(&[x, 0, y, 0, 91, 0, 145, 0]);
    }
    assert_eq!(
        roster_faces(&data).unwrap(),
        HashMap::from([(1, [0, 18]), (0, [142, 10])])
    );
    assert!(roster_faces(&data[..180]).is_none());
}

#[test]
fn dlc_battle_face_follows_its_sheet_even_when_the_slot_still_has_the_previous_uv() {
    let mut sheet = vec![0u8; 104];
    sheet[..12].copy_from_slice(b"201\0stbustup");
    sheet[28] = 48;
    sheet[36] = 88;
    sheet[40] = 1;
    sheet[68..76].copy_from_slice(&[116, 0, 2, 0, 91, 0, 145, 0]);
    let mut art = Art::default();
    art.mount_portraits(HashMap::from([(624, (vec![], sheet))]));
    assert_eq!(art.combat_focus(624), Some([116, 2]));
    art.faces.insert(624, [77, 5]);
    assert_eq!(art.combat_focus(624), Some([116, 2]));

    // Base game portraits continue to follow live battle coordinates.
    art.roster_faces.insert(559, [60, 12]);
    art.faces.insert(559, [77, 5]);
    assert_eq!(art.combat_focus(559), Some([77, 5]));
}

#[cfg_attr(test, derive(Default))]
pub(super) struct Art {
    pub font: Option<BitmapFont>,
    pub difficulty: [String; 5],
    pub partner_bounds: HashMap<&'static str, tiny_skia::IntRect>,
    pub sheets: HashMap<&'static str, Pixmap>,
    pub portraits: HashMap<u16, Option<(Pixmap, tiny_skia::IntRect)>>,
    bust_sheet: Vec<u8>,
    add_ons: crate::dlc::Portraits,
    split_busts: HashMap<u16, Option<crate::projection::BookPose>>,
    pub roster_faces: HashMap<u16, [u8; 2]>,
    pub faces: HashMap<u16, [u8; 2]>,
    pub places: HashMap<u16, Option<Pixmap>>,
}
fn ink_bounds(img: &Pixmap) -> Option<tiny_skia::IntRect> {
    let (mut x, mut y, mut right, mut bottom) = (img.width(), img.height(), 0, 0);
    for (i, p) in img.pixels().iter().enumerate() {
        if p.alpha() < 48 {
            continue;
        }
        let (a, b) = (i as u32 % img.width(), i as u32 / img.width());
        x = x.min(a);
        y = y.min(b);
        right = right.max(a + 1);
        bottom = bottom.max(b + 1);
    }
    tiny_skia::IntRect::from_ltrb(x as i32, y as i32, right as i32, bottom as i32)
}

impl Art {
    pub fn new(t: &Title, codec: &zakuro_core::memory::TextCodec, data: &std::path::Path) -> Self {
        let cache = Assets::new(data, t.program_id());
        let mut sheets = HashMap::new();
        let mut partner_bounds = HashMap::new();
        for (key, name) in [
            ("title", "title/title_down"),
            ("commands", "commandmenu/menu_icon001"),
            ("list", "commandmenu/commandlist001"),
            ("party", "partypanel/party_panel001"),
            ("save", "saveload/saveload"),
            ("panel", "messagewindow/m_window002"),
            ("selection", "messagewindow/m_window001"),
            ("result", "levelupresult/result001"),
            ("war", "battlelow/battle_low001"),
            ("smirk", "battlelow/battle_low002"),
            ("hit", "battlelow/battle_hit"),
            ("hit_digits", "NUMBERFONT/number003"),
            ("hero-eye", "faceiconall/info_face_hero"),
            ("faces", "faceiconall/faceiconall"),
            ("faces2", "faceiconall/faceiconall_002"),
            ("help", "buttonhelp/button_help"),
            ("edge", "common/dejigara"),
            ("map", "icon/automap_icon3"),
            ("seal", "map/Lmap_deadman"),
            ("mapper", "mapnavi/mapnavi005"),
            ("compass", "mapnavi/mapnavi004"),
            ("status", "icon/st_icon"),
            ("elem", "icon/element_icon"),
            ("asahi", "faceiconall/info_face_heroine"),
            ("navarre", "faceiconall/info_face_navarre"),
            ("nozomi", "faceiconall/info_face_nozomi"),
            ("gaston", "faceiconall/info_face_gaston"),
            ("hallelujah", "faceiconall/info_face_hallelujah"),
            ("hallelujah2", "faceiconall/info_face_hallelujah2"),
            ("toki", "faceiconall/info_face_toki1"),
            ("toki2", "faceiconall/info_face_toki2"),
            ("isabeau", "faceiconall/info_face_izabo"),
            ("flynn", "faceiconall/info_face_hurin"),
        ] {
            let path = format!("tex/stex/{name}.stex");
            if let Some(img) = read(t, &path).and_then(|d| decode(&d, Some((&cache, &path)))) {
                if name.starts_with("faceiconall/info_face_") {
                    if let Some(rect) = ink_bounds(&img) {
                        partner_bounds.insert(key, rect);
                    }
                }
                let mut img = img;
                if key == "smirk" {
                    // The radial sprite uses additive intensity on the guest.
                    // Convert its black background to transparent once.
                    let stride = img.width() as usize;
                    for row in img.pixels_mut().chunks_mut(stride).take(64) {
                        for c in row.iter_mut().take(64) {
                            let a = c.green().saturating_mul(2);
                            *c = tiny_skia::PremultipliedColorU8::from_rgba(a, a, a, a).unwrap();
                        }
                    }
                }
                sheets.insert(key, img);
            }
        }
        let font = read(t, "font/TsukuMin_16_16.bcfnt").and_then(|v| BitmapFont::load(&v, codec));
        // ConfigTable is unloaded outside the game's load and settings
        // windows. Backup previews are available even during the intro.
        let config = read(t, "camp/ConfigTable.tbb").and_then(|b| {
            if b.get(..4)? != b"TBCR" || b.len() < 16 || word(&b, 8) == 0 {
                return None;
            }
            let start = word(&b, 4).checked_add(word(&b, 12))? as usize;
            let section = b.get(start..)?;
            if section.get(..4)? != b"TBL1" {
                return None;
            }
            Some(section.get(16..112)?.to_vec())
        });
        let difficulty = std::array::from_fn(|i| {
            config
                .as_ref()
                .and_then(|b| crate::data::difficulty_label(codec, b, i as u8))
                .unwrap_or_default()
        });
        let bust_sheet = read(t, "tex/stbustup.ttd").unwrap_or_default();
        let mut art = Self {
            font,
            difficulty,
            sheets,
            partner_bounds,
            portraits: HashMap::new(),
            roster_faces: roster_faces(&bust_sheet).unwrap_or_default(),
            bust_sheet,
            add_ons: Default::default(),
            split_busts: HashMap::new(),
            faces: HashMap::new(),
            places: HashMap::new(),
        };
        // The first world frame already uploads the scene textures.
        // Decode the three static region sheets with the other map art
        // before playback starts. Visibility still comes from the live map.
        for id in 101..=103 {
            art.world(t, id);
        }
        art
    }
    pub fn place(&mut self, title: &Title, id: u16) {
        if id > 32 {
            return;
        }
        self.places.entry(id).or_insert_with(|| {
            let path = format!("tex/stex/mikadomenu/mikadoplace_{id:02}.stex");
            let pic = stex(&read(title, &path)?)?;
            // The bottom quarter of the texture stores smaller copies.
            pic.clone_rect(tiny_skia::IntRect::from_xywh(
                0,
                0,
                pic.width(),
                pic.height() * 3 / 4,
            )?)
        });
    }
    pub fn world(&mut self, t: &Title, id: u32) {
        let Some(key) = region_key(id) else { return };
        if !self.sheets.contains_key(key) {
            if let Some(img) =
                read(t, &format!("tex/stex/mapnavi/{key}.stex")).and_then(|d| stex(&d))
            {
                self.sheets.insert(key, img);
            }
        }
    }
    pub fn mount_portraits(&mut self, portraits: crate::dlc::Portraits) {
        for (&key, (_, sheet)) in &portraits {
            // Each DLC sheet has just one group, numbered zero locally.
            if let Some(face) = roster_faces(sheet).and_then(|map| map.get(&0).copied()) {
                self.roster_faces.insert(key, face);
            }
        }
        self.add_ons = portraits;
    }
    // The observed UV belongs to a battle slot. During a swap it can still
    // describe the previous occupant. A DLC sheet has its own face tile.
    pub(super) fn combat_focus(&self, id: u16) -> Option<[u8; 2]> {
        self.roster_faces
            .get(&id)
            .filter(|_| self.add_ons.contains_key(&id))
            .or_else(|| self.faces.get(&id))
            .copied()
    }

    pub fn portrait(&mut self, t: &Title, id: u16) {
        if self.portraits.contains_key(&id) {
            return;
        }
        if self.portraits.len() >= 64 {
            self.portraits.clear();
        }
        let pic = self
            .add_ons
            .get(&id)
            .and_then(|(image, _)| stex(image))
            .or_else(|| portrait_source(t, id).and_then(|d| stex(&d)))
            .and_then(|img| {
                let bounds = ink_bounds(&img)?;
                Some((img, bounds))
            });
        self.portraits.insert(id, pic);
    }
    pub(super) fn summon_pose(
        &self,
        t: &Title,
        id: u16,
        pack: Option<&zakuro_gpu::pack::Pack>,
    ) -> Option<Pixmap> {
        let hd = pack.and_then(|p| {
            let file = self
                .add_ons
                .get(&id)
                .map(|(image, _)| image.clone())
                .or_else(|| portrait_source(t, id))?;
            let raw = if file.first() == Some(&17) {
                decompress(&file)?
            } else {
                file
            };
            let (fmt, w, h, pixels) = texture(&raw)?;
            let material = p.find(pixels, fmt, w, h, &mut Vec::new())?;
            let picture = p.ui_picture(&material, 1024)?;
            if picture.width != picture.height || !picture.width.is_multiple_of(256) {
                return None;
            }
            let mut img = Pixmap::new(picture.width, picture.height)?;
            let len = img.data().len();
            img.data_mut().copy_from_slice(picture.texels.get(..len)?);
            premultiply(img.data_mut().as_chunks_mut::<4>().0);
            Some(img)
        });
        let (base, _) = self.portraits.get(&id)?.as_ref()?;
        let (sheet, group) = self
            .add_ons
            .get(&id)
            .map_or((&self.bust_sheet, id), |(_, s)| (s, 0));
        assemble_bust(sheet, group, hd.as_ref().unwrap_or(base))
    }
    pub fn book_pose(&mut self, id: u16) -> Option<crate::projection::BookPose> {
        let (img, _) = self.portraits.get(&id)?.as_ref()?;
        *self.split_busts.entry(id).or_insert_with(|| {
            let (sheet, group) = self
                .add_ons
                .get(&id)
                .map_or((&self.bust_sheet, id), |(_, s)| (s, 0));
            split_bust(sheet, group, img)
        })
    }
}

struct Glyph {
    left: i8,
    advance: u8,
    w: u8,
    ink: Vec<u8>,
}
pub(super) struct BitmapFont {
    glyphs: HashMap<char, Glyph>,
    height: usize,
    baseline: usize,
}
impl BitmapFont {
    // The USA 16px font uses Shift-JIS CMAP keys and tiled A4 pages.
    fn load(d: &[u8], codec: &zakuro_core::memory::TextCodec) -> Option<Self> {
        if d.len() < 84 || d.get(0..4)? != b"CFNT" || d.get(20..24)? != b"FINF" || d[35] != 2 {
            return None;
        }
        let t = d.get(word(d, 36) as usize..)?.get(..24)?;
        let (cell, h, baseline) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let (size, pages, fmt) = (word(t, 4) as usize, half(t, 8) as usize, half(t, 10));
        let (nx, ny, w, ht) = (
            half(t, 12) as usize,
            half(t, 14) as usize,
            half(t, 16) as usize,
            half(t, 18) as usize,
        );
        if fmt != 11
            || nx == 0
            || ny == 0
            || cell == 0
            || h == 0
            || cell > 32
            || h > 32
            || baseline > h
            || w > 2048
            || ht > 2048
            || nx * (cell + 1) > w
            || ny * (h + 1) > ht
            || size != w * ht / 2
        {
            return None;
        }
        let range = d.get(word(d, 40) as usize..)?;
        let start = half(range.get(..4)?, 0);
        let end = half(range, 2);
        let widths = range.get(8..)?;
        let data = d.get(word(t, 20) as usize..)?.get(..size * pages)?;
        let mut next = word(d, 44);
        let mut glyphs = HashMap::new();
        for _ in 0..128 {
            if next == 0 {
                break;
            }
            let map = d.get(next as usize..)?;
            map.get(..14)?;
            let (start_cp, end_cp, kind) = (half(map, 0), half(map, 2), half(map, 4));
            next = word(map, 8);
            let mut insert = |cp: u16, id: u16| -> Option<()> {
                if !(start..=end).contains(&id) || id == 0xffff {
                    return Some(());
                }
                let native = if cp < 128 {
                    char::from_u32(cp as u32)?
                } else {
                    let buf = cp.to_be_bytes();
                    let (s, bad) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&buf);
                    if bad || s.chars().count() != 1 {
                        return Some(());
                    }
                    s.chars().next()?
                };
                let g = id as usize;
                let info = widths.get((g - start as usize) * 3..)?.get(..3)?;
                let (left, gw, advance) = (info[0] as i8, info[1], info[2]);
                if gw as usize > cell || advance == 0 || advance > 64 {
                    return Some(());
                }
                let src = data.get(g / (nx * ny) * size..)?.get(..size)?;
                let (x, y) = (1 + (cell + 1) * (g % nx), 1 + (h + 1) * (g / nx % ny));
                let mut ink = Vec::with_capacity(gw as usize * h);
                for v in y..y + h {
                    for u in x..x + gw as usize {
                        ink.push(
                            sample_texel(src, TextureFormat::A4, w as u32, u as u32, v as u32)[3],
                        );
                    }
                }
                // A custom alias can be followed by the same character in
                // an untouched later JIS row. Prefer the generated glyph.
                let slot = glyphs.entry(codec.character(native));
                if !matches!(codec, zakuro_core::memory::TextCodec::Aliases(map)
                    if map.contains_key(&native))
                    && matches!(slot, std::collections::hash_map::Entry::Occupied(_))
                {
                    return Some(());
                }
                let g = Glyph {
                    left,
                    w: gw,
                    advance,
                    ink,
                };
                match slot {
                    std::collections::hash_map::Entry::Occupied(mut e) => {
                        e.insert(g);
                    }
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(g);
                    }
                }
                Some(())
            };
            if kind == 2 {
                for i in 0..half(map, 12) as usize {
                    let row = map.get(14 + i * 4..)?.get(..4)?;
                    insert(half(row, 0), half(row, 2))?;
                }
            } else if kind <= 1 {
                for cp in start_cp..=end_cp {
                    let delta = cp - start_cp;
                    let id = if kind == 0 {
                        half(map, 12).checked_add(delta)?
                    } else {
                        half(map.get(12 + 2 * delta as usize..)?.get(..2)?, 0)
                    };
                    insert(cp, id)?;
                }
            }
        }
        glyphs.contains_key(&'A').then_some(Self {
            glyphs,
            height: h,
            baseline,
        })
    }
    pub fn span(&self, s: &str) -> Option<usize> {
        s.chars()
            .map(|ch| self.glyphs.get(&ch).map(|g| g.advance as usize))
            .sum()
    }
    pub fn draw(
        &self,
        canvas: &mut Pixmap,
        cache: &mut super::cache::Lines,
        damage: &mut super::damage::Damage,
        x: i32,
        y: i32,
        px: f32,
        col: u32,
        bold: bool,
        s: &str,
        max: i32,
    ) -> bool {
        use tiny_skia::{FilterQuality, PixmapPaint, Transform};
        let Some(span) = self.span(s).filter(|n| *n > 0 && *n <= 4096) else {
            return false;
        };
        let sx = (px / 20.).min(max as f32 / span as f32);
        let scale = (px / 20.).min(sx * 1.26);
        let tf = Transform::from_row(
            sx,
            0.,
            0.,
            scale,
            x as f32 - 2. * sx,
            y as f32 - (self.baseline + 1) as f32 * scale,
        );
        let tf = tf.post_scale(
            canvas.width() as f32 / super::W as f32,
            canvas.height() as f32 / super::H as f32,
        );
        // Filtering and the shadow both depend on the absolute device position.
        // Include a device pixel around both transformed quads.
        let left = (tf.tx.floor() as i32 - 1).max(0);
        let top = (tf.ty.floor() as i32 - 1).max(0);
        let right =
            ((tf.tx + (span + 4) as f32 * tf.sx).ceil() as i32 + 2).min(canvas.width() as i32);
        let bottom = ((tf.ty + (self.height + 2) as f32 * tf.sy).ceil() as i32 + 2)
            .min(canvas.height() as i32);
        let Some(rect) = tiny_skia::IntRect::from_ltrb(left, top, right, bottom) else {
            return true;
        };
        let area = [left as u32, top as u32, right as u32, bottom as u32];
        damage.include_pixels(area);
        if !damage.hits(canvas, area) {
            return true;
        }
        cache.paint(canvas, rect, tf, s, col, bold, |canvas| {
            let mut line = Pixmap::new(span as u32 + 4, self.height as u32 + 2).unwrap();
            let mut pen = 2;
            for c in s.chars() {
                let g = &self.glyphs[&c];
                for (i, &a) in g.ink.iter().enumerate() {
                    if a == 0 {
                        continue;
                    }
                    let dx = pen + g.left as i32 + (i % g.w as usize) as i32;
                    let dy = 1 + i / g.w as usize;
                    if dx < 0 || dx >= line.width() as i32 {
                        continue;
                    }
                    let offset = dy * line.width() as usize + dx as usize;
                    line.pixels_mut()[offset] =
                        PremultipliedColorU8::from_rgba(0, 0, 0, a).unwrap();
                }
                pen += g.advance as i32;
            }
            let paint = PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            };
            // A4 coverage is very light after filtering. Reinforce the right
            // edge of each stroke in source space, then outline the silhouette
            // once. Drawing several shifted copies blurs the counters at 720p.
            let stride = line.width() as usize;
            let mut ink = vec![0u8; line.pixels().len()];
            for (i, p) in line.pixels().iter().enumerate() {
                let a = u16::from(p.alpha());
                if a == 0 {
                    continue;
                }
                ink[i] = ink[i].max((a * 5 / 4).min(255) as u8);
                if i % stride + 1 < stride {
                    ink[i + 1] = ink[i + 1].max((a * if bold { 7 } else { 4 } / 16) as u8);
                }
            }
            if col > 0x333333 {
                let pixels = line.pixels_mut();
                for i in stride + 1..ink.len() - stride {
                    let a = ink[i]
                        .max(ink[i - stride])
                        .max(ink[i + stride])
                        .max(ink[i - 1])
                        .max(ink[i + 1])
                        .max(ink[i - stride - 1]);
                    if a > 0 {
                        pixels[i] = PremultipliedColorU8::from_rgba(0, 0, 0, a).unwrap();
                    }
                }
                canvas.draw_pixmap(
                    0,
                    0,
                    line.as_ref(),
                    &paint,
                    tf.post_translate(0.4, 0.65),
                    None,
                );
            }
            for (p, a) in line.pixels_mut().iter_mut().zip(ink) {
                let ch = |s: u32| (((col >> s) & 255) * a as u32 / 255) as u8;
                *p = PremultipliedColorU8::from_rgba(ch(16), ch(8), ch(0), a).unwrap();
            }
            canvas.draw_pixmap(0, 0, line.as_ref(), &paint, tf, None);
        });
        true
    }
}

#[test]
fn cached_bitmap_line_matches_new_paint_on_changed_backdrops() {
    let glyph = |ink| Glyph {
        left: -1,
        advance: 3,
        w: 3,
        ink,
    };
    let font = BitmapFont {
        glyphs: HashMap::from([
            ('A', glyph(vec![0, 255, 0, 255, 160, 255, 127, 0, 127])),
            ('V', glyph(vec![205, 0, 205, 100, 128, 100, 0, 255, 0])),
        ]),
        height: 3,
        baseline: 2,
    };
    for (width, height) in [(1152, 648), (1728, 972)] {
        let mut lines = Default::default();
        let mut dst = Pixmap::new(width, height).unwrap();
        let mut reference = dst.clone();
        for (x, y, text, shade) in [
            (6, 11, "AV", 32),
            (6, 11, "AV", 32),
            (6, 11, "AV", 170),
            (6, 11, "VA", 32),
            (0, 1, "AV", 0),
            (0, 1, "AV", 0),
            (1275, 719, "AV", 32),
            (1275, 719, "AV", 32),
        ] {
            let color = tiny_skia::Color::from_rgba8(shade, 50, 80, 175);
            for (page, cache) in [
                (&mut dst, &mut lines),
                (&mut reference, &mut Default::default()),
            ] {
                page.fill(color);
                assert!(font.draw(
                    page,
                    cache,
                    &mut Default::default(),
                    x,
                    y,
                    27.5,
                    0xf0f1ff,
                    true,
                    text,
                    26
                ));
            }
            assert!(dst.data() == reference.data(), "{width} {x} {text} {shade}");
        }
    }
}

pub fn region_key(id: u32) -> Option<&'static str> {
    match id {
        101 => Some("big_map001"),
        102 => Some("big_map002"),
        103 => Some("big_map003"),
        _ => None,
    }
}

#[test]
fn standalone_atlases_match_individual_texels_including_alpha_edges() {
    for (first, second) in [
        (0x8034u32, 0u32),
        (0x8033, 0),
        (0x8363, 0),
        (0x1401, 0x6752),
        (0x1401, 0x6758),
        (0x1401, 0x675b),
        (0x1401, 0x675a),
        (0x1401, 0x6757),
    ] {
        let mut d = vec![0; 128];
        d[..4].copy_from_slice(b"STEX");
        for (word, value) in [(3, 24), (4, 16), (5, first), (6, second), (8, 128)] {
            d[word * 4..][..4].copy_from_slice(&value.to_le_bytes());
        }
        d.extend((0..24 * 16 * 4).map(|i| (i * 137 + i / 7) as u8));
        let (format, w, h, bytes) = texture(&d).unwrap();
        let image = stex(&d).unwrap();
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, a] = sample_texel(bytes, format, w, x, y);
                let mul = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
                let expected = PremultipliedColorU8::from_rgba(mul(r), mul(g), mul(b), a).unwrap();
                assert_eq!(
                    image.pixels()[(y * w + x) as usize],
                    expected,
                    "{format:?} {x} {y}"
                );
            }
        }
        assert!(stex(&d[..128 + bytes.len() - 1]).is_none());
    }
}
