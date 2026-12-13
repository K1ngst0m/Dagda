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
    pub fn fit<'a>(&'a mut self, src: &[u8], w: u32, h: u32, aspect: f32) -> (&'a [u8], u32, u32) {
        let sides = aspect > BASE;
        let (w, h) = (w as usize, h as usize);
        let width = w.max((h as f32 * aspect).round() as usize);
        let height = h.max((w as f32 / aspect).round() as usize);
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
        (crate::projection::WIDE, 427, 240),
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
