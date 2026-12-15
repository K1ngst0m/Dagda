//! Native widgets are laid out from state. Only standalone resource files are
//! decoded here. Read from the same overlaid title as the guest.
use crate::{data::half, game::word, map::decompress};
use std::collections::HashMap;
use tiny_skia::{Pixmap, PremultipliedColorU8};
use zakuro_fs::Title;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

pub(crate) fn read(title: &Title, path: &str) -> Option<Vec<u8>> {
    if let Some((_, replacement)) = title
        .layered
        .as_ref()
        .and_then(|l| l.modded_files(|p| p.eq_ignore_ascii_case(path)).pop())
    {
        return Some(replacement.to_vec());
    }
    let file = title.romfs.as_ref()?.lookup(path).ok()?;
    if file.data_size > 16 << 20 {
        return None;
    }
    Some(
        title
            .read_romfs(&file, 0, file.data_size as usize)?
            .to_vec(),
    )
}
fn stex(d: &[u8]) -> Option<Pixmap> {
    if d.first() == Some(&17) {
        let raw = decompress(d)?;
        return decode(&raw);
    }
    decode(d)
}
fn texture(d: &[u8]) -> Option<(TextureFormat, u32, u32, &[u8])> {
    if d.len() < 128 || &d[..4] != b"STEX" {
        return None;
    }
    let (w, h) = (word(d, 12), word(d, 16));
    if !(8..=4096).contains(&w) || !(8..=4096).contains(&h) || w % 8 != 0 || h % 8 != 0 {
        return None;
    }
    let fmt = match (word(d, 20), word(d, 24)) {
        (0x8034, _) => TextureFormat::Rgba5551,
        (0x8033, _) => TextureFormat::Rgba4,
        (0x8363, _) => TextureFormat::Rgb565,
        (0x1401, 0x6752) => TextureFormat::Rgba8,
        (0x1401, 0x6758) => TextureFormat::La8,
        (0x1401, 0x675b) => TextureFormat::Etc1A4,
        (0x1401, 0x675a) => TextureFormat::Etc1,
        (0x1401, 0x6757) => TextureFormat::A8,
        _ => return None,
    };
    let pixels = d.get(word(d, 32) as usize..)?;
    let len = (w * h * fmt.bits_per_pixel() / 8) as usize;
    Some((fmt, w, h, pixels.get(..len)?))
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

fn decode(d: &[u8]) -> Option<Pixmap> {
    let (fmt, w, h, pixels) = texture(d)?;
    let mut out = Pixmap::new(w, h)?;
    let rgba = out.data_mut().as_chunks_mut::<4>().0;
    if !zakuro_gpu::raster::decode_texture(fmt, w, h, pixels, rgba) {
        return None;
    }
    // Keep the original straight-to-premultiplied rounding, including
    // transparent sprite edges. Pixels are valid before handing back to skia.
    for [r, g, b, a] in rgba {
        let mul = |v: u8| ((v as u16 * u16::from(*a) + 127) / 255) as u8;
        *r = mul(*r);
        *g = mul(*g);
        *b = mul(*b);
    }
    Some(out)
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

pub(super) struct Art {
    pub font: Option<BitmapFont>,
    pub difficulty: [String; 5],
    pub sheets: HashMap<&'static str, Pixmap>,
    pub portraits: HashMap<u16, Option<(Pixmap, tiny_skia::IntRect)>>,
    pub roster_faces: HashMap<u16, [u8; 2]>,
    pub faces: HashMap<u16, [u8; 2]>,
    pub places: HashMap<u16, Option<Pixmap>>,
}
impl Art {
    pub fn new(t: &Title, codec: &zakuro_core::memory::TextCodec) -> Self {
        let mut sheets = HashMap::new();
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
            ("hit", "battlelow/battle_hit"),
            ("hit_digits", "NUMBERFONT/number003"),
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
            if let Some(img) = read(t, &format!("tex/stex/{name}.stex")).and_then(|d| stex(&d)) {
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
        Self {
            font,
            difficulty,
            sheets,
            portraits: HashMap::new(),
            roster_faces: read(t, "tex/stbustup.ttd")
                .and_then(|d| roster_faces(&d))
                .unwrap_or_default(),
            faces: HashMap::new(),
            places: HashMap::new(),
        }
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
    pub fn portrait(&mut self, t: &Title, id: u16) {
        if self.portraits.contains_key(&id) {
            return;
        }
        if self.portraits.len() >= 64 {
            self.portraits.clear();
        }
        let pic = portrait_source(t, id)
            .and_then(|d| stex(&d))
            .and_then(|img| {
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
                Some((
                    img,
                    tiny_skia::IntRect::from_ltrb(x as i32, y as i32, right as i32, bottom as i32)?,
                ))
            });
        self.portraits.insert(id, pic);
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
                line.pixels_mut()[offset] = PremultipliedColorU8::from_rgba(0, 0, 0, a).unwrap();
            }
            pen += g.advance as i32;
        }
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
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
        true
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
        let image = decode(&d).unwrap();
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
        assert!(decode(&d[..128 + bytes.len() - 1]).is_none());
    }
}
