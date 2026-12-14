//! Decode the sixteen 4x4 ETC1 texels in two groups of eight. Each
//! 32-bit lane is one RGBA texel, in display order within a block.
use std::arch::x86_64::*;

// Each RGB byte holds both endpoint values for one channel. Expand
// both halves at once, retaining the texture pack's wrapping convention
// independently of the clamped GPU path.
const fn endpoints(citra: bool) -> [[u64; 256]; 2] {
    let mut table = [[0; 256]; 2];
    let mut i = 0;
    while i < 256 {
        let word = i as u64;
        table[0][i] = (word >> 4) * 17 | ((word & 15) * 17) << 32;
        let first = (word >> 3) as i32;
        let delta = ((i as i32) << 29) >> 29;
        let sum = first + delta;
        let second = if citra {
            sum as u8 as i32
        } else if sum < 0 {
            0
        } else if sum > 31 {
            31
        } else {
            sum
        };
        let expand = ((second << 3 | second >> 2) & 255) as u64;
        table[1][i] = (first << 3 | first >> 2) as u64 | expand << 32;
        i += 1;
    }
    table
}

static CLAMP: [[u64; 256]; 2] = endpoints(false);
static WRAP: [[u64; 256]; 2] = endpoints(true);

#[target_feature(enable = "avx2")]
unsafe fn decode<const CITRA: bool>(word: u64, alpha: u64) -> [[u8; 16]; 4] {
    let endpoint = &(if CITRA { &WRAP } else { &CLAMP })[((word >> 33) & 1) as usize];
    let channel = |shift: u32| endpoint[((word >> shift) & 255) as usize];
    let bases = channel(56) | channel(48) << 8 | channel(40) << 16;
    let half = |second: bool| {
        let [a, b] = super::ETC1_MODIFIERS[((word >> if second { 34 } else { 37 }) & 7) as usize];
        let positive = _mm_setr_epi32(a * 0x10101, b * 0x10101, 0, 0);
        let color = _mm_set1_epi32((bases >> if second { 32 } else { 0 }) as i32);
        _mm_subs_epu8(
            _mm_adds_epu8(color, positive),
            _mm_slli_si128::<8>(positive),
        )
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
pub(super) unsafe fn untile<const CITRA: bool>(
    src: &[u8],
    out: &mut [u8],
    (w, h): (usize, usize),
    alpha: bool,
) {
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

#[test]
fn endpoints_match_the_scalar_palette_for_each_encoded_byte() {
    for mode in 0..2 {
        for value in 0..=255 {
            let bytes = value as u64 * 0x010101;
            let word = (bytes << 40) | ((mode as u64) << 33);
            for (table, citra) in [(&CLAMP, false), (&WRAP, true)] {
                let pair = table[mode][value];
                for second in [false, true] {
                    let scalar = if citra {
                        super::etc1_base::<true>(word, second)
                    } else {
                        super::etc1_base::<false>(word, second)
                    };
                    let channel = (pair >> if second { 32 } else { 0 }) as u8;
                    assert_eq!(scalar, [channel; 3]);
                }
            }
        }
    }
}
