//! bytes that repeat a pattern of a few bytes over and over, like fills leave buffers

/// the pattern repeated over a block, a whole number of patterns of 2, 3 or 4 bytes, and of the vectors the CPU compares and stores at once
const BLOCK: usize = 48;

/// the blocks looked at together, a few KB, so bytes differing early stop the comparing early
const GROUP: usize = 64;

fn block(pattern: &[u8]) -> [u8; BLOCK] {
    debug_assert!(!pattern.is_empty() && BLOCK.is_multiple_of(pattern.len()));
    std::array::from_fn(|i| pattern[i % pattern.len()])
}

/// the bytes compared and written at a time, the pattern over a few KB
/// the C library compares and copies them in fewer instructions than a loop of 16 byte vectors
const SPAN: usize = BLOCK * GROUP;

/// the pattern over a span
fn span(pattern: &[u8]) -> [u8; SPAN] {
    let block = block(pattern);
    let mut span = [0u8; SPAN];
    for chunk in span.as_chunks_mut::<BLOCK>().0 {
        *chunk = block;
    }
    span
}

// A framebuffer clear commonly repeats the same 16- or 32-bit value
// across several MB. Compare with a broadcast register rather than
// streaming a second, identical source array from L1.
#[cfg(target_arch = "x86_64")]
mod avx {
    use std::arch::x86_64::*;

    pub(super) fn word(pattern: &[u8]) -> Option<u32> {
        match pattern {
            &[a, b] => Some(u32::from_le_bytes([a, b, a, b])),
            &[a, b, c, d] => Some(u32::from_le_bytes([a, b, c, d])),
            _ => None,
        }
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn scan<const FILL: bool>(base: *const u8, len: usize, word: u32) -> bool {
        let value = _mm256_set1_epi32(word as i32);
        let mut offset = 0;
        // Each group starts on a pattern boundary. The caller guarantees
        // len readable bytes and exclusive write access for FILL.
        unsafe {
            while offset + 128 <= len {
                let p = base.add(offset).cast::<__m256i>();
                let a = _mm256_xor_si256(_mm256_loadu_si256(p), value);
                let b = _mm256_xor_si256(_mm256_loadu_si256(p.add(1)), value);
                let c = _mm256_xor_si256(_mm256_loadu_si256(p.add(2)), value);
                let d = _mm256_xor_si256(_mm256_loadu_si256(p.add(3)), value);
                let diff = _mm256_or_si256(_mm256_or_si256(a, b), _mm256_or_si256(c, d));
                if _mm256_testz_si256(diff, diff) == 0 {
                    if !FILL { return false; }
                    for lane in 0..4 {
                        _mm256_storeu_si256(p.add(lane).cast_mut(), value);
                    }
                }
                offset += 128;
            }
            let pattern = word.to_le_bytes();
            for i in offset..len {
                if FILL {
                    base.add(i).cast_mut().write(pattern[i & 3]);
                } else if base.add(i).read() != pattern[i & 3] {
                    return false;
                }
            }
        }
        true
    }
}

/// do bytes hold the pattern over and over, from its first byte
#[cfg(any(test, feature = "vulkan"))]
pub(crate) fn holds(bytes: &[u8], pattern: &[u8]) -> bool {
    #[cfg(target_arch = "x86_64")]
    if bytes.len() >= 256 && is_x86_feature_detected!("avx2") {
        if let Some(word) = avx::word(pattern) {
            return unsafe { avx::scan::<false>(bytes.as_ptr(), bytes.len(), word) };
        }
    }
    let span = span(pattern);
    bytes.chunks(SPAN).all(|chunk| *chunk == span[..chunk.len()])
}

/// writes the pattern over bytes the way holds reads it, where they don't hold it already
/// titles clear the same buffers to the same values frame after frame, and reading memory costs less than writing it
pub(crate) fn fill(bytes: &mut [u8], pattern: &[u8]) {
    #[cfg(target_arch = "x86_64")]
    if bytes.len() >= 256 && is_x86_feature_detected!("avx2") {
        if let Some(word) = avx::word(pattern) {
            unsafe { avx::scan::<true>(bytes.as_mut_ptr(), bytes.len(), word) };
            return;
        }
    }
    let span = span(pattern);
    for chunk in bytes.chunks_mut(SPAN) {
        let span = &span[..chunk.len()];
        if *chunk != *span {
            chunk.copy_from_slice(span);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the pattern over len bytes the plain way
    fn repeated(pattern: &[u8], len: usize) -> Vec<u8> {
        (0..len).map(|i| pattern[i % pattern.len()]).collect()
    }

    /// a byte changed anywhere (in a group, in the tail or at either end of either) gets seen, and filling leaves the pattern everywhere
    #[test]
    fn a_byte_off_the_pattern_anywhere_is_seen_and_filled() {
        let lengths = [0, 1, 47, 48, 49, 255, 256, 257, 383, 384, 385, 48 * GROUP - 1, 48 * GROUP, 48 * GROUP + 1, 48 * GROUP * 3 + 29];
        for pattern in [&[0x00, 0x24, 0x24, 0x24][..], &[0x11, 0x22, 0x33], &[0xAB, 0xCD], &[0, 0, 0, 0]] {
            for len in lengths {
                let expected = repeated(pattern, len);
                assert!(holds(&expected, pattern), "{pattern:?} over {len}");
                let mut bytes = expected.clone();
                fill(&mut bytes, pattern);
                assert_eq!(bytes, expected);
                let places = [0, 1, len / 2, len.saturating_sub(48), len.saturating_sub(2), len.saturating_sub(1)];
                for at in places.into_iter().filter(|&at| at < len) {
                    let mut bytes = expected.clone();
                    bytes[at] ^= 0x40;
                    assert!(!holds(&bytes, pattern), "{pattern:?} over {len}, changed at {at}");
                    fill(&mut bytes, pattern);
                    assert_eq!(bytes, expected, "{pattern:?} over {len}, changed at {at}");
                }
                // what something else left there entirely
                let mut bytes: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
                fill(&mut bytes, pattern);
                assert_eq!(bytes, expected);
            }
        }
    }

    /// the pattern starts at the first byte, bytes that start a byte into it hold it turned around
    #[test]
    fn the_pattern_starts_at_the_first_byte() {
        let bytes = repeated(&[1, 2, 3, 4], 4096);
        assert!(holds(&bytes[4..], &[1, 2, 3, 4]));
        assert!(!holds(&bytes[1..], &[1, 2, 3, 4]));
        assert!(holds(&bytes[1..], &[2, 3, 4, 1]));
        assert!(!holds(&bytes, &[1, 2]));
    }
}
