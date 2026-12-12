use crate::{game::word, Result};
use std::collections::BTreeSet;
fn sections(data: &[u8]) -> Result<BTreeSet<&[u8]>> {
    if data.len() < 0x144
        || &data[..4] != b"ABCH"
        || word(data, 4) as usize != data.len()
        || &data[128..135] != b"MDLSIGN"
        || word(data, 136) as usize + 256 > data.len()
    {
        return Err("Invalid ABCH model wrapper".into());
    }
    bch(&data[256..])
}
pub(super) fn bch(b: &[u8]) -> Result<BTreeSet<&[u8]>> {
    if b.len() < 68 {
        return Err("Truncated BCH".into());
    }
    if &b[..4] != b"BCH\0" || b[4] != 0x22 {
        return Err("Unsupported BCH variant".into());
    }
    let mut previous = 68;
    for i in 0..6 {
        let start = word(b, 8 + 4 * i) as usize;
        let len = word(b, 32 + 4 * i) as usize;
        if start < previous || start + len > b.len() {
            return Err("Invalid BCH section bounds".into());
        }
        previous = start + len;
    }
    let off = word(b, 12) as usize;
    let len = word(b, 36) as usize;
    Ok(b[off..off + len]
        .split(|c| *c == 0)
        .filter(|s| s.starts_with(b"Bip") || s.starts_with(b"B_"))
        .collect())
}
pub fn validate(base: &[u8], new: &[u8]) -> Result<()> {
    let names = sections(base)?;
    if sections(new)? != names {
        return Err("BCH joint names do not match the original model".into());
    }
    Ok(())
}

pub fn validate_file(base: &[u8], new: &[u8]) -> Result<()> {
    if base.starts_with(b"ATBC") {
        if new.len() < 32 || !new.starts_with(b"ATBC") || word(new, 4) as usize != new.len() {
            return Err("Malformed ATBC asset".into());
        }
        return Ok(());
    }
    validate(base, new)
}
