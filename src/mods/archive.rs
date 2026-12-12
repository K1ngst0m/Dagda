//! SDDS4G member edits. Redirect the existing hash bucket entry to a raw
//! member appended after the mapped game data. The pack loader treats an
//! expanded size of zero as uncompressed (e.g. BTLSKY08.BAM).
use super::{original, Result};
use crate::game::word;
use std::collections::BTreeMap;
use zakuro_fs::Title;

fn index(h: &[u8], payload_len: usize) -> Result<BTreeMap<String, usize>> {
    if h.len() < 24 || &h[..4] != b"HPIH" {
        return Err("Invalid SDDS4G index".into());
    }
    let base = 24 + 4 * usize::from(u16::from_le_bytes([h[18], h[19]]));
    let n = word(h, 20) as usize;
    let names = base + 16 * n;
    let pool = h.get(names..).ok_or("Missing HPI string pool")?;
    let mut entries = BTreeMap::new();
    for off in (base..names).step_by(16) {
        let start = word(h, off + 4) as usize;
        let size = word(h, off + 8) as usize;
        if size == 0 || start + size > payload_len {
            return Err("Invalid HPB extent".into());
        }
        let tail = pool
            .get(word(h, off) as usize..)
            .ok_or("Invalid HPI string")?;
        let end = tail
            .iter()
            .position(|&x| x == 0)
            .ok_or("Unterminated HPI string")?;
        let path = std::str::from_utf8(&tail[..end])?.to_ascii_uppercase();
        if entries.insert(path, off).is_some() {
            return Err("Duplicate HPI entry".into());
        }
    }
    Ok(entries)
}

fn original_bam<'a>(h: &[u8], at: usize, pack: &'a [u8]) -> Result<std::borrow::Cow<'a, [u8]>> {
    use zakuro_fs::lz77;
    let start = word(h, at + 4) as usize;
    let size = word(h, at + 8) as usize;
    let expanded = word(h, at + 12) as usize;
    let data = pack.get(start..start + size).ok_or("Invalid BAM extent")?;
    if expanded == 0 {
        return Ok(data.into());
    }
    if expanded > 32 * 1024 * 1024
        || data.len() < 40
        || !data.starts_with(b"ACMP")
        || word(data, 4) as usize != size - 32
        || word(data, 16) as usize != expanded
        || word(data, 8) != 32
        || lz77::decompressed_size(&data[32..])? != expanded
    {
        return Err("Invalid ACMP wrapper".into());
    }
    Ok(lz77::decompress(&data[32..])?.into())
}

pub fn build(title: &Title, edits: BTreeMap<String, Vec<u8>>) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut h = original(title, "SDDS4G.HPI")?.to_vec();
    let pack = original(title, "SDDS4G.HPB")?;
    let base = pack.len();
    let map = index(&h, base)?;
    let mut bytes = Vec::new();
    for (path, new) in edits {
        let &at = map
            .get(&path)
            .ok_or_else(|| format!("Unknown SDDS4G member: {path}"))?;
        if new.len() > 32 * 1024 * 1024 {
            return Err(format!("Archive asset too large: {path}").into());
        }
        if path.ends_with(".BAM") {
            let old = original_bam(&h, at, pack)?;
            super::model::validate_file(&old, &new)?;
        } else if path.ends_with(".BCH") {
            super::model::bch(&new)?;
        } else {
            return Err(format!("Expected unpacked BCH or BAM: {path}").into());
        }
        let offset = u32::try_from(base + bytes.len())?;
        u32::try_from(base + bytes.len() + new.len())?;
        h[at + 4..at + 8].copy_from_slice(&offset.to_le_bytes());
        h[at + 8..at + 12].copy_from_slice(&(new.len() as u32).to_le_bytes());
        h[at + 12..at + 16].fill(0);
        println!("archive_member={path} offset={offset} size={}", new.len());
        bytes.extend_from_slice(&new);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    Ok((h, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texture_members_require_the_original_type() {
        let mut texture = [0; 32];
        texture[..4].copy_from_slice(b"ATBC");
        texture[4] = 32;
        let mut record = [0; 16];
        record[8] = 32;
        let base = original_bam(&record, 0, &texture).unwrap();
        assert!(super::super::model::validate_file(&base, &texture).is_ok());
        assert!(super::super::model::validate_file(&base, b"ABCH").is_err());
        record[12] = 33;
        assert!(original_bam(&record, 0, &texture).is_err());
    }
    #[test]
    fn validates_directory_and_bounds() {
        let mut h = vec![0; 42];
        h[..4].copy_from_slice(b"HPIH");
        h[20] = 1;
        h[32] = 42;
        h[40] = b'a';
        assert_eq!(index(&h, 42).unwrap()["A"], 24);
        assert!(index(&h, 41).is_err());
        assert!(index(&h[..41], 42).is_err());
        h[20] = 255;
        assert!(index(&h, 42).is_err());
    }
}
