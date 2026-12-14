//! Reuse the result of expensive bilinear draws. Precomposing a sprite on
//! transparent black changes rounding on translucent edges. Reuse it only
//! over identical destination pixels, at the exact same device coordinates.
use super::*;
use std::collections::HashMap;
use tiny_skia::IntRect;

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub(super) enum Layer {
    TitleStrip,
    Panel,
    ListPanel([i32; 4]),
    Row,
    Party,
    KeyBack(bool),
    Sprite(&'static str, [i32; 4], u32, u32),
    Portrait(u16, u32, u32),
}

type Key = (Layer, [i32; 4]);

struct Tile {
    used: u64,
    before: Option<Pixmap>,
    after: Pixmap,
}

#[derive(Default)]
pub(super) struct Cache {
    tiles: HashMap<Key, Tile>,
    bytes: usize,
    drawing: bool,
    pub(super) glyphs: Glyphs,
    pub(super) scaled: super::scaled::Scaled,
}

impl Ui {
    pub(super) fn cached(&mut self, layer: Layer, dest: [i32; 4], draw: impl FnOnce(&mut Self)) {
        if !self.cache.drawing && !self.damage.begin_draw(dest) {
            return;
        }
        let [x, y, w, h] = dest;
        if self.cache.drawing
            || w < 4
            || h < 4
            || (matches!(layer, Layer::Party) && (w < h || h < 35))
        {
            return draw(self);
        }
        let key = (layer, dest);
        let (sx, sy) = self.density();
        // At integral density these painters always overwrite the
        // entire tile with an opaque base. Other draws depend on the backdrop.
        let integral = sx.fract() == 0. && sy.fract() == 0.;
        // The title backdrop is the first painter on a clear canvas.
        let opaque = layer == Layer::TitleStrip
            || integral
                && matches!(
                    layer,
                    Layer::Panel
                        | Layer::ListPanel(_)
                        | Layer::Row
                        | Layer::Party
                        | Layer::KeyBack(_)
                );
        let fringe = i32::from(!integral);
        let l = ((x as f32 * sx).floor() as i32 - fringe).max(0);
        let t = ((y as f32 * sy).floor() as i32 - fringe).max(0);
        let r = (((x + w) as f32 * sx).ceil() as i32 + fringe).min(self.canvas.width() as i32);
        let b = (((y + h) as f32 * sy).ceil() as i32 + fringe).min(self.canvas.height() as i32);
        if l >= r || t >= b {
            return draw(self);
        }
        let stride = self.canvas.width() as usize * 4;
        let first = t as usize * stride + l as usize * 4;
        let pitch = (r - l) as usize * 4;
        let bytes = pitch * (b - t) as usize * if opaque { 1 } else { 2 };
        if let Some(tile) = self.cache.tiles.get_mut(&key) {
            let pixels = &mut self.canvas.data_mut()[first..];
            if tile.before.as_ref().is_none_or(|image| {
                image
                    .data()
                    .chunks_exact(pitch)
                    .zip(pixels.chunks(stride))
                    .all(|(a, b)| a == &b[..pitch])
            }) {
                tile.used = self.generation;
                for (src, dst) in tile
                    .after
                    .data()
                    .chunks_exact(pitch)
                    .zip(pixels.chunks_mut(stride))
                {
                    dst[..pitch].copy_from_slice(src);
                }
                return;
            }
            // A changing background (e.g. an animated selection) is cheaper
            // to paint directly than to replace the stored pair every tick.
            return draw(self);
        }
        const LIMIT: usize = 64 << 20;
        if bytes > LIMIT / 4 {
            return draw(self);
        }
        if self.damage.replaying() {
            return draw(self);
        }
        if self.cache.bytes + bytes > LIMIT {
            // Don't let an animated sprite evict the fixed panels under it.
            // Retain the working set of the current and preceding draw.
            self.cache
                .tiles
                .retain(|_, tile| self.generation.wrapping_sub(tile.used) <= 1);
            self.cache.bytes = self
                .cache
                .tiles
                .values()
                .map(|t| t.after.data().len() + t.before.as_ref().map_or(0, |p| p.data().len()))
                .sum();
            if self.cache.bytes + bytes > LIMIT {
                return draw(self);
            }
        }
        let rect = IntRect::from_ltrb(l, t, r, b).unwrap();
        let before = (!opaque).then(|| self.canvas.clone_rect(rect).unwrap());
        self.cache.drawing = true;
        // Opaque rows cover the centre on every use of this tile. Keep its
        // flat base but don't scale artwork beneath them. Fractional edges
        // still need the original background for antialiasing.
        if integral {
            if let Layer::ListPanel([x, y, w, h]) = layer {
                let (sx, sy) = (sx as usize, sy as usize);
                self.cache.scaled.covered = Some([
                    x.max(0) as usize * sx,
                    y.max(0) as usize * sy,
                    (x + w).max(0) as usize * sx,
                    (y + h).max(0) as usize * sy,
                ]);
            }
        }
        draw(self);
        self.cache.scaled.covered = None;
        self.cache.drawing = false;
        let after = self.canvas.clone_rect(rect).unwrap();
        self.cache.tiles.insert(
            key,
            Tile {
                used: self.generation,
                before,
                after,
            },
        );
        self.cache.bytes += bytes;
    }
}

// Cache coverage, never the colour or background. Keep the exact subpixel
// pen and device scale to preserve hinting and accumulated advance errors.
#[derive(Default)]
pub(super) struct Glyphs {
    masks: HashMap<(char, bool, [u32; 4]), ([u32; 4], Vec<(u32, f32)>)>,
    bytes: usize,
}

impl Glyphs {
    pub(super) fn paint(
        &mut self,
        canvas: &mut Pixmap,
        damage: &mut damage::Damage,
        font: &FontArc,
        glyph: ab_glyph::Glyph,
        c: char,
        bold: bool,
        col: u32,
    ) {
        let key = (
            c,
            bold,
            [
                glyph.position.x,
                glyph.position.y,
                glyph.scale.x,
                glyph.scale.y,
            ]
            .map(f32::to_bits),
        );
        if self.bytes > 8 << 20 || self.masks.len() >= 8192 {
            self.masks.clear();
            self.bytes = 0;
        }
        let (bounds, mask) = self.masks.entry(key).or_insert_with(|| {
            let mut mask = Vec::new();
            let mut bounds = [canvas.width(), canvas.height(), 0, 0];
            if let Some(outline) = font.outline_glyph(glyph) {
                let b = outline.px_bounds();
                outline.draw(|i, j, coverage| {
                    let (x, y) = (
                        (b.min.x as i32 + i as i32) as u32,
                        (b.min.y as i32 + j as i32) as u32,
                    );
                    if coverage != 0. && x < canvas.width() && y < canvas.height() {
                        bounds[0] = bounds[0].min(x);
                        bounds[1] = bounds[1].min(y);
                        bounds[2] = bounds[2].max(x + 1);
                        bounds[3] = bounds[3].max(y + 1);
                        mask.push((y * canvas.width() + x, coverage));
                    }
                });
            }
            self.bytes += mask.capacity() * std::mem::size_of::<(u32, f32)>();
            (bounds, mask)
        });
        damage.include_pixels(*bounds);
        if !damage.hits(canvas, *bounds) {
            return;
        }
        let [_, r, g, b] = col.to_be_bytes();
        let rgba = [r, g, b, 255];
        let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
        for &(at, coverage) in mask.iter() {
            let dst = &mut pixels[at as usize];
            if coverage == 1. {
                *dst = rgba;
            } else {
                for (channel, next) in dst.iter_mut().zip(rgba) {
                    let old = *channel as f32;
                    *channel = (old + (next as f32 - old) * coverage) as u8;
                }
            }
        }
    }
}
