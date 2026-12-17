//! Bilinear UI artwork on the device pixel grid. Keep the painter's
//! order of operations even on transparent edges. Rotated
//! rectangles still use tiny-skia's path rasterizer.
use super::*;
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Scaled {
    images: HashMap<(Layer, [i32; 4], [usize; 4]), Vec<[f32; 4]>>,
    bytes: usize,
    pub(super) covered: Option<[usize; 4]>,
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

#[inline]
fn blend(out: &mut [[u8; 4]], image: &[[f32; 4]], alpha: f32) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: checked above. No extra alignment or padding is required.
        return unsafe { blend_pairs(out, image, alpha) };
    }
    for (out, &s) in out.iter_mut().zip(image) {
        over(out, s, alpha);
    }
}

// Preserve the scalar order of operations through the final nearest-even
// conversion. In particular, do not fuse the two products into an FMA.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn blend_pairs(out: &mut [[u8; 4]], image: &[[f32; 4]], alpha: f32) {
    use std::arch::x86_64::*;
    let (pairs, tail) = out.as_chunks_mut::<2>();
    let (src, rest) = image.as_chunks::<2>();
    for (pixels, layer) in pairs.iter_mut().zip(src) {
        // SAFETY: Each layer is exactly eight floats. AVX2 was checked
        // before entering the row loop.
        unsafe {
            blend_two(pixels, _mm256_loadu_ps(layer.as_ptr().cast()), alpha);
        }
    }
    if let ([dst], [src]) = (tail, rest) {
        over(dst, *src, alpha);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn blend_two(pixels: &mut [[u8; 4]; 2], value: std::arch::x86_64::__m256, alpha: f32) {
    use std::arch::x86_64::*;
    // SAFETY: two RGBA pixels occupy exactly eight bytes. Transparent
    // pixels are premultiplied, so the same math is identity.
    unsafe {
        let s = _mm256_mul_ps(value, _mm256_set1_ps(alpha));
        let inv = _mm256_sub_ps(_mm256_set1_ps(1.), _mm256_permute_ps::<255>(s));
        let dst = _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(_mm_loadl_epi64(
            pixels.as_ptr().cast(),
        )));
        let v = _mm256_add_ps(
            _mm256_mul_ps(_mm256_mul_ps(dst, _mm256_set1_ps(UNIT)), inv),
            s,
        );
        let words = _mm256_castps_si256(_mm256_add_ps(
            _mm256_mul_ps(v, _mm256_set1_ps(255.)),
            _mm256_set1_ps(12_582_912.),
        ));
        let bytes = _mm256_shuffle_epi8(words, _mm256_set1_epi64x(0xffff_ffff_0c08_0400u64 as i64));
        let pair = _mm_unpacklo_epi32(
            _mm256_castsi256_si128(bytes),
            _mm256_extracti128_si256::<1>(bytes),
        );
        _mm_storel_epi64(pixels.as_mut_ptr().cast(), pair);
    }
}

// Process a pair of adjacent pixels per vector. Do not interpolate the
// horizontal pair separately: the reference multiplies the two weights
// before touching the source colour, then accumulates in raster order.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn sample_pairs<const TILE: bool>(
    src: &[[u8; 4]],
    stride: usize,
    xs: &[Axis],
    ys: Axis,
    pixels: &mut [[u8; 4]],
    tile: &mut [[f32; 4]],
    alpha: f32,
) {
    use std::arch::x86_64::*;
    let row = |y: usize| &src[y * stride..][..stride];
    let sample = |row: &[[u8; 4]], (i, u): (usize, f32), (j, v): (usize, f32), wy: f32| {
        let px = _mm_set_epi32(0, 0, i32::from_ne_bytes(row[j]), i32::from_ne_bytes(row[i]));
        let rgba = _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(px));
        let wx = _mm256_set_m128(_mm_set1_ps(v), _mm_set1_ps(u));
        let weight = _mm256_mul_ps(wx, _mm256_set1_ps(wy));
        _mm256_mul_ps(weight, _mm256_mul_ps(rgba, _mm256_set1_ps(UNIT)))
    };
    let [(top, a), (bottom, b)] = ys;
    let (top, bottom) = (row(top), row(bottom));
    let pair = |&[x, y]: &[Axis; 2]| {
        let mut s = sample(top, x[0], y[0], a);
        s = _mm256_add_ps(s, sample(top, x[1], y[1], a));
        s = _mm256_add_ps(s, sample(bottom, x[0], y[0], b));
        _mm256_add_ps(s, sample(bottom, x[1], y[1], b))
    };
    let (pairs, tail) = xs.as_chunks::<2>();
    if TILE {
        for (xy, d) in pairs.iter().zip(tile.as_chunks_mut::<2>().0) {
            // SAFETY: two pixels occupy exactly eight floats.
            unsafe {
                _mm256_storeu_ps(d.as_mut_ptr().cast(), pair(xy));
            }
        }
    } else {
        for (xy, d) in pairs.iter().zip(pixels.as_chunks_mut::<2>().0) {
            // SAFETY: same AVX2 requirement and exactly two output pixels.
            unsafe {
                blend_two(d, pair(xy), alpha);
            }
        }
    }
    if let [x] = tail {
        let mut s = [0.; 4];
        // SAFETY: a clipped last column has just one complete RGBA pixel.
        unsafe {
            _mm_storeu_ps(s.as_mut_ptr(), _mm256_castps256_ps128(pair(&[*x, *x])));
        }
        if TILE {
            tile[xs.len() - 1] = s;
        } else {
            over(&mut pixels[xs.len() - 1], s, alpha);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn enlarge(
    output: &mut [[u8; 4]],
    left: usize,
    stride: usize,
    cols: &[Axis],
    ys: impl Fn(usize) -> Axis + Send + Sync,
    pitch: usize,
    area: usize,
    alpha: f32,
    colors: &[[u8; 4]],
) {
    use std::arch::x86_64::*;
    let width = cols.len();
    let (pairs, rest) = cols.as_chunks::<2>();
    // For enlarged panels, expand each source texel and the horizontal
    // weights once. Keep the four products in the same order as sample_pairs
    // so translucent pixels round to the same byte.
    let src: Vec<_> = colors.iter().map(|c| c.map(|v| v as f32 * UNIT)).collect();
    let wx: Vec<_> = pairs
        .iter()
        .map(|[x, y]| {
            let weights = |a, b| _mm256_set_m128(_mm_set1_ps(b), _mm_set1_ps(a));
            let tap = |i: usize| (x[i].0, y[i].0, weights(x[i].1, y[i].1));
            [tap(0), tap(1)]
        })
        .collect();
    // SAFETY: AVX2 checked by the caller. The column and row indices
    // come from clamped taps. Each load reads one complete RGBA texel.
    rows(output, stride, area, |(j, row)| unsafe {
        let [(a, wy), (b, wz)] = ys(j);
        let top = &src[a * pitch..][..pitch];
        let bottom = &src[b * pitch..][..pitch];
        let dst = &mut row[left..left + width];
        let sample = |line: &[[f32; 4]], (a, b, w): (usize, usize, __m256), v| {
            let wa = _mm256_mul_ps(w, _mm256_set1_ps(v));
            let px = _mm256_set_m128(
                _mm_loadu_ps(line[b].as_ptr()),
                _mm_loadu_ps(line[a].as_ptr()),
            );
            _mm256_mul_ps(wa, px)
        };
        for (p, &[x, y]) in dst.as_chunks_mut::<2>().0.iter_mut().zip(&wx) {
            let mut s = sample(top, x, wy);
            s = _mm256_add_ps(s, sample(top, y, wy));
            s = _mm256_add_ps(s, sample(bottom, x, wz));
            s = _mm256_add_ps(s, sample(bottom, y, wz));
            blend_two(p, s, alpha);
        }
        if !rest.is_empty() {
            sample_pairs::<false>(
                colors,
                pitch,
                rest,
                ys(j),
                &mut dst[width - 1..],
                &mut [],
                alpha,
            );
        }
    });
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
        clip: Option<[usize; 4]>,
    ) -> bool {
        let [x, y, w, h] = dest;
        if w <= 0 || h <= 0 || !(0.0..=1.0).contains(&alpha) {
            return false;
        }
        let sx = dst.width() as f32 / W as f32;
        let sy = dst.height() as f32 / H as f32;
        let transform = Transform::from_scale(
            w as f32 / src.width() as f32,
            h as f32 / src.height() as f32,
        )
        .post_translate(x as f32, y as f32)
        .post_scale(sx, sy);
        if transform.is_translate() || transform.is_identity() {
            return false;
        }
        // Match tiny-skia's non-antialiased path edges. The scaled far
        // corner can land immediately below half a pixel even when the
        // nominal logical size is exact. The sampler still uses the
        // original inverse matrix, including artwork outside the canvas.
        let edge = |p: f32| (((p * 64.) as i32).saturating_add(32) >> 6).max(0) as usize;
        let (left, top) = (edge(transform.tx), edge(transform.ty));
        let stride = dst.width() as usize;
        let right = edge(transform.tx + src.width() as f32 * transform.sx).min(stride);
        let bottom =
            edge(transform.ty + src.height() as f32 * transform.sy).min(dst.height() as usize);
        if right <= left || bottom <= top {
            return false;
        }
        // An opaque selection covers the centre of its pulsing halo.
        // Cache only its exposed edges. Each strip uses the uncut sprite's
        // inverse transform, including when the sprite crosses the viewport.
        if let (Some(_), Some([x0, y0, x1, y1])) = (layer, self.covered) {
            let l = x0.clamp(left, right);
            let r = x1.clamp(left, right);
            let t = y0.clamp(top, bottom);
            let b = y1.clamp(top, bottom);
            if l < r && t < b {
                for part in [
                    [left, top, right, t],
                    [left, t, l, b],
                    [r, t, right, b],
                    [left, b, right, bottom],
                ] {
                    if part[0] < part[2]
                        && part[1] < part[3]
                        && !self.region(dst, src, layer, dest, alpha, clip, transform, part)
                    {
                        return false;
                    }
                }
                return true;
            }
        }
        self.region(
            dst,
            src,
            layer,
            dest,
            alpha,
            clip,
            transform,
            [left, top, right, bottom],
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn region(
        &mut self,
        dst: &mut Pixmap,
        src: &Pixmap,
        layer: Option<Layer>,
        dest: [i32; 4],
        alpha: f32,
        clip: Option<[usize; 4]>,
        transform: Transform,
        [left, top, right, bottom]: [usize; 4],
    ) -> bool {
        let stride = dst.width() as usize;
        let (width, height) = (right - left, bottom - top);
        let area = width * height;
        let pixels =
            &mut dst.data_mut().as_chunks_mut::<4>().0[top * stride..(top + height) * stride];
        let key = layer.map(|id| (id, dest, [left, top, right, bottom]));
        let sample = |output: &mut [[u8; 4]], cached: Option<&mut [[f32; 4]]>| {
            let Some(inv) = transform.invert() else {
                return false;
            };
            let cols: Vec<_> = (left..left + width)
                .map(|i| taps(i, src.width(), inv.sx, inv.tx))
                .collect();
            let colors = src.data().as_chunks::<4>().0;
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("avx2") {
                let ys = |j| taps(top + j, src.height(), inv.sy, inv.ty);
                let pitch = src.width() as usize;
                // SAFETY: AVX2 was detected above. The same clamped taps
                // as the scalar sampler address the two source rows.
                if let Some(tile) = cached {
                    rows(tile, width, area, |(j, row)| unsafe {
                        sample_pairs::<true>(colors, pitch, &cols, ys(j), &mut [], row, alpha)
                    });
                } else if let Some([l, t, r, b]) = self.covered {
                    // Keep taps in their original coordinates. Clipping the
                    // source instead would change rounding along the border.
                    let l = l.clamp(left, right) - left;
                    let r = r.clamp(left, right) - left;
                    rows(output, stride, area, |(j, row)| {
                        let pixels = &mut row[left..right];
                        let mut paint = |span: std::ops::Range<usize>| unsafe {
                            sample_pairs::<false>(
                                colors,
                                pitch,
                                &cols[span.clone()],
                                ys(j),
                                &mut pixels[span],
                                &mut [],
                                alpha,
                            )
                        };
                        if (t..b).contains(&(top + j)) && l < r {
                            paint(0..l);
                            paint(r..width);
                        } else {
                            paint(0..width);
                        }
                    });
                } else if area >= 8192
                    && width >= pitch * 2
                    && colors.len() <= (area / 4).min(131072)
                {
                    unsafe {
                        enlarge(output, left, stride, &cols, ys, pitch, area, alpha, colors);
                    }
                } else {
                    rows(output, stride, area, |(j, row)| unsafe {
                        sample_pairs::<false>(
                            colors,
                            pitch,
                            &cols,
                            ys(j),
                            &mut row[left..left + width],
                            &mut [],
                            alpha,
                        )
                    });
                }
                return true;
            }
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
        let [x0, y0, x1, y1] = clip.unwrap_or([left, top, right, bottom]);
        let (l, t, r, b) = (x0.max(left), y0.max(top), x1.min(right), y1.min(bottom));
        if l < r && t < b {
            let visible = &mut pixels[(t - top) * stride..(b - top) * stride];
            rows(visible, stride, (r - l) * (b - t), |(j, row)| {
                let start = (j + t - top) * width + l - left;
                blend(&mut row[l..r], &image[start..][..r - l], alpha);
            });
        }
        true
    }
}

#[test]
fn covered_panel_matches_every_exposed_pixel() {
    let mut src = Pixmap::new(93, 37).unwrap();
    for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let a = (i * 41) as u8;
        *p = [a / 4, a, a / 3, a];
    }
    for (rect, hole) in [
        ([310, 104, 451, 188], [315, 109, 732, 287]),
        ([-10, 702, 821, 77], [0, 707, 722, 790]),
        ([1140, -31, 205, 81], [1145, 0, 1316, 45]),
    ] {
        let mut dst = Pixmap::new(3840, 2160).unwrap();
        dst.fill(tiny_skia::Color::from_rgba8(7, 23, 101, 191));
        let mut full = dst.clone();
        let mut scaled = Scaled::default();
        assert!(scaled.paint(&mut full, &src, None, rect, 0.85, None));
        let covered = hole.map(|v| v * 3usize);
        scaled.covered = Some(covered);
        let mut cached = dst.clone();
        let mut warm = dst.clone();
        let layer = Some(Layer::Sprite("party", rect, 0, 0));
        assert!(scaled.paint(&mut warm, &src, layer, rect, 0.15, None));
        let bytes = scaled.bytes;
        assert!(scaled.paint(&mut cached, &src, layer, rect, 0.85, None));
        assert_eq!(bytes, scaled.bytes);
        assert!(scaled.paint(&mut dst, &src, None, rect, 0.85, None));
        let [l, t, r, b] = covered;
        for image in [&mut full, &mut dst, &mut cached] {
            for row in image.pixels_mut().chunks_exact_mut(3840).take(b).skip(t) {
                row[l..r.min(3840)].fill(tiny_skia::PremultipliedColorU8::TRANSPARENT);
            }
        }
        assert!(dst.data() == full.data(), "{rect:?}");
        assert!(cached.data() == full.data(), "cached {rect:?}");
    }
}

#[test]
fn pulse_matches_bilinear_on_translucent_and_opaque_pixels() {
    let mut src = Pixmap::new(86, 49).unwrap();
    for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let a = (i * 79) as u8;
        *p = [a / 3, a / 2, a, a];
    }
    for height in [720, 800, 900, 1080, 1440, 2160] {
        let mut dst = Pixmap::new(height * 16 / 9, height).unwrap();
        dst.fill(tiny_skia::Color::from_rgba8(9, 34, 66, 183));
        let mut reference = dst.clone();
        let mut cache = Scaled::default();
        for (rect, alpha) in [
            ([16, 20, 302, 108], 0.77),
            ([16, 20, 302, 108], 0.91),
            ([810, 294, 408, 70], 1.),
            ([211, 26, 501, 115], 0.65),
            ([-19, 673, 440, 55], 0.85),
            ([35, 561, 263, 131], 0.73),
            ([35, 561, 263, 131], 0.91),
            ([1031, -11, 265, 187], 0.84),
            ([9, 139, 207, 88], 1.),
            ([-17, 217, 113, 503], 1.),
            ([-50, 530, 1380, 194], 1.),
        ] {
            let layer = if alpha == 1. || rect[0] == 211 || rect[0] == -19 {
                None
            } else {
                Some(Layer::Portrait(1, 53, 0))
            };
            Ui::blit(&mut reference, src.as_ref(), rect, alpha);
            assert!(cache.paint(&mut dst, &src, layer, rect, alpha, None));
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

#[test]
fn moving_district_preview_matches_bilinear_on_each_draw() {
    let mut src = Pixmap::new(256, 192).unwrap();
    let dest = [892, 26, 322, 190];
    for height in [800, 1080, 1920, 2160] {
        let mut dst = Pixmap::new(height * 16 / 9, height).unwrap();
        dst.fill(tiny_skia::Color::from_rgba8(5, 9, 20, 255));
        let mut reference = dst.clone();
        let mut scaled = Scaled::default();
        for (frame, alpha) in [0.33, 0.615, 1.].into_iter().enumerate() {
            for (i, pixel) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let n = (i * 31 + frame * 19) as u8;
                *pixel = [n, n / 4, 255 - n, 255];
            }
            Ui::blit(&mut reference, src.as_ref(), dest, alpha);
            assert!(scaled.paint(&mut dst, &src, None, dest, alpha, None));
            assert!(dst.data() == reference.data(), "{height} {alpha}");
        }
    }
}

#[test]
fn blend_matches_single_pixel_math_at_each_pulse_phase() {
    for width in [1, 2, 3, 7, 32, 513] {
        let image: Vec<_> = (0..width)
            .map(|i| {
                let a = ((i * 31) % 256) as f32 * UNIT;
                [a * 0.2, a * 0.95, a * 0.8, a]
            })
            .collect();
        let mut dst: Vec<_> = (0..width)
            .map(|i| [i as u8, (i * 17) as u8, 8, 255])
            .collect();
        let mut reference = dst.clone();
        for phase in 0..48 {
            let p = 0.5 + 0.5 * (phase as f32 * std::f32::consts::TAU / 48.).cos();
            for opacity in [0.70 + 0.30 * p, 0.74 + 0.25 * p, 0.65 + 0.31 * p, 1.] {
                blend(&mut dst, &image, opacity);
                for (out, &s) in reference.iter_mut().zip(&image) {
                    over(out, s, opacity);
                }
                assert_eq!(dst, reference);
            }
        }
    }
}
