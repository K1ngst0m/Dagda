//! Bilinear UI artwork on the device pixel grid. Keep the painter's
//! order of operations even on transparent edges. Rotated or fractional
//! rectangles still use tiny-skia's path rasterizer.
use super::*;
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Scaled {
    images: HashMap<(Layer, [i32; 4]), Vec<[f32; 4]>>,
    bytes: usize,
}

const UNIT: f32 = 1. / 255.;
type Axis = [(usize, f32); 2];

fn taps(at: usize, len: u32, scale: f32, offset: f32) -> Axis {
    let p = (at as f32 + 0.5) * scale + offset;
    let frac = (p + 0.5).fract();
    let index = |v: f32| (v as usize).min(len as usize - 1);
    [(index(p - 0.5), 1. - frac), (index(p - 0.5 + 1.), frac)]
}

#[inline]
fn over(out: &mut [u8; 4], s: [f32; 4], alpha: f32) {
    if s[3] == 0. {
        return;
    }
    let inv = 1. - s[3] * alpha;
    for k in 0..4 {
        let v = (out[k] as f32 * UNIT) * inv + s[k] * alpha;
        // At 1.5 * 2^23 the f32 spacing is one. Adding a byte
        // rounds to nearest-even and leaves it in the low eight bits.
        out[k] = (v * 255. + 12_582_912.).to_bits() as u8;
    }
}

fn rows<T: Send>(
    data: &mut [T],
    stride: usize,
    area: usize,
    draw: impl Fn((usize, &mut [T])) + Sync + Send,
) {
    // Limit the fan-out even on a many-core host. Each band owns its rows.
    if area >= 65536 {
        let half = (data.len() / stride / 2).max(1);
        data.par_chunks_exact_mut(stride)
            .with_min_len(half)
            .enumerate()
            .for_each(draw);
    } else {
        data.chunks_exact_mut(stride).enumerate().for_each(draw);
    }
}

impl Scaled {
    pub(super) fn paint(
        &mut self,
        dst: &mut Pixmap,
        src: &Pixmap,
        layer: Option<Layer>,
        dest: [i32; 4],
        alpha: f32,
    ) -> bool {
        let [x, y, w, h] = dest;
        if w <= 0 || h <= 0 || !(0.0..=1.0).contains(&alpha) {
            return false;
        }
        let sx = dst.width() as f32 / W as f32;
        let sy = dst.height() as f32 / H as f32;
        let edges = [x as f32 * sx, y as f32 * sy, w as f32 * sx, h as f32 * sy];
        if edges.iter().any(|n| n.fract() != 0.) {
            return false;
        }
        // Clip the destination only. Sample positions still refer to the
        // original transform, including artwork extending past the viewport.
        let [left, top, _, _] = edges.map(|v| v as usize);
        let stride = dst.width() as usize;
        let right = (((x + w) as f32 * sx) as usize).min(stride);
        let bottom = (((y + h) as f32 * sy) as usize).min(dst.height() as usize);
        if right <= left
            || bottom <= top
            || (edges[2] == src.width() as f32 && edges[3] == src.height() as f32)
        {
            return false;
        }
        let (width, height) = (right - left, bottom - top);
        let area = width * height;
        let pixels =
            &mut dst.data_mut().as_chunks_mut::<4>().0[top * stride..(top + height) * stride];
        let key = layer.map(|id| (id, dest));
        let sample = |output: &mut [[u8; 4]], cached: Option<&mut [[f32; 4]]>| {
            let transform = Transform::from_scale(
                w as f32 / src.width() as f32,
                h as f32 / src.height() as f32,
            )
            .post_translate(x as f32, y as f32)
            .post_scale(sx, sy);
            let Some(inv) = transform.invert() else {
                return false;
            };
            let cols: Vec<_> = (left..left + width)
                .map(|i| taps(i, src.width(), inv.sx, inv.tx))
                .collect();
            let colors = src.data().as_chunks::<4>().0;
            let sample_line = |j: usize| {
                let ys = taps(top + j, src.height(), inv.sy, inv.ty);
                cols.iter().map(move |xs| {
                    let mut value = [0.; 4];
                    for (row, wy) in ys {
                        for &(i, wx) in xs {
                            let px = colors[row * src.width() as usize + i];
                            for c in 0..4 {
                                value[c] += (wx * wy) * (px[c] as f32 * UNIT);
                            }
                        }
                    }
                    value
                })
            };
            if let Some(tile) = cached {
                rows(tile, width, area, |(j, row)| {
                    for (out, s) in row.iter_mut().zip(sample_line(j)) {
                        *out = s;
                    }
                });
            } else {
                rows(output, stride, area, |(j, row)| {
                    for (out, s) in row[left..left + width].iter_mut().zip(sample_line(j)) {
                        over(out, s, alpha);
                    }
                });
            }
            true
        };
        // Only the pulse and the portraits above it require unrounded values
        // between frames. Other draws can blend directly into the canvas.
        let Some(key) = key.filter(|_| area <= 786432) else {
            return sample(pixels, None);
        };
        if !self.images.contains_key(&key) {
            let bytes = area * 16;
            if self.bytes + bytes > 32 << 20 {
                self.images.clear();
                self.bytes = 0;
            }
            let mut tile = vec![[0.; 4]; area];
            if !sample(pixels, Some(&mut tile)) {
                return false;
            }
            self.images.insert(key, tile);
            self.bytes += bytes;
        }
        let image = &self.images[&key];
        rows(pixels, stride, area, |(j, row)| {
            for (out, &s) in row[left..left + width]
                .iter_mut()
                .zip(&image[j * width..][..width])
            {
                over(out, s, alpha);
            }
        });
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
        let mut cache = Scaled::default();
        for (rect, alpha) in [
            ([16, 20, 302, 108], 0.77),
            ([16, 20, 302, 108], 0.91),
            ([810, 294, 408, 70], 1.),
            ([-50, 530, 1380, 194], 1.),
        ] {
            let layer = if alpha == 1. {
                None
            } else {
                Some(Layer::Portrait(1, 53, 0))
            };
            Ui::blit(&mut reference, src.as_ref(), rect, alpha);
            assert!(cache.paint(&mut dst, &src, layer, rect, alpha));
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
