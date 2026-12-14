//! Guest render targets are often read back, downsampled and immediately
//! rebound as textures. Work on pairs of rows: every four source words in
//! Morton order are one 2x2 block, and the row offsets repeat every tile.

type Pixel = [u8; 4];

#[inline]
fn unpack([lo, hi]: [u8; 2]) -> Pixel {
    let r = hi & 0xf8;
    let g = (hi << 5) | ((lo >> 3) & 0x1c);
    let b = lo << 3;
    [r | (r >> 5), g | (g >> 6), b | (b >> 5), 255]
}

#[cfg(feature = "vulkan")]
#[inline]
fn pack([r, g, b, _]: Pixel) -> [u8; 2] {
    [((g & 0x1c) << 3) | (b >> 3), (r & 0xf8) | (g >> 5)]
}

const PAIRS: [usize; 4] = [0, 8, 32, 40];

// Each input format gets a fixed-width load and a constant decoder.
// Walk row pairs rather than computing a Morton address per output pixel.
#[inline(always)]
fn unpack_tile<const N: usize, const FLIP: bool>(
    format: crate::texture::TextureFormat,
    bytes: &[u8],
    dst: &mut [Pixel],
    stride: usize,
) {
    let words: &[[u8; N]; 64] = bytes.as_chunks::<N>().0.try_into().unwrap();
    for (pair, base) in PAIRS.into_iter().enumerate() {
        let pair = if FLIP { 3 - pair } else { pair };
        let (even, odd) = dst[2 * pair * stride..].split_at_mut(stride);
        let (a, b) = (&mut even[..8], &mut odd[..8]);
        let (a, b) = if FLIP { (b, a) } else { (a, b) };
        for (x, dx) in [0, 1, 4, 5, 16, 17, 20, 21].into_iter().enumerate() {
            a[x] = crate::texture::decode_bytes(format, &words[base + dx]);
            b[x] = crate::texture::decode_bytes(format, &words[base + dx + 2]);
        }
    }
}

fn decode_rgba<const FLIP: bool>(bytes: &[u8], dst: &mut [Pixel], stride: usize) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: each input block and output row is checked before use.
        return unsafe { avx::unpack_rgba::<FLIP>(bytes, dst, stride) };
    }
    unpack_tile::<4, FLIP>(crate::texture::TextureFormat::Rgba8, bytes, dst, stride);
}

/// Decode a full tile into a possibly wider atlas. ETC levels with no
/// previous version are decoded in a single pass by the caller.
pub(super) fn decode(
    format: crate::texture::TextureFormat,
    bytes: &[u8],
    dst: &mut [Pixel],
    stride: usize,
) {
    use crate::texture::TextureFormat::*;
    match format {
        Rgb565 => decode_565::<false>(bytes, dst, stride),
        Rgba8 => decode_rgba::<false>(bytes, dst, stride),
        Rgb8 => unpack_tile::<3, false>(Rgb8, bytes, dst, stride),
        Rgba5551 => unpack_tile::<2, false>(Rgba5551, bytes, dst, stride),
        Rgba4 => unpack_tile::<2, false>(Rgba4, bytes, dst, stride),
        La8 => unpack_tile::<2, false>(La8, bytes, dst, stride),
        Hilo8 => unpack_tile::<2, false>(Hilo8, bytes, dst, stride),
        L8 => unpack_tile::<1, false>(L8, bytes, dst, stride),
        A8 => unpack_tile::<1, false>(A8, bytes, dst, stride),
        La4 => unpack_tile::<1, false>(La4, bytes, dst, stride),
        Etc1 | Etc1A4 => {
            let mut tile = [[0; 4]; 64];
            crate::pack::untile_etc1::<false>(
                bytes,
                tile.as_flattened_mut(),
                (8, 8),
                format == Etc1A4,
            );
            for (y, row) in tile.chunks_exact(8).enumerate() {
                dst[y * stride..][..8].copy_from_slice(row);
            }
        }
        L4 | A4 | Unknown(_) => {
            for y in 0..8 {
                for x in 0..8 {
                    dst[y * stride + x] =
                        crate::texture::sample_texel(bytes, format, 8, x as u32, y as u32);
                }
            }
        }
    }
}

#[cfg(feature = "vulkan")]
pub(super) fn upload(
    format: crate::format::ColorFormat,
    bytes: &[u8],
    dst: &mut [Pixel],
    stride: usize,
) {
    use crate::format::ColorFormat as C;
    use crate::texture::TextureFormat as T;
    match format {
        C::Rgb565 => decode_565::<true>(bytes, dst, stride),
        C::Rgba8 => decode_rgba::<true>(bytes, dst, stride),
        C::Rgb8 => unpack_tile::<3, true>(T::Rgb8, bytes, dst, stride),
        C::Rgb5A1 => unpack_tile::<2, true>(T::Rgba5551, bytes, dst, stride),
        C::Rgba4 => unpack_tile::<2, true>(T::Rgba4, bytes, dst, stride),
    }
}

#[cfg(feature = "vulkan")]
#[inline(always)]
fn pack_tile<const N: usize>(
    format: crate::format::ColorFormat,
    src: &[Pixel],
    stride: usize,
    bytes: &mut [u8],
) {
    let words: &mut [[u8; N]; 64] = bytes.as_chunks_mut::<N>().0.try_into().unwrap();
    for (pair, base) in PAIRS.into_iter().enumerate() {
        let a = &src[(7 - 2 * pair) * stride..][..8];
        let b = &src[(6 - 2 * pair) * stride..][..8];
        for (x, dx) in [0, 1, 4, 5, 16, 17, 20, 21].into_iter().enumerate() {
            format.encode(a[x], &mut words[base + dx]);
            format.encode(b[x], &mut words[base + dx + 2]);
        }
    }
}

#[cfg(feature = "vulkan")]
pub(super) fn readback(
    format: crate::format::ColorFormat,
    src: &[Pixel],
    stride: usize,
    bytes: &mut [u8],
) {
    use crate::format::ColorFormat::*;
    match format {
        Rgb565 => encode_565_flipped(src, stride, bytes),
        #[cfg(target_arch = "x86_64")]
        Rgba8 if std::is_x86_feature_detected!("avx2") => {
            // SAFETY: AVX2 is present and the kernel bounds every load and store.
            unsafe { avx::pack_rgba(src, stride, bytes) }
        }
        Rgba8 => pack_tile::<4>(Rgba8, src, stride, bytes),
        Rgb8 => pack_tile::<3>(Rgb8, src, stride, bytes),
        Rgb5A1 => pack_tile::<2>(Rgb5A1, src, stride, bytes),
        Rgba4 => pack_tile::<2>(Rgba4, src, stride, bytes),
    }
}

#[cfg(all(test, feature = "vulkan"))]
#[test]
fn all_surface_formats_match_scalar_dma_in_both_directions() {
    use crate::format::{morton_interleave, ColorFormat::*};
    let stride = 23;
    let mut source = vec![[0; 4]; 7 * stride + 8];
    let mut state = 102030405u32;
    for byte in source.as_flattened_mut() {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        *byte = (state >> 24) as u8;
    }
    for fmt in [Rgba8, Rgb8, Rgb565, Rgb5A1, Rgba4] {
        let n = fmt.bytes_per_pixel();
        let mut bytes = vec![0; 64 * n];
        let mut expected = bytes.clone();
        let mut decoded = vec![[9; 4]; source.len()];
        let mut check = decoded.clone();
        for y in 0..8 {
            for x in 0..8 {
                let start = morton_interleave(x, y) as usize * n;
                let index = (7 - y as usize) * stride + x as usize;
                fmt.encode(source[index], &mut expected[start..start + n]);
                check[index] = fmt.decode(&expected[start..start + n]);
            }
        }
        readback(fmt, &source, stride, &mut bytes);
        assert_eq!(bytes, expected, "{fmt:?}");
        upload(fmt, &bytes, &mut decoded, stride);
        assert_eq!(decoded, check, "{fmt:?}");
    }
}

pub(super) fn decode_565<const FLIP: bool>(bytes: &[u8], dst: &mut [Pixel], stride: usize) {
    let words: &[[u8; 2]; 64] = bytes.as_chunks::<2>().0.try_into().unwrap();
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the CPU supports AVX2. The routines use bounded rows.
        return unsafe { avx::decode::<FLIP>(words, dst, stride) };
    }
    for (y, base) in PAIRS.into_iter().enumerate() {
        let pair = if FLIP { 3 - y } else { y };
        let (first, second) = dst[2 * pair * stride..].split_at_mut(stride);
        let (first, second) = if FLIP {
            (second, first)
        } else {
            (first, second)
        };
        let a = &mut first[..8];
        let b = &mut second[..8];
        for (x, dx) in [0, 4, 16, 20].into_iter().enumerate() {
            let i = base + dx;
            a[x * 2] = unpack(words[i]);
            a[x * 2 + 1] = unpack(words[i + 1]);
            b[x * 2] = unpack(words[i + 2]);
            b[x * 2 + 1] = unpack(words[i + 3]);
        }
    }
}

#[cfg(feature = "vulkan")]
pub(super) fn encode_565_flipped(src: &[Pixel], stride: usize, bytes: &mut [u8]) {
    let words: &mut [[u8; 2]; 64] = bytes.as_chunks_mut::<2>().0.try_into().unwrap();
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the CPU supports AVX2. The routines use bounded rows.
        return unsafe { avx::encode(src, stride, words) };
    }
    for (y, base) in PAIRS.into_iter().enumerate() {
        let a = &src[(7 - 2 * y) * stride..][..8];
        let b = &src[(6 - 2 * y) * stride..][..8];
        for (x, dx) in [0, 4, 16, 20].into_iter().enumerate() {
            let i = base + dx;
            words[i] = pack(a[x * 2]);
            words[i + 1] = pack(a[x * 2 + 1]);
            words[i + 2] = pack(b[x * 2]);
            words[i + 3] = pack(b[x * 2 + 1]);
        }
    }
}

// Four consecutive Morton samples make one pixel in the next mip.
// Expand before averaging: averaging five-bit values would change the
// rounding of highlights and those errors compound at the next level.
pub(crate) fn halve_565(
    input: &[u8],
    input_width: u32,
    output: &mut [u8],
    output_width: u32,
    (width, height): (u32, u32),
) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 is available, and every tile is a checked subslice.
        return unsafe { avx::halve(input, input_width, output, output_width, (width, height)) };
    }
    for y in (0..height).step_by(4) {
        for x in (0..width).step_by(4) {
            let from = crate::morton(x * 2, y * 2, input_width, 2);
            let to = crate::morton(x, y, output_width, 2);
            let src = input[from..from + 128].as_chunks::<8>().0;
            for (four, out) in src.iter().zip(output[to..to + 32].as_chunks_mut::<2>().0) {
                let (mut r, mut g, mut b) = (2u16, 2u16, 2u16);
                for sample in four.as_chunks::<2>().0 {
                    let v = u16::from_le_bytes(*sample);
                    let (x, y, z) = (v >> 11, (v >> 5) & 63, v & 31);
                    r += (x << 3) | (x >> 2);
                    g += (y << 2) | (y >> 4);
                    b += (z << 3) | (z >> 2);
                }
                *out = (((r >> 5) << 11) | ((g >> 4) << 5) | (b >> 5)).to_le_bytes();
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod avx {
    use super::*;
    use std::arch::x86_64::*;

    // One vector holds two four-pixel rows in Morton order, or a
    // whole linear row. Reverse the ABGR bytes within each pixel while
    // exchanging the middle two pairs of each 4x2 block.
    #[target_feature(enable = "avx2")]
    fn swap_rgba(row: __m256i) -> __m256i {
        let order = _mm_setr_epi8(3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12);
        _mm256_shuffle_epi8(row, _mm256_broadcastsi128_si256(order))
    }

    #[cfg(feature = "vulkan")]
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn pack_rgba(src: &[Pixel], stride: usize, bytes: &mut [u8]) {
        let blocks: &mut [[u8; 32]; 8] = bytes.as_chunks_mut::<32>().0.try_into().unwrap();
        for (pair, base) in PAIRS.into_iter().enumerate() {
            let a = &src[(7 - 2 * pair) * stride..][..8];
            let b = &src[(6 - 2 * pair) * stride..][..8];
            // SAFETY: rows and blocks contain exactly 32 bytes. PAIRS is
            // in pixels and the right half of the tile is 16 pixels later.
            unsafe {
                let a = swap_rgba(_mm256_loadu_si256(a.as_ptr().cast()));
                let b = swap_rgba(_mm256_loadu_si256(b.as_ptr().cast()));
                let lo = _mm256_unpacklo_epi64(a, b);
                let hi = _mm256_unpackhi_epi64(a, b);
                let left = _mm256_permute2x128_si256::<0x20>(lo, hi);
                let right = _mm256_permute2x128_si256::<0x31>(lo, hi);
                _mm256_storeu_si256(blocks[base / 8].as_mut_ptr().cast(), left);
                _mm256_storeu_si256(blocks[base / 8 + 2].as_mut_ptr().cast(), right);
            }
        }
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn unpack_rgba<const FLIP: bool>(src: &[u8], dst: &mut [Pixel], stride: usize) {
        let blocks: &[[u8; 32]; 8] = src.as_chunks::<32>().0.try_into().unwrap();
        for (pair, base) in PAIRS.into_iter().enumerate() {
            let pair = if FLIP { 3 - pair } else { pair };
            let (top, bottom) = dst[pair * 2 * stride..].split_at_mut(stride);
            let (a, b) = (&mut top[..8], &mut bottom[..8]);
            let (a, b) = if FLIP { (b, a) } else { (a, b) };
            // SAFETY: the two source blocks and disjoint rows each span 32 bytes.
            unsafe {
                let left = swap_rgba(_mm256_loadu_si256(blocks[base / 8].as_ptr().cast()));
                let right = swap_rgba(_mm256_loadu_si256(blocks[base / 8 + 2].as_ptr().cast()));
                let lo = _mm256_permute2x128_si256::<0x20>(left, right);
                let hi = _mm256_permute2x128_si256::<0x31>(left, right);
                _mm256_storeu_si256(a.as_mut_ptr().cast(), _mm256_unpacklo_epi64(lo, hi));
                _mm256_storeu_si256(b.as_mut_ptr().cast(), _mm256_unpackhi_epi64(lo, hi));
            }
        }
    }

    // A tile contains 16 consecutive 2x2 blocks. Horizontal adds keep
    // 128-bit lanes separate until we put the final pairs back in order.
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn halve(
        input: &[u8],
        input_width: u32,
        output: &mut [u8],
        output_width: u32,
        (width, height): (u32, u32),
    ) {
        for y in (0..height).step_by(4) {
            for x in (0..width).step_by(4) {
                let from = crate::morton(x * 2, y * 2, input_width, 2);
                let to = crate::morton(x, y, output_width, 2);
                let src = &input[from..from + 128];
                let dst = &mut output[to..to + 32];
                // SAFETY: four disjoint 32-byte reads and one 32-byte store.
                let words = [0, 32, 64, 96]
                    .map(|offset| unsafe { _mm256_loadu_si256(src.as_ptr().add(offset).cast()) });
                let sum = |[a, b, c, d]: [__m256i; 4]| {
                    let ab = _mm256_hadd_epi16(a, b);
                    let cd = _mm256_hadd_epi16(c, d);
                    _mm256_add_epi16(_mm256_hadd_epi16(ab, cd), _mm256_set1_epi16(2))
                };
                let expand5 =
                    |n| _mm256_or_si256(_mm256_slli_epi16::<3>(n), _mm256_srli_epi16::<2>(n));
                let r = sum(words.map(|v| expand5(_mm256_srli_epi16::<11>(v))));
                let b = sum(words.map(|v| expand5(_mm256_and_si256(v, _mm256_set1_epi16(31)))));
                let g = sum(words.map(|v| {
                    let n = _mm256_and_si256(_mm256_srli_epi16::<5>(v), _mm256_set1_epi16(63));
                    _mm256_or_si256(_mm256_slli_epi16::<2>(n), _mm256_srli_epi16::<4>(n))
                }));
                let r = _mm256_slli_epi16::<11>(_mm256_srli_epi16::<5>(r));
                let g = _mm256_slli_epi16::<5>(_mm256_srli_epi16::<4>(g));
                let b = _mm256_srli_epi16::<5>(b);
                let pixels = _mm256_or_si256(r, _mm256_or_si256(g, b));
                let order = _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7);
                let result = _mm256_permutevar8x32_epi32(pixels, order);
                unsafe {
                    _mm256_storeu_si256(dst.as_mut_ptr().cast(), result);
                }
            }
        }
    }

    // Rearrange each 4x2 block to two rows of four 16-bit pixels, then
    // concatenate each row with its right half and expand eight pixels at once.
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn decode<const FLIP: bool>(
        src: &[[u8; 2]; 64],
        dst: &mut [Pixel],
        stride: usize,
    ) {
        for (y, base) in PAIRS.into_iter().enumerate() {
            let top = if FLIP { 7 - y * 2 } else { y * 2 };
            let bottom = if FLIP { top - 1 } else { top + 1 };
            // SAFETY: each read covers eight words. The largest start is 56.
            let (a, b) = unsafe {
                (
                    _mm_loadu_si128(src.as_ptr().add(base).cast()),
                    _mm_loadu_si128(src.as_ptr().add(base + 16).cast()),
                )
            };
            let a = _mm_shuffle_epi32::<0xd8>(a);
            let b = _mm_shuffle_epi32::<0xd8>(b);
            for (i, words) in [
                (top, _mm_unpacklo_epi64(a, b)),
                (bottom, _mm_unpackhi_epi64(a, b)),
            ] {
                let v = _mm256_cvtepu16_epi32(words);
                let r = _mm256_srli_epi32::<11>(v);
                let g = _mm256_and_si256(_mm256_srli_epi32::<5>(v), _mm256_set1_epi32(63));
                let b = _mm256_and_si256(v, _mm256_set1_epi32(31));
                let red = _mm256_or_si256(_mm256_slli_epi32::<3>(r), _mm256_srli_epi32::<2>(r));
                let green = _mm256_or_si256(
                    _mm256_slli_epi32::<10>(g),
                    _mm256_slli_epi32::<4>(_mm256_and_si256(g, _mm256_set1_epi32(48))),
                );
                let blue = _mm256_or_si256(
                    _mm256_slli_epi32::<19>(b),
                    _mm256_slli_epi32::<14>(_mm256_and_si256(b, _mm256_set1_epi32(28))),
                );
                let rgb = _mm256_or_si256(red, _mm256_or_si256(green, blue));
                let rgba = _mm256_or_si256(rgb, _mm256_set1_epi32(-0x1000000));
                let row = &mut dst[i * stride..][..8];
                // SAFETY: eight pixels occupy exactly one unaligned vector.
                unsafe { _mm256_storeu_si256(row.as_mut_ptr().cast(), rgba) };
            }
        }
    }

    #[cfg(feature = "vulkan")]
    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn encode(src: &[Pixel], stride: usize, dst: &mut [[u8; 2]; 64]) {
        for (y, base) in PAIRS.into_iter().enumerate() {
            let mut pair = [_mm256_setzero_si256(); 2];
            for (i, row) in pair.iter_mut().enumerate() {
                let pixels = &src[(7 - 2 * y - i) * stride..][..8];
                // SAFETY: the slice contains exactly eight RGBA pixels.
                let rgba = unsafe { _mm256_loadu_si256(pixels.as_ptr().cast()) };
                let r = _mm256_and_si256(_mm256_slli_epi32::<8>(rgba), _mm256_set1_epi32(0xf800));
                let g = _mm256_and_si256(_mm256_srli_epi32::<5>(rgba), _mm256_set1_epi32(0x7e0));
                let b = _mm256_and_si256(_mm256_srli_epi32::<19>(rgba), _mm256_set1_epi32(31));
                *row = _mm256_or_si256(r, _mm256_or_si256(g, b));
            }
            let packed = _mm256_shuffle_epi32::<0xd8>(_mm256_packus_epi32(pair[0], pair[1]));
            // SAFETY: each write covers eight words. The largest start is 56.
            unsafe {
                _mm_storeu_si128(
                    dst.as_mut_ptr().add(base).cast(),
                    _mm256_castsi256_si128(packed),
                );
                _mm_storeu_si128(
                    dst.as_mut_ptr().add(base + 16).cast(),
                    _mm256_extracti128_si256::<1>(packed),
                );
            }
        }
    }
}

#[cfg(all(test, feature = "vulkan"))]
#[test]
fn all_words_at_a_padded_stride() {
    use crate::format::{morton_interleave, ColorFormat};
    for block in 0..1024 {
        let mut bytes = [0u8; 128];
        for (n, pair) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *pair = ((block * 64 + n) as u16).to_le_bytes();
        }
        let mut decoded = [[0u8; 4]; 8 * 13];
        decode_565::<false>(&bytes, &mut decoded, 13);
        for y in 0..8 {
            for x in 0..8 {
                let at = morton_interleave(x, y) as usize * 2;
                assert_eq!(
                    decoded[(y * 13 + x) as usize],
                    ColorFormat::Rgb565.decode(&bytes[at..])
                );
            }
        }
        let mut image = [[0u8; 4]; 8 * 13];
        for y in 0..8 {
            image[y * 13..][..8].copy_from_slice(&decoded[(7 - y) * 13..][..8]);
        }
        let mut upload = [[0u8; 4]; 8 * 13];
        decode_565::<true>(&bytes, &mut upload, 13);
        assert_eq!(upload, image);
        let mut encoded = [0u8; 128];
        encode_565_flipped(&image, 13, &mut encoded);
        assert_eq!(encoded, bytes);
    }
}

#[cfg(all(test, feature = "vulkan"))]
#[test]
fn rgba_morton_tiles_preserve_row_padding_and_byte_order() {
    use crate::format::ColorFormat;
    use crate::texture::TextureFormat;
    for stride in [8, 13, 512] {
        let mut raw = [0x5a; 258];
        let mut source = raw;
        for (i, v) in source[1..257].iter_mut().enumerate() {
            *v = (i * 197 + 57) as u8;
        }
        for flipped in [false, true] {
            let mut expected = vec![[0xaa; 4]; 7 * stride + 10];
            let mut actual = expected.clone();
            let dst = &mut actual[1..1 + 7 * stride + 8];
            let bytes = &source[1..257];
            if flipped {
                unpack_tile::<4, true>(TextureFormat::Rgba8, bytes, &mut expected[1..], stride);
                upload(ColorFormat::Rgba8, bytes, dst, stride);
                readback(ColorFormat::Rgba8, dst, stride, &mut raw[1..257]);
                assert_eq!(raw, source);
            } else {
                unpack_tile::<4, false>(TextureFormat::Rgba8, bytes, &mut expected[1..], stride);
                decode(TextureFormat::Rgba8, bytes, dst, stride);
            }
            assert_eq!(expected, actual);
        }
    }
}
