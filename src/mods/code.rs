//! Merge fixed-size IPS records in decompressed ExeFS coordinates. Check
//! bounds before asking the loader to allocate or apply an IPS32 record.
use crate::Result;
use std::collections::BTreeMap;
#[derive(Default)]
pub(super) struct Patches {
    records: BTreeMap<usize, (usize, String, Vec<u8>)>,
}
fn take<'a>(data: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (head, tail) = data.split_at_checked(n).ok_or("Truncated IPS record")?;
    *data = tail;
    Ok(head)
}
fn number(bytes: &[u8]) -> usize {
    bytes.iter().fold(0, |n, &b| n << 8 | usize::from(b))
}
impl Patches {
    // Convert fixed-size BPS differences to the same ordered IPS32 records.
    // Two packages may touch adjacent bytes, but never overwrite one another.
    pub fn add_file(&mut self, package: &str, bytes: &[u8], source: &[u8]) -> Result<()> {
        if !bytes.starts_with(b"BPS1") {
            return self.add(package, bytes, source.len());
        }
        let target = zakuro_fs::patch::bps_fixed(bytes, source)?;
        let mut records = b"IPS32".to_vec();
        let mut i = 0;
        while i < source.len() {
            if source[i] == target[i] {
                i += 1;
                continue;
            }
            let start = i;
            while i < source.len() && source[i] != target[i] && i - start < u16::MAX as usize {
                i += 1;
            }
            records.extend_from_slice(&u32::try_from(start)?.to_be_bytes());
            records.extend_from_slice(&((i - start) as u16).to_be_bytes());
            records.extend_from_slice(&target[start..i]);
        }
        records.extend_from_slice(b"EEOF");
        self.add(package, &records, source.len())
    }
    pub fn add(&mut self, package: &str, mut data: &[u8], size: usize) -> Result<()> {
        let (width, end): (usize, &[u8]) = match take(&mut data, 5)? {
            b"PATCH" => (3, b"EOF"),
            b"IPS32" => (4, b"EEOF"),
            _ => return Err("Expected IPS or IPS32 header".into()),
        };
        let mut count = 0;
        loop {
            let pos = take(&mut data, width)?;
            if pos == end {
                if !data.is_empty() && !(width == 3 && data.len() == 3 && number(data) == size) {
                    return Err("Code patches cannot resize the game or have trailing data".into());
                }
                if count == 0 {
                    return Err("Empty code patch".into());
                }
                return Ok(());
            }
            let start = number(pos);
            let payload = data;
            let mut n = number(take(&mut data, 2)?);
            if n == 0 {
                n = number(take(&mut data, 2)?);
                take(&mut data, 1)?;
            } else {
                take(&mut data, n)?;
            }
            let stop = start
                .checked_add(n)
                .filter(|&s| n > 0 && s <= size)
                .ok_or("Out-of-range code patch")?;
            if let Some((_, (prev, owner, _))) = self.records.range(..stop).next_back() {
                if *prev > start {
                    return Err(format!(
                        "Code patch overlap at {start:#x} between {owner} and {package}"
                    )
                    .into());
                }
            }
            if self.records.len() >= 65536 {
                return Err("Too many code edits".into());
            }
            self.records.insert(
                start,
                (
                    stop,
                    package.into(),
                    payload[..payload.len() - data.len()].to_vec(),
                ),
            );
            count += 1;
        }
    }
    pub fn finish(self) -> Option<Vec<u8>> {
        if self.records.is_empty() {
            return None;
        }
        let mut patch = b"IPS32".to_vec();
        for (start, (_, _, data)) in self.records {
            patch.extend_from_slice(&(start as u32).to_be_bytes());
            patch.extend_from_slice(&data);
        }
        patch.extend_from_slice(b"EEOF");
        Some(patch)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merges_adjacent_standard_and_wide_runs() {
        let mut m = Patches::default();
        m.add("a", b"PATCH\0\0\x01\0\x02XYEOF", 6).unwrap();
        m.add("b", b"IPS32\0\0\0\x03\0\0\0\x03!EEOF", 6).unwrap();
        assert_eq!(
            zakuro_fs::patch::ips(&m.finish().unwrap(), b"abcdef").unwrap(),
            b"aXY!!!"
        );
    }
    #[test]
    fn rejects_overlap_growth_and_truncation() {
        for p in [
            &b"PATCH\0\0\x03\0\x03abcEOF"[..],
            b"PATCH\0\0\x01\0\x05ABCDEOF",
            b"IPS32\xff\xff\xff\xff\0\x01QEEOF",
            b"PATCH\0\0\0\0\0\0\0AEOF",
            b"PATCH\0\0\0\0\x01AEOF\0\0\x01",
        ] {
            let mut m = Patches::default();
            m.add("a", b"PATCH\0\0\x04\0\x01AEOF", 6).unwrap();
            assert!(m.add("b", p, 6).is_err());
        }
    }
}
