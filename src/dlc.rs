//! One USA add-on title. The guest enumerates TMD rows 1..=32, then opens
//! the installed NCCHs by index. Row zero is the catalog, not a quest.
use crate::{i18n, Result};
use std::path::{Path, PathBuf};
use zakuro_core::memory::Memory;
use zakuro_fs::{Dlc, FsError, NcchHeader, RomFs};

const TITLE: u64 = 0x0004_008c_0019_a200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub path: PathBuf,
    pub version: u16,
    pub count: u32,
}

pub fn select(slot: &mut Option<PathBuf>, path: PathBuf) -> Result<()> {
    if slot.is_some() || path.as_os_str().is_empty() {
        return Err("Choose one decrypted USA DLC CIA.".into());
    }
    *slot = Some(path);
    Ok(())
}

pub fn check(path: &Path, locale: &str) -> Result<Package> {
    Package::check(path).map_err(|e| {
        i18n::Catalog::new(locale, Default::default())
            .get(&e.to_string())
            .into_owned()
            .into()
    })
}

impl Package {
    pub fn matches(&self, d: &Dlc) -> bool {
        d.title_id == TITLE
            && d.version == self.version
            && d.contents
                .iter()
                .skip(1)
                .filter(|c| c.offset.is_some())
                .count()
                == self.count as usize
    }
    pub fn check(path: &Path) -> Result<Self> {
        let dlc = Dlc::load(path).map_err(|e| match e {
            FsError::EncryptedCia => i18n::DLC_ENCRYPTED,
            FsError::Io(_) => i18n::DLC_MISSING,
            _ => i18n::DLC_FORMAT,
        })?;
        if dlc.title_id != TITLE {
            return Err(i18n::DLC_REGION.into());
        }
        if dlc.contents.first().map(|c| c.index) != Some(0) || dlc.contents.len() > 33 {
            return Err(i18n::DLC_FORMAT.into());
        }
        let image = dlc.image();
        let mut count = 0;
        for (row, c) in dlc.contents.iter().enumerate() {
            if dlc.contents[..row]
                .iter()
                .any(|other| other.index == c.index)
            {
                return Err(i18n::DLC_DAMAGED.into());
            }
            let Some(offset) = c.offset else { continue };
            // Keep the parser inside this record even if another NCCH follows.
            let end = offset
                .checked_add(c.size)
                .filter(|&e| e <= image.len() as u64)
                .ok_or(i18n::DLC_DAMAGED)?;
            let data = &image.data()[offset as usize..end as usize];
            let ncch = NcchHeader::parse(data).map_err(|_| i18n::DLC_DAMAGED)?;
            if ncch.program_id != TITLE {
                return Err(i18n::DLC_REGION.into());
            }
            if !ncch.is_decrypted() {
                return Err(i18n::DLC_ENCRYPTED.into());
            }
            if !ncch.has_romfs() || ncch.romfs_offset + ncch.romfs_size > c.size {
                return Err(i18n::DLC_DAMAGED.into());
            }
            let partition = &data[..(ncch.romfs_offset + ncch.romfs_size) as usize];
            let fs = RomFs::parse(partition, ncch.romfs_offset).map_err(|_| i18n::DLC_DAMAGED)?;
            if row != 0 {
                let file = fs.lookup("aoc_base.bin").map_err(|_| i18n::DLC_DAMAGED)?;
                let start = fs.base + u64::from(fs.header.file_data_offset);
                let start = start
                    .checked_add(file.data_offset)
                    .ok_or(i18n::DLC_DAMAGED)?;
                let end = start
                    .checked_add(file.data_size)
                    .filter(|&n| n <= partition.len() as u64)
                    .ok_or(i18n::DLC_DAMAGED)?;
                let manifest = &partition[start as usize..end as usize];
                if manifest.len() < 96
                    || (manifest.len() - 32) % 64 != 0
                    || manifest[20..24] != ((manifest.len() - 32) as u32).to_le_bytes()
                    || manifest[24..28] != 64u32.to_le_bytes()
                    || !manifest.starts_with(b"TBCR")
                    || &manifest[16..20] != b"TBL1"
                {
                    return Err(i18n::DLC_DAMAGED.into());
                }
                count += 1;
            }
        }
        if count == 0 {
            return Err(i18n::DLC_EMPTY.into());
        }
        Ok(Self {
            path: std::path::absolute(path)?,
            version: dlc.version,
            count,
        })
    }
}

// USA v2 aocApplication. See 0x46fb60 for installed counts and 0x46c528
// for the tables built at boot. The guest looks here before the base banks.
fn application(m: &Memory) -> Option<u32> {
    m.plain_read32(0x570280).filter(|&p| p != 0)
}

pub fn downloaded(m: &Memory) -> Option<u32> {
    m.plain_read32(application(m)?.checked_add(0x314)?)
        .filter(|&n| n <= 32)
}

pub fn record(m: &Memory, offset: u32, stride: u32, id_at: u32, id: u16) -> Option<u32> {
    let table = application(m)?.checked_add(offset)?;
    let count = m.plain_read32(table)?;
    if count == 0 || count > 1024 {
        return None;
    }
    let base = m.plain_read32(table.checked_add(4)?)?;
    if base == 0 {
        return None;
    }
    // Gear is stored in content order, not sorted by ID.
    for i in 0..count {
        let row = base.checked_add(i * stride)?;
        if m.plain_read32(row.checked_add(id_at)?)? as u16 == id {
            return Some(row);
        }
    }
    None
}

pub fn launcher() -> bool {
    std::env::var_os("RECOMPLAUNCHER_DATA").is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Select,
    Remove,
}

#[derive(Default)]
pub struct Panel {
    pub package: Option<Package>,
    pub launcher: bool,
    pub safe: bool,
    pub detected: u32,
    pub error: Option<String>,
    pub unavailable: Option<String>,
    pub confirming: bool,
    pub change: Option<Change>,
}

impl Panel {
    pub fn buttons(&self) -> u8 {
        if self.launcher || self.safe {
            1
        } else if self.confirming || (self.package.is_none() && self.unavailable.is_none()) {
            2
        } else {
            3
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_fs::testing::{cia, ncch};

    fn add_on() -> Vec<u8> {
        let mut table = [0u8; 96];
        table[..4].copy_from_slice(b"TBCR");
        table[4] = 16;
        table[8] = 1;
        table[16..20].copy_from_slice(b"TBL1");
        table[20] = 64;
        table[24] = 64;
        table[28] = 16;
        ncch(TITLE, None, &[("aoc_base.bin", &table)])
    }

    #[test]
    fn sparse_catalog_preserves_indices_and_excludes_metadata() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("USA DLC.cia");
        let meta = ncch(TITLE, None, &[("icon", b"metadata")]);
        std::fs::write(
            &path,
            cia(
                TITLE,
                16,
                &[(0, Some(&meta)), (1, None), (6, Some(&add_on()))],
            ),
        )?;
        let package = check(&path, "en")?;
        assert_eq!((package.version, package.count), (16, 1));
        let dlc = Dlc::load(&path)?;
        assert!(package.matches(&dlc));
        assert!(dlc.romfs(1).is_none() && dlc.romfs(6).is_some());
        crate::preferences::remember_dlc(dir.path(), Some(&path))?;
        assert_eq!(
            crate::preferences::recalled_dlc(dir.path())?,
            Some(path.clone())
        );
        crate::preferences::remember_dlc(dir.path(), None)?;
        assert!(crate::preferences::recalled_dlc(dir.path())?.is_none());
        assert!(path.is_file());
        Ok(())
    }

    #[test]
    fn reject_wrong_region_empty_encrypted_and_damaged_inputs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("dlc.cia");
        let test = |bytes: Vec<u8>, expected: &str| {
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(Package::check(&path).unwrap_err().to_string(), expected);
            assert!(!check(&path, "zh-Hans")
                .unwrap_err()
                .to_string()
                .contains('\x1f'));
        };
        let build = |content: &[u8]| cia(TITLE, 16, &[(0, None), (6, Some(content))]);
        test(cia(TITLE + 1, 16, &[(0, None)]), i18n::DLC_REGION);
        test(cia(TITLE, 16, &[(0, None), (1, None)]), i18n::DLC_EMPTY);
        let mut enc = add_on();
        enc[0x18f] = 0;
        test(build(&enc), i18n::DLC_ENCRYPTED);
        test(
            build(&ncch(TITLE, None, &[("aoc_base.bin", b"TBCR")])),
            i18n::DLC_DAMAGED,
        );
        let mut truncated = build(&add_on());
        truncated.pop();
        test(truncated, i18n::DLC_DAMAGED);
        test(
            cia(TITLE, 16, &[(0, None), (6, Some(&add_on())), (6, None)]),
            i18n::DLC_DAMAGED,
        );
        Ok(())
    }
}
