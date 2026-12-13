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
    // The observation-platform literal is embedded next to the area lookup.
    let tower = label(jp, 0x1b5e18)?;
    if tower.len() > label(usa, 0x1b7bb8)?.len() {
        return Err("Platform name too long".into());
    }
    record(0x1b7bb8, tower);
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
