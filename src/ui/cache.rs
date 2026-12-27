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
    Strip(Option<[i32; 4]>),
    Row,
    Party,
    KeyBack(bool),
    Sprite(&'static str, [i32; 4], u32, u32),
    Portrait(u16, u32, u32),
}

type Key = (Layer, [i32; 4]);

struct Tile {
    used: u64,
    prefetched: bool,
    before: Option<Pixmap>,
    after: Pixmap,
}

#[derive(Default)]
pub(super) struct Cache {
    tiles: HashMap<Key, Tile>,
    bytes: usize,
    drawing: bool,
    primed: u8,
    prepared: u8,
    touched: usize,
    app: u8,
    rows: Option<Pixmap>,
    staging: Option<(Pixmap, Vec<Option<crate::battle::Unit>>)>,
    pub(super) glyphs: Glyphs,
    pub(super) lines: Lines,
    pub(super) scaled: super::scaled::Scaled,
}

impl Ui {
    // A transparent canvas can still be backed by shared zero pages.
    // Spread the first writes over spare ticks before the field appears.
    // The cache is reset on resize and the live pixels stay unchanged.
    fn prepare_canvas(&mut self) {
        let data = self.canvas.data_mut();
        let start = self.cache.touched;
        let end = (start + (1 << 20)).min(data.len());
        for byte in data[start..end].iter_mut().step_by(4096) {
            *byte = std::hint::black_box(*byte);
        }
        self.cache.touched = end;
    }

    // One transparent background per spare refresh. The four compact
    // chart sizes correspond to key hints and the area banner. Actual
    // draws must still match the tile bounds and underlying pixels.
    pub(crate) fn prepare_static_art(&mut self) {
        self.prepare_canvas();
        let i = self.cache.primed;
        if i > 4 {
            return self.prepare_app_tile();
        }
        if self.density().0 > 3. || self.density().1 > 3. {
            return;
        }
        let Some(mut staging) = Pixmap::new(self.canvas.width(), self.canvas.height()) else {
            return;
        };
        let damage = std::mem::take(&mut self.damage);
        std::mem::swap(&mut self.canvas, &mut staging);
        if i == 0 {
            let (_, t, _, h) = crate::controls::list_geometry(Page::Load);
            self.slot_background(t, h);
        } else {
            let (l, t) = crate::map::FieldKeys::CHART;
            let border = if i == 1 || i == 3 { 50 } else { 82 };
            let inset = if i > 2 { 40 } else { 0 };
            self.panel(l - 5, t - 45 + inset, 262, 192 + border - inset);
        }
        std::mem::swap(&mut self.canvas, &mut staging);
        self.damage = damage;
        self.cache.primed += 1;
    }

    // Build one tile in a gap between presentations. Don't draw
    // into the live canvas, invalidate damage or cache a particular save.
    // A size change replaces this cache along with all device coordinates.
    pub(crate) fn prepare_party_tile(&mut self, system: &zakuro_core::System) {
        use crate::controls::{CAMP_LEFT, PARTY_COMMAND_TOP, PARTY_COMMAND_WIDTH};
        const TILES: usize = 1 + 12; // Command strip and party slots.
        let index = usize::from(self.cache.prepared);
        let (sx, sy) = self.density();
        if index >= TILES || sx > 3. || sy > 3. {
            return;
        }
        // Leave room for the entire set before starting, so preparing
        // the last row doesn't evict the first. At fractional scales the
        // normal tile lookup also compares every background byte.
        if index == 0 && self.cache.bytes > 24 << 20 {
            self.cache.trim(self.generation);
        }
        let Some((mut staging, roster)) = self.cache.staging.take().or_else(|| {
            Some((
                Pixmap::new(self.canvas.width(), self.canvas.height())?,
                crate::menu::roster(&system.memory),
            ))
        }) else {
            return;
        };
        self.prepare_canvas();
        let damage = std::mem::take(&mut self.damage);
        std::mem::swap(&mut self.canvas, &mut staging);
        if index == 0 {
            self.strip(CAMP_LEFT, PARTY_COMMAND_TOP - 33, PARTY_COMMAND_WIDTH, 193);
        } else {
            let slot = index - 1;
            if let (Some(Some(unit)), Some(title)) = (roster.get(slot), &system.title) {
                self.art.portrait(title, unit.portrait);
            }
            self.preview_slot(&roster, slot, None);
        }
        std::mem::swap(&mut self.canvas, &mut staging);
        self.damage = damage;
        self.cache.prepared += 1;
        if index + 1 < TILES {
            self.cache.staging = Some((staging, roster));
        }
    }

    // Prime the common ten-row list in Camp. Paint on the
    // actual panel so fractional edges see their original backdrop. A
    // different row count or layout still takes the normal checked path.
    fn prepare_app_tile(&mut self) {
        let i = self.cache.app;
        let (sx, sy) = self.density();
        if i > 10 || !(2.0..=3.).contains(&sx) || !(2.0..=3.).contains(&sy) {
            return;
        }
        let (x, y, w, h) = crate::controls::geometry(crate::game::View {
            page: Page::List,
            mode: crate::camp::APP,
            ..Default::default()
        });
        let Some(mut staging) = self
            .cache
            .rows
            .take()
            .or_else(|| Pixmap::new(self.canvas.width(), self.canvas.height()))
        else {
            return;
        };
        let damage = std::mem::take(&mut self.damage);
        std::mem::swap(&mut self.canvas, &mut staging);
        let key = if i == 0 {
            (Layer::Panel, [x - 14, y - 65, w + 28, h * 10 + 79])
        } else {
            (Layer::Row, [x, y + h * i32::from(i - 1), w, h])
        };
        let [l, t, width, height] = key.1;
        if i == 0 {
            self.panel(l, t, width, height);
        } else {
            self.metal_row(l, t, width, height);
        }
        if let Some(tile) = self.cache.tiles.get_mut(&key) {
            tile.prefetched = true;
        }
        std::mem::swap(&mut self.canvas, &mut staging);
        self.damage = damage;
        self.cache.app += 1;
        if i < 10 {
            self.cache.rows = Some(staging);
        }
    }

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
                    Layer::Panel | Layer::Strip(_) | Layer::Row | Layer::Party | Layer::KeyBack(_)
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
            // Protect speculative work from eviction only until first use.
            tile.prefetched = false;
            if tile.restore(&mut self.canvas, first, stride, pitch) {
                tile.used = self.generation;
                return;
            }
            // A changing background (e.g. an animated selection) is cheaper
            // to paint directly than to replace the stored pair every tick.
            return draw(self);
        }
        // At 3x density the party and the adjacent list occupy more
        // than 64 MiB together. Keep both across a page change.
        let limit = if sx >= 2. && sy >= 2. {
            128 << 20
        } else {
            64 << 20
        };
        if bytes > limit / 4 {
            return draw(self);
        }
        if self.damage.replaying() {
            return draw(self);
        }
        if self.cache.bytes + bytes > limit {
            // Don't let an animated sprite evict the fixed panels under it.
            // Retain the working set of the current and preceding draw.
            self.cache.trim(self.generation);
            if self.cache.bytes + bytes > limit {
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
            if let Layer::Strip(Some([x, y, w, h])) = layer {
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
                prefetched: false,
                before,
                after,
            },
        );
        self.cache.bytes += bytes;
    }
}

impl Tile {
    fn restore(&self, canvas: &mut Pixmap, first: usize, stride: usize, pitch: usize) -> bool {
        let pixels = &mut canvas.data_mut()[first..];
        if self.before.as_ref().is_some_and(|image| {
            image
                .data()
                .chunks_exact(pitch)
                .zip(pixels.chunks(stride))
                .any(|(a, b)| a != &b[..pitch])
        }) {
            return false;
        }
        for (src, dst) in self
            .after
            .data()
            .chunks_exact(pitch)
            .zip(pixels.chunks_mut(stride))
        {
            dst[..pitch].copy_from_slice(src);
        }
        true
    }
}

// Only replay a caption against exactly the backdrop that received the
// shadow and ink. A brightening command or a moving portrait must repaint.
#[derive(Default)]
pub(super) struct Lines {
    tiles: HashMap<([u32; 4], u32, bool), (String, Tile)>,
    bytes: usize,
}
impl Lines {
    pub(super) fn paint(
        &mut self,
        canvas: &mut Pixmap,
        rect: IntRect,
        tf: Transform,
        text: &str,
        color: u32,
        bold: bool,
        paint: impl FnOnce(&mut Pixmap),
    ) {
        let key = ([tf.tx, tf.ty, tf.sx, tf.sy].map(f32::to_bits), color, bold);
        let stride = canvas.width() as usize * 4;
        let first = rect.top() as usize * stride + rect.left() as usize * 4;
        let pitch = rect.width() as usize * 4;
        if let Some((caption, tile)) = self.tiles.get(&key) {
            if caption == text && tile.restore(canvas, first, stride, pitch) {
                return;
            }
            return paint(canvas);
        }
        let bytes = 2 * pitch * rect.height() as usize + text.len();
        if bytes > 1 << 20 {
            return paint(canvas);
        }
        if self.bytes + bytes > 8 << 20 || self.tiles.len() >= 512 {
            self.tiles.clear();
            self.bytes = 0;
        }
        let before = canvas.clone_rect(rect);
        paint(canvas);
        if let (Some(before), Some(after)) = (before, canvas.clone_rect(rect)) {
            self.tiles.insert(
                key,
                (
                    text.to_owned(),
                    Tile {
                        used: 0,
                        prefetched: false,
                        before: Some(before),
                        after,
                    },
                ),
            );
            self.bytes += bytes;
        }
    }
}

impl Cache {
    fn trim(&mut self, generation: u64) {
        self.tiles
            .retain(|_, tile| tile.prefetched || generation.wrapping_sub(tile.used) <= 1);
        self.bytes = self
            .tiles
            .values()
            .map(|t| t.after.data().len() + t.before.as_ref().map_or(0, |p| p.data().len()))
            .sum();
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
