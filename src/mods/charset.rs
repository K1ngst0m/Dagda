//! Per-profile text codec and in-place A4 glyph replacement. The USA game
//! indexes a fixed Shift-JIS glyph table. Reserve a range explicitly in
//! the manifest and keep the codepoints stable across every text asset.
use crate::{data::half, game::word, Result};
use ab_glyph::{Font, FontArc, PxScale};
use serde::Deserialize;
use std::{cell::RefCell, collections::BTreeMap};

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
thread_local! { static ACTIVE:RefCell<Codec>=RefCell::new(Codec::default()); }
pub fn decode(ch: char) -> char {
    ACTIVE.with_borrow(|map| map.decode.get(&ch).copied().unwrap_or(ch))
}
pub fn encode(ch: char) -> char {
    ACTIVE.with_borrow(|map| map.encode.get(&ch).copied().unwrap_or(ch))
}
impl Codec {
    pub fn install(self) {
        ACTIVE.set(self)
    }
    pub fn new(alphabet: &str) -> Result<Self> {
        let mut out = Self::default();
        if alphabet.is_empty() {
            return Err("Empty font alphabet".into());
        }
        // First-level Kanji in the four TsukuMin CMAPs, 0x889F..0x9872.
        for (position, ch) in alphabet.chars().enumerate() {
            if position >= 2965 || ch.is_control() || ch.is_ascii() || ch.is_whitespace() {
                return Err(
                    format!("Invalid character {ch:?} at alphabet index {position}").into(),
                );
            }
            let index = position as u16 + 94;
            let trail = index % 188;
            let cp = ((0x88 + index / 188) << 8) | (0x40 + trail + u16::from(trail >= 63));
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

    pub fn rasterize(&self, font: &FontArc, src: &[u8]) -> Result<Vec<u8>> {
        if src.len() < 84 || !src.starts_with(b"CFNT") || &src[20..24] != b"FINF" || src[35] != 2 {
            return Err("Expected the USA TsukuMin Shift-JIS font".into());
        }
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
        if half(t, 10) != 11
            || !(8..=32).contains(&cell)
            || !(8..=32).contains(&height)
            || nx == 0
            || ny == 0
            || nx * (cell + 1) > w
            || ny * (height + 1) > h
            || w % 8 != 0
            || h % 8 != 0
            || page != w * h / 2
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
                    4,
                ) as usize;
                let px = &mut sheet[bit / 8];
                *px = (*px & !(15 << (bit % 8))) | (a << (bit % 8));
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
        Codec::new(s).unwrap().install();
        for ch in s.chars() {
            assert_eq!(decode(encode(ch)), ch);
        }
        assert_eq!(encode('A'), 'A');
        Codec::default().install();
        assert_eq!(encode('载'), '载');
    }
}
