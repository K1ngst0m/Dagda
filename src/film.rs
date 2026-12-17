//! Fixed-aspect Mobiclip playback. Only fit the decoded movie while its
//! player is running. Live cameras, dialogue and scene resolves use Hor+.
use crate::projection::BASE;
use zakuro_core::memory::Memory;

pub fn playing(memory: &Memory) -> bool {
    // The process also exists during allocation and teardown. Its state
    // becomes 5 with the decoder open and returns to 14 after shutdown.
    let Some(task) = memory.plain_read32(0x58803c) else {
        return false;
    };
    (0x100000..0x40000000).contains(&task)
        && memory.plain_read32(task + 0x10) == Some(5)
        && memory.plain_read32(0x588038) == Some(1)
}

#[derive(Default)]
pub struct Film {
    frame: Vec<u8>,
    decoded: Vec<u8>,
}

// A movie supplies finished pixels, not the draw list used for scene
// interpolation. When the display needs one more refresh, sample a
// quiet adjacent pair. Never dissolve across a cut or duplicate a still.
#[derive(Default)]
pub struct MoviePair {
    size: (u32, u32),
    last: Vec<u8>,
    middle: Vec<u8>,
}

impl MoviePair {
    pub fn clear(&mut self) {
        self.last.clear();
    }

    pub fn push(&mut self, pixels: &[u8], size: (u32, u32), due: bool) -> Option<&[u8]> {
        // The normal decoder view is 400x240 with an optional border.
        // An enhanced movie can instead have several million texels.
        if pixels.is_empty() || pixels.len() > 1 << 20 {
            self.clear();
            return None;
        }
        let mut sample = false;
        if due && size == self.size && self.last.len() == pixels.len() {
            let mut diff = 0;
            let mut edges = 0;
            for (&a, &b) in self.last.iter().zip(pixels) {
                let delta = a.abs_diff(b);
                diff += usize::from(delta);
                edges += usize::from(delta > 48);
            }
            if diff > 0 && diff < pixels.len() * 3 && edges * 100 < pixels.len() {
                self.middle.resize(pixels.len(), 0);
                for ((o, &a), &b) in self.middle.iter_mut().zip(&self.last).zip(pixels) {
                    *o = (u16::from(a) + u16::from(b)).div_ceil(2) as u8;
                }
                sample = self.middle != self.last && self.middle != pixels;
            }
        }
        self.size = size;
        self.last.clear();
        self.last.extend_from_slice(pixels);
        sample.then_some(&self.middle)
    }
}

#[test]
fn movie_history_does_not_cross_a_cut_or_reuse_a_still() {
    let mut pair = MoviePair::default();
    let base = [10; 16];
    let next = [12; 16];
    let size = (2, 2);
    assert!(pair.push(&base, size, true).is_none());
    assert!(pair.push(&base, size, true).is_none());
    assert_eq!(pair.push(&next, size, true), Some(&[11; 16][..]));
    assert!(pair.push(&[180; 16], size, true).is_none());
    assert!(pair.push(&[182; 16], (1, 4), true).is_none());
    pair.clear();
    assert!(pair.push(&[184; 16], (1, 4), true).is_none());
    assert!(pair.push(&[186; 16], (1, 4), false).is_none());
}

// A decoded movie can reach the display as a point-sampled 2x–4x blit.
// Undo only exact replication so the final sampler works on real neighbors.
// A single distinct subpixel (including alpha) keeps the full resolution.
fn unpack<const N: usize>(src: &[u8], dst: &mut Vec<u8>) -> bool {
    let stride = 400 * N * 4;
    dst.clear();
    dst.reserve(400 * 240 * 4);
    for rows in src.chunks_exact(stride * N) {
        if rows[stride..] != rows[..stride * (N - 1)] {
            return false;
        }
        for block in rows[..stride].chunks_exact(N * 4) {
            if block[4..] != block[..4 * (N - 1)] {
                return false;
            }
            dst.extend_from_slice(&block[..4]);
        }
    }
    true
}

// The symmetric border rounds out to whole texels. Crop its fractional
// excess at presentation so a 400-wide movie stays exactly 1200 at 720p.
pub fn crop(w: u32, h: u32, aspect: f32) -> [f32; 4] {
    let (w, h) = (w as f32, h as f32);
    let width = w.min(h * aspect);
    let height = h.min(w / aspect);
    [(w - width) * 0.5, (h - height) * 0.5, width, height]
}

// Low-frequency light from the two edges of the image. Only sample the
// interior to avoid the codec's thin black rim. Interpolate between bands
// so high-resolution playback doesn't require blurring the full surface.
fn light(src: &[u8], w: usize, h: usize, sides: bool, far: bool) -> [[u8; 4]; 17] {
    let (along, across) = if sides { (h, w) } else { (w, h) };
    std::array::from_fn(|band| {
        let mut sum = [0u32; 3];
        for i in 0..16 {
            let a = ((band * 16 + i) * along / 256)
                .saturating_sub(along / 32)
                .min(along - 1);
            for j in 0..8 {
                let b = (j + 2) * across / 80;
                let b = if far { across - 1 - b } else { b };
                let (x, y) = if sides { (b, a) } else { (a, b) };
                let pixel = &src[(y * w + x) * 4..];
                for k in 0..3 {
                    sum[k] += u32::from(pixel[k]);
                }
            }
        }
        let [r, g, b] = sum.map(|c| (c / (16 * 8 * 4)) as u8);
        [r, g, b, 255]
    })
}

fn shade(stops: &[[u8; 4]; 17], at: usize, span: usize) -> [u8; 4] {
    let (i, t) = (at * 16 / span, at * 16 % span);
    std::array::from_fn(|c| {
        ((usize::from(stops[i][c]) * (span - t) + usize::from(stops[i + 1][c]) * t) / span) as u8
    })
}

impl Film {
    pub fn fit<'a>(
        &'a mut self,
        src: &'a [u8],
        w: u32,
        h: u32,
        aspect: f32,
    ) -> (&'a [u8], u32, u32) {
        let repeated = match (w, h) {
            (800, 480) => unpack::<2>(src, &mut self.decoded),
            (1200, 720) => unpack::<3>(src, &mut self.decoded),
            (1600, 960) => unpack::<4>(src, &mut self.decoded),
            _ => false,
        };
        let (src, w, h) = if repeated {
            (self.decoded.as_slice(), 400, 240)
        } else {
            (src, w, h)
        };
        if aspect == BASE {
            return (src, w, h);
        }
        let sides = aspect > BASE;
        let (w, h) = (w as usize, h as usize);
        let width = w
            .max((h as f32 * aspect).ceil() as usize)
            .next_multiple_of(2);
        let height = h
            .max((w as f32 / aspect).ceil() as usize)
            .next_multiple_of(2);
        let (left, top) = ((width - w) / 2, (height - h) / 2);
        let first = light(src, w, h, sides, false);
        let last = light(src, w, h, sides, true);
        self.frame.resize(width * height * 4, 0);
        for (y, row) in self.frame.chunks_exact_mut(width * 4).enumerate() {
            // Extend the last source texel by one so bilinear filtering
            // never blends background colour into the picture.
            if y + 1 == top || y == top + h {
                let at = if y < top { 0 } else { (h - 1) * w * 4 };
                row.copy_from_slice(&src[at..at + w * 4]);
            } else if y < top || y >= top + h {
                // On narrow screens the light runs along the top/bottom.
                let edge = if y < top { &first } else { &last };
                for (x, p) in row.chunks_exact_mut(4).enumerate() {
                    p.copy_from_slice(&shade(edge, x, w));
                }
            } else {
                let (before, row) = row.split_at_mut(left * 4);
                let (image, after) = row.split_at_mut(w * 4);
                let offset = (y - top) * w * 4;
                image.copy_from_slice(&src[offset..offset + w * 4]);
                if sides {
                    for (strip, stops) in [(&mut *before, &first), (&mut *after, &last)] {
                        let color = shade(stops, y, h);
                        for p in strip.chunks_exact_mut(4) {
                            p.copy_from_slice(&color);
                        }
                    }
                    if let Some(edge) = before.last_chunk_mut::<4>() {
                        edge.copy_from_slice(&image[..4]);
                    }
                    if let Some(edge) = after.first_chunk_mut::<4>() {
                        edge.copy_from_slice(&image[image.len() - 4..]);
                    }
                }
            }
        }
        (&self.frame, width as u32, height as u32)
    }
}

#[test]
fn preserve_every_movie_pixel_and_dim_the_extensions() {
    let mut film = Film::default();
    let src = [160u8, 120, 80, 255].repeat(400 * 240);
    for (ratio, width, height) in [
        (crate::projection::TALL, 400, 250),
        (crate::projection::WIDE, 428, 240),
        (crate::projection::ULTRA, 560, 240),
    ] {
        let (out, w, h) = film.fit(&src, 400, 240, ratio);
        assert_eq!((w, h), (width, height));
        assert_eq!(out[..4], [40, 30, 20, 255]);
        assert_eq!(out[out.len() - 4..], [40, 30, 20, 255]);
        for y in 0..240 {
            let start = (((h - 240) / 2 + y) * w + (w - 400) / 2) as usize * 4;
            assert_eq!(&out[start..start + 1600], &src[y as usize * 1600..][..1600]);
        }
    }
}

#[test]
fn only_collapse_exact_copies_of_movie_texels() {
    let mut movie = Film::default();
    let source: Vec<_> = (0..400 * 240)
        .flat_map(|i| [i as u8, (i / 400) as u8, 63, 255])
        .collect();
    for n in [2, 3, 4] {
        let w = 400 * n;
        let h = 240 * n;
        let mut expanded = Vec::new();
        for row in source.chunks_exact(1600) {
            let line: Vec<_> = row
                .chunks_exact(4)
                .flat_map(|p| p.repeat(n as usize))
                .collect();
            expanded.extend(line.repeat(n as usize));
        }
        assert_eq!(
            movie.fit(&expanded, w, h, BASE),
            (source.as_slice(), 400, 240)
        );
        let (fit, fw, fh) = movie.fit(&expanded, w, h, crate::projection::WIDE);
        let [l, t, cw, ch] = crop(fw, fh, crate::projection::WIDE);
        assert!(((14. - l) * 1280. / cw - 40.).abs() < 0.001);
        assert_eq!((t, ch), (0., 240.));
        for (a, b) in fit
            .chunks_exact(fw as usize * 4)
            .zip(source.chunks_exact(1600))
        {
            assert_eq!(&a[14 * 4..414 * 4], b);
        }
        for at in [4, w as usize * 4, expanded.len() - 1] {
            expanded[at] ^= 1;
            assert_eq!(
                movie.fit(&expanded, w, h, BASE),
                (expanded.as_slice(), w, h)
            );
            expanded[at] ^= 1;
        }
    }
}
