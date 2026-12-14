//! The menu's pulsing highlight changes opacity on every tick. Cache
//! unrounded premultiplied samples so the changing backdrop still blends
//! just once. Use the regular painter at fractional edges or under rotation.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Glows {
    images: HashMap<([i32; 4], u32), Vec<[f32; 4]>>,
    bytes: usize,
}

const UNIT: f32 = 1.0 / 255.0;

impl Glows {
    pub(super) fn paint(
        &mut self,
        dst: &mut Pixmap,
        src: &Pixmap,
        tint: u32,
        dest: [i32; 4],
        alpha: f32,
    ) -> bool {
        let [x, y, w, h] = dest;
        if x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > W as i32 || y + h > H as i32 {
            return false;
        }
        let sx = dst.width() as f32 / W as f32;
        let sy = dst.height() as f32 / H as f32;
        let edges = [x as f32 * sx, y as f32 * sy, w as f32 * sx, h as f32 * sy];
        if edges.iter().any(|n| n.fract() != 0.) {
            return false;
        }
        let [left, top, width, height] = edges.map(|n| n as usize);
        let stride = dst.width() as usize;
        if width == 0
            || height == 0
            || left + width > stride
            || top + height > dst.height() as usize
        {
            return false;
        }
        let key = (dest, tint);
        if !self.images.contains_key(&key) {
            let transform = Transform::from_scale(
                w as f32 / src.width() as f32,
                h as f32 / src.height() as f32,
            )
            .post_translate(x as f32, y as f32)
            .post_scale(sx, sy);
            let Some(inv) = transform.invert() else {
                return false;
            };
            let bytes = width * height * 16;
            if bytes > 12 << 20 {
                return false;
            }
            if self.bytes + bytes > 32 << 20 {
                self.images.clear();
                self.bytes = 0;
            }
            let axis = |at: usize, len: u32, scale: f32, offset: f32| {
                let p = (at as f32 + 0.5) * scale + offset;
                let frac = (p + 0.5).fract();
                let index = |v: f32| (v as usize).min(len as usize - 1);
                [(index(p - 0.5), 1. - frac), (index(p - 0.5 + 1.), frac)]
            };
            let cols: Vec<_> = (left..left + width)
                .map(|i| axis(i, src.width(), inv.sx, inv.tx))
                .collect();
            let colors = src.data().as_chunks::<4>().0;
            let mut pixels = Vec::with_capacity(width * height);
            for j in top..top + height {
                let rows = axis(j, src.height(), inv.sy, inv.ty);
                for col in &cols {
                    let mut value = [0.; 4];
                    for (row, wy) in rows {
                        for &(i, wx) in col {
                            let px = colors[row * src.width() as usize + i];
                            for c in 0..4 {
                                value[c] += (wx * wy) * (px[c] as f32 * UNIT);
                            }
                        }
                    }
                    pixels.push(value);
                }
            }
            self.images.insert(key, pixels);
            self.bytes += bytes;
        }
        let pixels = dst.data_mut().as_chunks_mut::<4>().0;
        let image = &self.images[&key];
        for (y, row) in image.chunks_exact(width).enumerate() {
            let start = (top + y) * stride + left;
            for (out, s) in pixels[start..start + width].iter_mut().zip(row) {
                if s[3] == 0. {
                    continue;
                }
                let inv = 1. - s[3] * alpha;
                for k in 0..4 {
                    let v = (out[k] as f32 * UNIT) * inv + s[k] * alpha;
                    // At 1.5 * 2^23 the f32 spacing is one. Adding a byte
                    // rounds to nearest-even and leaves it in the low eight bits.
                    out[k] = (v * 255. + 12_582_912.).to_bits() as u8;
                }
            }
        }
        true
    }
}

#[test]
fn pulse_matches_bilinear_on_translucent_and_opaque_pixels() {
    let mut src = Pixmap::new(86, 49).unwrap();
    for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let a = (i * 79) as u8;
        *p = [a / 3, a / 2, a, a];
    }
    for height in [720, 1080, 1440, 2160] {
        let mut dst = Pixmap::new(height * 16 / 9, height).unwrap();
        dst.fill(tiny_skia::Color::from_rgba8(9, 34, 66, 183));
        let mut reference = dst.clone();
        let mut cache = Glows::default();
        for (rect, alpha) in [
            ([16, 20, 302, 108], 0.77),
            ([16, 20, 302, 108], 0.91),
            ([810, 294, 408, 70], 1.),
        ] {
            Ui::blit(&mut reference, src.as_ref(), rect, alpha);
            assert!(cache.paint(&mut dst, &src, 0, rect, alpha));
            assert_eq!(
                dst.data()
                    .iter()
                    .zip(reference.data())
                    .filter(|(a, b)| a != b)
                    .count(),
                0,
                "{height} {rect:?} {alpha}"
            );
        }
    }
}
