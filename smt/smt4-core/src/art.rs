//! LZ11 decoding and clamped bilinear sampling for native HUD artwork.
fn word(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(d[i..i + 4].try_into().unwrap())
}
pub fn decompress(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 17 {
        return None;
    }
    let mut n = (word(bytes, 0) >> 8) as usize;
    let mut stream = bytes[4..].iter().copied().map(usize::from);
    if n == 0 {
        n = word(bytes.get(4..8)?, 0) as usize;
        stream.nth(3)?;
    }
    if n > 32 * 1024 * 1024 {
        return None;
    }
    let mut data = Vec::with_capacity(n);
    while data.len() < n {
        let flags = stream.next()?;
        for k in 0..8 {
            if data.len() >= n {
                break;
            }
            let b = stream.next()?;
            if flags & (128 >> k) == 0 {
                data.push(b as u8);
                continue;
            }
            let (len, tail) = match b >> 4 {
                0 => {
                    let b = (b << 8) + stream.next()?;
                    ((b >> 4) + 17, b & 15)
                }
                1 => {
                    let b = ((b & 15) << 16) + (stream.next()? << 8) + stream.next()?;
                    ((b >> 4) + 273, b & 15)
                }
                len => (len + 1, b & 15),
            };
            let distance = (tail << 8) + stream.next()? + 1;
            if distance > data.len() || len > n - data.len() {
                return None;
            }
            for _ in 0..len {
                data.push(data[data.len() - distance])
            }
        }
    }
    Some(data)
}
pub const UNIT: f32 = 1. / 255.;
pub type Axis = [(usize, f32); 2];

#[inline]
pub fn taps(at: usize, len: u32, scale: f32, offset: f32) -> Axis {
    let p = (at as f32 + 0.5) * scale + offset;
    let frac = (p + 0.5).fract();
    let index = |v: f32| (v as usize).min(len as usize - 1);
    [(index(p - 0.5), 1. - frac), (index(p - 0.5 + 1.), frac)]
}

#[inline]
pub fn over(out: &mut [u8; 4], s: [f32; 4], alpha: f32) {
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
pub fn blend(out: &mut [[u8; 4]], image: &[[f32; 4]], alpha: f32) {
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
/// # Safety
/// Requires AVX2 on this CPU.
pub unsafe fn blend_two(pixels: &mut [[u8; 4]; 2], value: std::arch::x86_64::__m256, alpha: f32) {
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
/// # Safety
/// The caller must verify that AVX2 is available.
pub unsafe fn sample_pairs<const TILE: bool>(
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
