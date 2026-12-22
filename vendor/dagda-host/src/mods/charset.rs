//! Per-profile text codec and A4/A8 font generation. The USA game
//! indexes a fixed Shift-JIS glyph table. Reserve a range explicitly in
//! the manifest and keep the codepoints stable across every text asset.
use super::{half, word, Result};
use ab_glyph::{Font, FontArc, PxScale};
use serde::Deserialize;
use std::collections::BTreeMap;
use zakuro_core::memory::TextCodec;

const LEVEL_ONE: usize = 2965;
const LEVEL_TWO: usize = 3390;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typeface {
    pub file: String,
    pub alphabet: String,
}
#[derive(Default)]
pub struct Codec {
    decode: BTreeMap<char, char>,
    encode: BTreeMap<char, char>,
    slots: BTreeMap<u16, char>,
}
pub fn nfc(s: &str) -> std::borrow::Cow<'_, str> {
    icu_normalizer::ComposingNormalizerBorrowed::new_nfc().normalize(s)
}
impl Codec {
    pub fn encoding(&self) -> TextCodec {
        if self.decode.is_empty() {
            TextCodec::ShiftJis
        } else {
            TextCodec::Aliases(std::sync::Arc::new(self.decode.clone()))
        }
    }
    pub fn encode(&self, ch: char) -> char {
        self.encode.get(&ch).copied().unwrap_or(ch)
    }
    // A native kanji which has been reassigned must be declared as an
    // alias too. Encoding its old bytes would silently display another glyph.
    pub fn checked_alias(&self, ch: char) -> Result<char> {
        let encoded = self.encode(ch);
        if self
            .decode
            .get(&encoded)
            .is_some_and(|&decoded| decoded != ch)
        {
            return Err(
                format!("Add {ch:?} to the font alphabet: its Shift-JIS slot is in use").into(),
            );
        }
        Ok(encoded)
    }
    pub fn new(alphabet: &str) -> Result<Self> {
        let alphabet = nfc(alphabet);
        let mut out = Self::default();
        if alphabet.is_empty() {
            return Err("Empty font alphabet".into());
        }
        // JIS X 0208 rows 16–47 and 48–84. Skip the unassigned
        // positions after 0x9872 and the trail byte 0x7F in each row.
        for (position, ch) in alphabet.chars().enumerate() {
            if position >= LEVEL_ONE + LEVEL_TWO
                || ch.is_control()
                || ch.is_ascii()
                || ch.is_whitespace()
            {
                return Err(
                    format!("Invalid character {ch:?} at alphabet index {position}").into(),
                );
            }
            let (base, n) = if position < LEVEL_ONE {
                (0x88, position)
            } else {
                (0x98, position - LEVEL_ONE)
            };
            let index = n as u16 + 94;
            let trail = index % 188;
            let lead = base + index / 188;
            let lead = if lead >= 0xa0 { lead + 0x40 } else { lead };
            let cp = (lead << 8) | (0x40 + trail + u16::from(trail >= 63));
            let bytes = cp.to_be_bytes();
            let (s, bad) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&bytes);
            let alias = s.chars().next().ok_or("Missing codepoint")?;
            if bad
                || out.decode.insert(alias, ch).is_some()
                || out.encode.insert(ch, alias).is_some()
            {
                return Err(format!("Duplicate or invalid character in alphabet: {ch:?}").into());
            }
            out.slots.insert(cp, ch);
        }
        Ok(out)
    }

    // Short BCFNT and Rodin sheets need additional glyphs. Keep
    // the existing glyph IDs and CMAPs, then append ranges for level two.
    fn expand(&self, src: &[u8]) -> Result<Vec<u8>> {
        let extra = self.slots.len() - LEVEL_ONE;
        let c = word(src, 40) as usize;
        let m = word(src, 44) as usize;
        let pages = half(src, 68) as usize;
        let sheet = word(src, 64) as usize;
        let per_page = half(src, 72) as usize * half(src, 74) as usize;
        let metrics_header = src.get(c..c + 8).ok_or("Missing CWDH")?;
        let original = usize::from(half(metrics_header, 2)) + 1;
        if word(src, 36) != 60
            || word(src, 80) != 128
            || per_page == 0
            || c != 136 + pages * sheet
            || !matches!(original, 3720 | 3721)
            || m != c + 16 + (original * 3).next_multiple_of(4)
            || m >= src.len()
            || half(src, c) != 0
            || word(src, c + 4) != 0
            || &src[c - 8..c - 4] != b"CWDH"
        {
            return Err("Unsupported BCFNT layout".into());
        }
        let count = original + extra;
        let new_pages = count.div_ceil(per_page);
        if new_pages < pages || new_pages > u16::MAX as usize {
            return Err("Invalid BCFNT pages".into());
        }
        let pixels = (new_pages - pages) * sheet;
        let metrics = (count * 3).next_multiple_of(4) - (original * 3).next_multiple_of(4);
        let delta = pixels + metrics;
        if delta > 2 * 1024 * 1024 {
            return Err("Oversized BCFNT extension".into());
        }
        let mut out = src[..c - 8].to_vec();
        out.resize(c - 8 + pixels, 0);
        out.extend_from_slice(&src[c - 8..m - 8]);
        out.resize(m - 8 + delta, 0);
        out.extend_from_slice(&src[m - 8..]);
        fn put(data: &mut [u8], at: usize, v: usize) {
            data[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
        }
        put(&mut out, 40, c + pixels);
        put(&mut out, 44, m + delta);
        put(&mut out, 56, word(src, 56) as usize + pixels);
        out[68..70].copy_from_slice(&(new_pages as u16).to_le_bytes());
        put(
            &mut out,
            c + pixels - 4,
            word(src, c - 4) as usize + metrics,
        );
        out[c + pixels + 2..c + pixels + 4].copy_from_slice(&((count - 1) as u16).to_le_bytes());
        let mut current = m;
        loop {
            if current + 14 > src.len() {
                return Err("Invalid BCFNT CMAP chain".into());
            }
            let next = word(src, current + 8) as usize;
            if next == 0 {
                break;
            }
            if next < current + 14 {
                return Err("Invalid BCFNT CMAP link".into());
            }
            put(&mut out, current + delta + 8, next + delta);
            current = next;
        }
        let mut link = current + delta + 8;
        let mut blocks = word(src, 16) as usize;
        let mut keys = self
            .slots
            .keys()
            .skip(LEVEL_ONE)
            .copied()
            .enumerate()
            .peekable();
        while let Some((i, start)) = keys.next() {
            let mut end = start;
            while keys.next_if(|&(_, cp)| cp == end + 1).is_some() {
                end += 1;
            }
            let at = out.len();
            put(&mut out, link, at + 8);
            out.extend_from_slice(b"CMAP");
            out.resize(at + 24, 0);
            put(&mut out, at + 4, 24);
            out[at + 8..at + 10].copy_from_slice(&start.to_le_bytes());
            out[at + 10..at + 12].copy_from_slice(&end.to_le_bytes());
            out[at + 20..at + 22].copy_from_slice(&((original + i) as u16).to_le_bytes());
            link = at + 16;
            blocks += 1;
        }
        let size = out.len();
        put(&mut out, 12, size);
        put(&mut out, 16, blocks);
        Ok(out)
    }

    pub fn rasterize(&self, font: &FontArc, src: &[u8]) -> Result<Vec<u8>> {
        if src.len() < 84 || !src.starts_with(b"CFNT") || &src[20..24] != b"FINF" || src[35] != 2 {
            return Err("Expected the USA BCFNT Shift-JIS font".into());
        }
        let extended;
        let src = if self.slots.len() > LEVEL_ONE && half(src, word(src, 40) as usize + 2) < 6400 {
            extended = self.expand(src)?;
            &extended[..]
        } else {
            src
        };
        let t = src
            .get(word(src, 36) as usize..)
            .and_then(|s| s.get(..24))
            .ok_or("Missing TGLP")?;
        let cell = t[0] as usize;
        let height = t[1] as usize;
        let (page, nx, ny, w, h) = (
            word(t, 4) as usize,
            half(t, 12) as usize,
            half(t, 14) as usize,
            half(t, 16) as usize,
            half(t, 18) as usize,
        );
        let bits = match half(t, 10) {
            11 => 4,
            8 => 8,
            _ => return Err("Unsupported BCFNT sheet".into()),
        };
        if !(8..=32).contains(&cell)
            || !(8..=32).contains(&height)
            || nx == 0
            || ny == 0
            || nx * (cell + 1) > w
            || ny * (height + 1) > h
            || w % 8 != 0
            || h % 8 != 0
            || page != w * h * bits / 8
        {
            return Err("Unsupported TGLP layout".into());
        }
        let tex = word(t, 20) as usize;
        let c = word(src, 40) as usize;
        let cw = src.get(c..c + 8).ok_or("Missing CWDH")?;
        let first = half(cw, 0) as usize;
        let last = half(cw, 2) as usize;
        let mut ids = BTreeMap::new();
        let mut off = word(src, 44) as usize;
        for _ in 0..128 {
            if off == 0 {
                break;
            }
            let map = src
                .get(off..)
                .filter(|v| v.len() >= 14)
                .ok_or("Missing CMAP")?;
            let (low, high, kind) = (half(map, 0), half(map, 2), half(map, 4));
            if low > high || kind > 1 {
                return Err("Unsupported CMAP".into());
            }
            for (&key, &ch) in self.slots.range(low..=high) {
                let d = (key - low) as usize;
                let index = if kind == 0 {
                    half(map, 12) as usize + d
                } else {
                    half(map.get(12 + 2 * d..14 + 2 * d).ok_or("Invalid CMAP")?, 0) as usize
                };
                if index < first
                    || index > last
                    || index >= nx * ny * half(t, 8) as usize
                    || ids.insert(index, ch).is_some()
                {
                    return Err("Invalid or duplicate glyph slot".into());
                }
            }
            off = word(map, 8) as usize;
        }
        if ids.len() != self.slots.len() {
            return Err("Font does not contain all reserved slots".into());
        }
        let mut out = src.to_vec();
        for (idx, ch) in ids {
            let id = font.glyph_id(ch);
            if id.0 == 0 {
                return Err(format!("No glyph for {ch:?} in package typeface").into());
            }
            let mut glyph = id.with_scale(PxScale::from(height as f32));
            let outline = font
                .outline_glyph(glyph.clone())
                .ok_or_else(|| format!("No outline for {ch:?}"))?;
            let b = outline.px_bounds();
            let fit = (cell as f32 / b.width())
                .min(height as f32 / b.height())
                .min(1.35);
            glyph.scale = PxScale::from(height as f32 * fit);
            let outline = font.outline_glyph(glyph).ok_or("Empty glyph")?;
            let b = outline.px_bounds();
            let (x0, y0) = (
                (cell as i32 - b.width() as i32) / 2,
                (height as i32 - b.height() as i32) / 2,
            );
            let mut ink = vec![0; cell * height];
            outline.draw(|x, y, a| {
                let x = x as i32 + x0;
                let y = y as i32 + y0;
                if (0..cell as i32).contains(&x) && (0..height as i32).contains(&y) {
                    ink[y as usize * cell + x as usize] = (a * 19.).round().min(15.) as u8;
                }
            });
            let wi = c + 8 + 3 * (idx - first);
            out.get_mut(wi..wi + 3)
                .ok_or("Missing glyph metric")?
                .copy_from_slice(&[0, cell as u8, cell as u8]);
            let start = tex + page * (idx / (nx * ny));
            let sheet = out
                .get_mut(start..start + page)
                .ok_or("Missing font sheet")?;
            let (left, top) = (1 + idx % nx * (cell + 1), 1 + idx / nx % ny * (height + 1));
            for (i, a) in ink.into_iter().enumerate() {
                let bit = zakuro_gpu::format::morton_offset(
                    (left + i % cell) as u32,
                    (top + i / cell) as u32,
                    w as u32,
                    bits as u32,
                ) as usize;
                let px = &mut sheet[bit / 8];
                *px = if bits == 8 {
                    a * 17
                } else {
                    (*px & !(15 << (bit % 8))) | (a << (bit % 8))
                };
            }
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alphabet_roundtrips() {
        assert!(Codec::new("载载").is_err());
        assert!(Codec::new("载\n").is_err());
        let s = "载入완료é";
        let c = Codec::new(s).unwrap();
        for ch in s.chars() {
            assert_eq!(c.encoding().character(c.encode(ch)), ch);
        }
        assert_eq!(c.encode('A'), 'A');
        let c = Codec::default();
        assert_eq!(c.encode('载'), '载');
    }

    #[test]
    fn extended_alphabet_roundtrips_both_kanji_levels() {
        let letters = (0x4e00..)
            .filter_map(char::from_u32)
            .take(6355)
            .collect::<String>();
        assert!(Codec::new(&(letters.clone() + "완")).is_err());
        let codec = Codec::new(&letters).unwrap();
        let keys = codec.slots.keys().copied().collect::<Vec<_>>();
        assert_eq!(&keys[2964..2966], &[0x9872, 0x989f]);
        assert_eq!(keys.last(), Some(&0xeaa4));
        assert!(keys.windows(2).any(|p| p == [0x9ffc, 0xe040]));
        for (&key, &ch) in &codec.slots {
            let alias = codec.encode[&ch];
            let text = alias.to_string();
            let (bytes, _, bad) = encoding_rs::SHIFT_JIS.encode(&text);
            assert!(!bad);
            assert_eq!(bytes.as_ref(), key.to_be_bytes());
        }
    }
}
