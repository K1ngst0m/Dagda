//! USA v2 stores these tables in ExeFS. Read the other revision as data only.
//! Use little-endian guest pointers, with IPS offsets in decompressed coordinates.
use super::*;
use crate::game::word;
const IMAGE: usize = 0x100000;
const POOL: std::ops::Range<usize> = 0x4673a4..0x468000;
fn label(b: &[u8], at: usize) -> Result<&[u8]> {
    let s = b.get(at..).ok_or("Invalid string offset")?;
    let end = s
        .iter()
        .take(64)
        .position(|c| *c == 0)
        .ok_or("Unterminated name")?;
    if encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(&s[..end])
        .1
    {
        return Err("Invalid name encoding".into());
    }
    Ok(&s[..=end])
}
fn pointer(b: &[u8], at: usize) -> Result<usize> {
    (word(b, at) as usize)
        .checked_sub(IMAGE)
        .ok_or_else(|| "Invalid name pointer".into())
}
pub(super) fn patch(usa: &[u8], jp: &[u8]) -> Result<Vec<u8>> {
    if format!("{:x}", Sha256::digest(usa)) != CODE_SHA
        || format!("{:x}", Sha256::digest(jp)) != crate::engine::JP.code
        || usa[POOL].iter().any(|b| *b != 0)
    {
        return Err("Name tables require the original revisions".into());
    }
    let mut ips = b"IPS32".to_vec();
    let mut record = |offset: usize, bytes: &[u8]| {
        ips.extend_from_slice(&(offset as u32).to_be_bytes());
        ips.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        ips.extend_from_slice(bytes);
    };
    for row in 0..254 {
        let a = 0x482364 + 92 * row;
        let b = 0x47cb80 + 92 * row;
        if usa[a..a + 8] != jp[b..b + 8] {
            return Err("Different subarea IDs".into());
        }
        let name = label(jp, b + 28)?;
        if name.len() > 64 {
            return Err("Subarea name too long".into());
        }
        record(a + 28, name);
    }
    // Fixed literals used by attack banners, target descriptions, ailments
    // and the two observation decks. These are strings, never instructions.
    for (dst, src) in [
        (0x1b7bb8, 0x1b5e18),
        (0x1ad8c0, 0x1abc10),
        (0x1ad8e4, 0x1abc2c),
        (0x1ad918, 0x1abc34),
        (0x1ad940, 0x1abc5c),
        (0x1ad950, 0x1abc64),
        (0x1ad974, 0x1abc74),
        (0x1ada1c, 0x1abc7c),
        (0x18d73c, 0x18c0e4),
        (0x274e40, 0x2724e8),
        (0x274e50, 0x2724f0),
        (0x3aa70c, 0x3a8778),
        (0x3aa724, 0x3a8790),
        (0x3aa734, 0x3a8798),
        (0x3aa744, 0x3a87a0),
        (0x42b4b4, 0x428404),
        (0x130cb8, 0x428750),
        (0x130cc8, 0x428758),
        (0x130ce0, 0x428778),
        (0x130cec, 0x428780),
        (0x130d00, 0x42878c),
        (0x130d1c, 0x428760),
        (0x18ac98, 0x1896c0),
        (0x18aca8, 0x1896cc),
        (0x18acc0, 0x1896d8),
        (0x18acd8, 0x1896ec),
        (0x18ace4, 0x1896f4),
        (0x18ad00, 0x1896fc),
        (0x18ad10, 0x189700),
        (0x18ad1c, 0x189708),
        (0x18ad28, 0x189710),
        (0x18ad34, 0x189718),
        (0x18ad40, 0x189720),
        (0x18ad4c, 0x189728),
        (0x18ad58, 0x189730),
        // Analyze formats the resistance line with a distinct literal table.
        (0x42b848, 0x1896fc),
        (0x42b858, 0x189700),
        (0x42b864, 0x189708),
        (0x42b870, 0x189710),
        (0x42b87c, 0x189718),
        (0x42b888, 0x189720),
        (0x42b894, 0x189728),
        (0x42b8a0, 0x189730),
        (0x10ef4c, 0x1896fc),
        (0x10ef5c, 0x189718),
        (0x10d2f8, 0x10d144),
        (0x10d304, 0x10d14c),
        (0x10d30c, 0x10d150),
        (0x10d318, 0x10d158),
        (0x10d320, 0x10d160),
        (0x10d32c, 0x10d168),
        (0x10d338, 0x10d170),
        (0x10d344, 0x10d178),
        (0x10d350, 0x10d180),
        (0x10d360, 0x10d184),
        (0x10d36c, 0x10d18c),
        (0x10d378, 0x10d194),
        (0x10d384, 0x10d19c),
        (0x10d390, 0x10d1a4),
        (0x10d39c, 0x10d1ac),
        (0x10d3a8, 0x10d1b4),
        (0x10d3b4, 0x10d1bc),
        (0x10d3c0, 0x10d1c4),
        (0x3e3f7c, 0x3e1ef4),
        (0x3e3f88, 0x3e1efc),
        (0x3e3f90, 0x3e1f00),
        (0x3e3f9c, 0x3e1f08),
        (0x3e3fa4, 0x3e1f10),
        (0x3e3fb0, 0x3e1f18),
        (0x3e3fbc, 0x3e1f20),
        (0x3e3fc8, 0x3e1f28),
    ] {
        let replacement = label(jp, src)?;
        if replacement.len() > label(usa, dst)?.len() {
            return Err("Literal too long".into());
        }
        record(dst, replacement);
    }
    // Three independent copies are used by the different help panels.
    for (a, b) in [
        (0x22d2fc, 0x22b104),
        (0x29a040, 0x297578),
        (0x2aed3c, 0x2ac100),
    ] {
        for (dst, src) in [
            (0, 0),
            (12, 8),
            (40, 16),
            (56, 20),
            (68, 28),
            (80, 36),
            (92, 44),
            (104, 52),
            (116, 60),
            (128, 68),
        ] {
            let name = label(jp, b + src)?;
            if name.len() > label(usa, a + dst)?.len() {
                return Err("Ailment name too long".into());
            }
            record(a + dst, name);
        }
    }
    // Some skill names use suffix sharing. Only reuse an entire string if
    // no other aligned pointer references it or any interior position.
    let mut refs = vec![0u8; 0x468000 - 0x450000];
    for raw in usa.chunks_exact(4) {
        let at = word(raw, 0).wrapping_sub(0x550000);
        if let Some(count) = refs.get_mut(at as usize) {
            *count = count.saturating_add(1)
        }
    }
    let mut placed = BTreeMap::new();
    let mut pool = Vec::new();
    for (dst, src, count) in [(0x47f7d4, 0x47a59c, 501), (0x432210, 0x42d7dc, 12)] {
        for i in 0..count {
            let slot = dst + i * 4;
            let old = pointer(usa, slot)?;
            let name = label(jp, pointer(jp, src + i * 4)?)?;
            let next = if let Some(&pos) = placed.get(name) {
                pos
            } else {
                let len = label(usa, old)?.len();
                let offset = old.checked_sub(0x450000).ok_or("Wrong string segment")?;
                let unique = refs
                    .get(offset..offset + len)
                    .is_some_and(|r| r[0] == 1 && r[1..].iter().all(|&n| n == 0));
                let pos = if unique && usa[old - 1] == 0 && name.len() <= len {
                    record(old, name);
                    old
                } else {
                    let pos = POOL.start + pool.len();
                    pool.extend_from_slice(name);
                    pos
                };
                placed.insert(name, pos);
                pos
            };
            if old != next {
                record(slot, &((IMAGE + next) as u32).to_le_bytes());
            }
        }
    }
    if pool.is_empty() || pool.len() > POOL.len() {
        return Err("Name pool overflow".into());
    }
    record(POOL.start, &pool);
    ips.extend_from_slice(b"EEOF");
    Ok(ips)
}
