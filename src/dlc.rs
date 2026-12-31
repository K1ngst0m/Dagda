//! One USA add-on title. The guest enumerates TMD rows 1..=32, then opens
//! the installed NCCHs by index. Row zero is the catalog, not a quest.
use crate::{i18n, Result};
use std::path::{Path, PathBuf};
use zakuro_core::memory::Memory;
use zakuro_fs::{Dlc, FsError};

const TITLE: u64 = 0x0004_008c_0019_a200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub path: PathBuf,
    pub version: u16,
    pub count: u32,
}

pub fn select(slot: &mut Option<PathBuf>, path: PathBuf) -> Result<()> {
    if crate::content::omitted(&path) {
        return Ok(());
    }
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
        mido::support::stage("validate DLC");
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
        let mut count = 0;
        mido::mods::check_dlc(
            &dlc,
            TITLE,
            [i18n::DLC_REGION, i18n::DLC_ENCRYPTED, i18n::DLC_DAMAGED],
            |row, fs, partition| {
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
                Ok(())
            },
        )?;
        if count == 0 {
            return Err(i18n::DLC_EMPTY.into());
        }
        mido::support::content("dlc", dlc.version.into(), count as usize);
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

// The guest loads add-on names into aocApplication, but the artwork and
// UniteTable rows live in each mounted content's separate RomFS.
pub type Recipes = std::collections::HashMap<u16, Vec<u16>>;
pub type Portraits = std::collections::HashMap<u16, (Vec<u8>, Vec<u8>)>;

#[derive(Default)]
pub struct MenuData {
    pub recipes: Recipes,
    pub portraits: Portraits,
}

fn read_recipes(bytes: &[u8], recipes: &mut Recipes) -> Option<()> {
    use crate::{data::half, game::word};
    if bytes.len() < 16 || &bytes[..4] != b"TBCR" || word(bytes, 8) == 0 {
        return None;
    }
    let at = word(bytes, 4).checked_add(word(bytes, 12))? as usize;
    let table = bytes.get(at..)?;
    if table.len() < 16 || &table[..4] != b"TBL1" || word(table, 8) != 28 {
        return None;
    }
    let size = word(table, 4) as usize;
    if size > 512 * 28 || size % 28 != 0 {
        return None;
    }
    for row in table.get(16..16 + size)?.chunks_exact(28) {
        let result = half(row, 26);
        let parents: Vec<_> = (1..13)
            .map(|i| half(row, 2 * i))
            .take_while(|&id| id != 0)
            .collect();
        if (1..=0x500).contains(&result)
            && parents.len() >= 2
            && parents.iter().all(|&v| v <= 0x500)
        {
            recipes.insert(result, parents);
        }
    }
    Some(())
}

impl MenuData {
    pub fn mounted(packages: &[Dlc], draw: bool) -> Result<Self> {
        let mut data = Self::default();
        for package in packages {
            mido::mods::check_dlc(
                package,
                TITLE,
                [i18n::DLC_REGION, i18n::DLC_ENCRYPTED, i18n::DLC_DAMAGED],
                |index, fs, part| {
                    if index == 0 {
                        return Ok(());
                    }
                    let read = |path: &str| {
                        let file = fs.lookup(path).ok()?;
                        let start = fs.file_data_offset(&file);
                        let end = start.checked_add(file.data_size)?;
                        part.get(start as usize..end as usize)
                    };
                    if let Some(table) = read("tbl/UniteTable.tbb") {
                        read_recipes(table, &mut data.recipes);
                    }
                    if !draw {
                        return Ok(());
                    }
                    let root = fs.root()?;
                    let Some((_, tex)) = fs
                        .subdirs(&root)
                        .into_iter()
                        .find(|(_, dir)| dir.name == "tex")
                    else {
                        return Ok(());
                    };
                    for (_, dir) in fs.subdirs(&tex) {
                        let Some(model) = dir
                            .name
                            .strip_prefix("stbustup")
                            .and_then(|s| s.parse::<u16>().ok())
                        else {
                            continue;
                        };
                        let Some(key) = model.checked_add(1) else {
                            continue;
                        };
                        if data.portraits.contains_key(&key) {
                            continue;
                        }
                        let Some(image) =
                            read(&format!("tex/stbustup{model:03}/st_bu_en{model:03}.cmp"))
                        else {
                            continue;
                        };
                        let Some(sheet) = read(&format!("tex/stbustup{model:03}.ttd")) else {
                            continue;
                        };
                        if image.len() <= 1024 * 1024
                            && sheet.len() <= 65536
                            && sheet.starts_with(b"201\0stbustup")
                        {
                            data.portraits.insert(key, (image.to_vec(), sheet.to_vec()));
                        }
                    }
                    Ok(())
                },
            )?;
        }
        Ok(data)
    }
}

// USA v2 stores the numeric ID before each text field. Neither bank
// is indexed by the demon/skill number.
pub fn demon_name(m: &Memory, id: u16) -> Option<String> {
    let p = record(m, 0x374, 40, 0, id)?;
    let row = crate::game::words::<40>(m, p)?;
    let name = crate::data::text(&m.text_codec, &row[2..]);
    (!name.is_empty()).then_some(name)
}
pub fn skill_name(m: &Memory, id: u16) -> Option<String> {
    let p = record(m, 0x42c, 32, 0, id)?;
    let row = crate::game::words::<32>(m, p)?;
    let name = crate::data::text(&m.text_codec, &row[2..]);
    (!name.is_empty()).then_some(name)
}

pub fn launcher() -> bool {
    !crate::content::local_session(true)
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
    #[test]
    fn mounted_names_override_placeholders_only_while_the_bank_is_live() {
        use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};
        let mut m = Memory::new(false, 0x0400_0000);
        let block = m.phys.allocate(MemoryRegion::Application, 0x3000).unwrap();
        m.map(
            0x570000,
            block.addr,
            0x3000,
            Permission::RW,
            MemoryState::Private,
        );
        let app = 0x571000;
        assert!(m.write32_privileged(0x570280, app));
        for (offset, stride, bank, id) in [(0x374, 40, 0x572000, 44), (0x42c, 32, 0x572100, 91)] {
            assert!(m.write32_privileged(app + offset, 2));
            assert!(m.write32_privileged(app + offset + 4, bank));
            assert!(m.write32_privileged(bank, 999));
            assert!(
                m.write32_privileged(bank + stride, id | (u32::from_le_bytes(*b"OK\0\0") << 16))
            );
        }
        assert_eq!(crate::battle::demon_name(&m, 44).as_deref(), Some("OK"));
        assert_eq!(crate::battle::skill_name(&m, 91), "OK");
        assert!(demon_name(&m, 45).is_none());
        assert!(skill_name(&m, 92).is_none());
        assert!(m.write32_privileged(0x570280, 0));
        assert!(demon_name(&m, 44).is_none() && skill_name(&m, 91).is_none());
    }

    #[test]
    fn special_fusion_uses_result_id_and_stops_at_terminator() {
        let mut file = vec![0u8; 76];
        file[..4].copy_from_slice(b"TBCR");
        file[4] = 32;
        file[8] = 2;
        file[32..36].copy_from_slice(b"TBL1");
        file[36] = 28;
        file[40] = 28;
        for (i, value) in [(0, 44u16), (1, 498), (2, 428), (3, 487), (5, 99), (13, 497)] {
            file[48 + 2 * i..50 + 2 * i].copy_from_slice(&value.to_le_bytes());
        }
        let mut recipes = Recipes::new();
        for end in 0..file.len() {
            assert!(read_recipes(&file[..end], &mut recipes).is_none());
        }
        assert!(recipes.is_empty());
        read_recipes(&file, &mut recipes).unwrap();
        assert_eq!(recipes, Recipes::from([(497, vec![498, 428, 487])]));
    }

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
