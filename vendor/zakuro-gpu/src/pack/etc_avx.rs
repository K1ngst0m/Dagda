//! Decode the sixteen 4x4 ETC1 texels in two groups of eight. Each
//! 32-bit lane is one RGBA texel, in display order within a block.
use std::arch::x86_64::*;

#[target_feature(enable = "avx2")]
unsafe fn decode<const CITRA: bool>(word: u64, alpha: u64) -> [[u8; 16]; 4] {
    let half = |second: bool| {
        let base = super::etc1_base::<CITRA>(word, second);
        let [a, b] = super::ETC1_MODIFIERS[((word >> if second { 34 } else { 37 }) & 7) as usize];
        let positive = _mm_setr_epi32(a * 0x10101, b * 0x10101, 0, 0);
        let color = _mm_set1_epi32(i32::from_le_bytes([base[0], base[1], base[2], 0]));
        _mm_subs_epu8(_mm_adds_epu8(color, positive), _mm_slli_si128::<8>(positive))
    };
    let palette = _mm256_set_m128i(half(true), half(false));
    let (lo, hi) = (alpha as i32, (alpha >> 32) as i32);
    let source = _mm256_setr_epi32(lo, lo, hi, hi, lo, lo, hi, hi);
    let flip = word & (1 << 32) != 0;
    let color = _mm256_set1_epi32(word as i32);
    let pair = |at: i32| {
        let index = _mm256_setr_epi32(0, 4, 8, 12, 1, 5, 9, 13);
        let columns = _mm256_add_epi32(index, _mm256_set1_epi32(at));
        let values = _mm256_srlv_epi32(color, columns);
        let bits = _mm256_or_si256(
            _mm256_and_si256(values, _mm256_set1_epi32(1)),
            _mm256_and_si256(_mm256_srli_epi32::<15>(values), _mm256_set1_epi32(2)),
        );
        let side = if flip {
            _mm256_set1_epi32(at * 2)
        } else {
            _mm256_setr_epi32(0, 0, 4, 4, 0, 0, 4, 4)
        };
        let rgb = _mm256_permutevar8x32_epi32(palette, _mm256_or_si256(side, bits));
        let shift = _mm256_slli_epi32::<2>(_mm256_and_si256(columns, _mm256_set1_epi32(7)));
        let a = _mm256_and_si256(_mm256_srlv_epi32(source, shift), _mm256_set1_epi32(15));
        let a8 = _mm256_or_si256(_mm256_slli_epi32::<24>(a), _mm256_slli_epi32::<28>(a));
        _mm256_or_si256(rgb, a8)
    };
    // SAFETY: two 256-bit vectors are exactly four rows of 16 bytes.
    unsafe { std::mem::transmute([pair(0), pair(2)]) }
}

#[target_feature(enable = "avx2")]
pub(super) unsafe fn untile<const CITRA: bool>(src: &[u8], out: &mut [u8], (w, h): (usize, usize), alpha: bool) {
    let n = if alpha { 16 } else { 8 };
    let word = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    for (ty, band) in src.chunks_exact(w / 8 * n * 4).enumerate() {
        for (at, block) in band.chunks_exact(n).enumerate() {
            let x = at / 4 * 8 + (at & 1) * 4;
            let top = ty * 8 + (at & 2) * 2;
            let a = if alpha { word(&block[..8]) } else { u64::MAX };
            // SAFETY: the caller selected this implementation only on AVX2.
            let rows = unsafe { decode::<CITRA>(word(&block[n - 8..]), a) };
            for (i, row) in rows.into_iter().enumerate() {
                let y = if CITRA { h - 1 - top - i } else { top + i };
                let start = (y * w + x) * 4;
                out[start..start + 16].copy_from_slice(&row);
            }
        }
    }
}
