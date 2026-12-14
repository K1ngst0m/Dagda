//! Citra and Azahar store the cartridge and SD slots under the same ID0/ID1.
//! Never combine two profiles or copy the emulator's archive metadata.
use super::{hash, publish, slot_file, Preview};
use crate::Result;
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const CART: &str = "title/00040000/0019a200/data/00000001";
const SD: &str = "extdata/00000000/000019A2/user/sdds4";
const INDEX: &str = "sdds4game98.sav";

fn profiles(root: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name();
            let name = id.to_str()?;
            (name.len() == 32
                && name.bytes().all(|b| b.is_ascii_hexdigit())
                && e.file_type().ok()?.is_dir())
            .then(|| e.path())
        })
}

fn has_archives(root: &Path) -> bool {
    [
        CART,
        SD,
        "title/00040000/0019A200/data/00000001",
        &SD.to_ascii_lowercase(),
    ]
    .iter()
    .any(|dir| root.join(dir).is_dir())
}

fn scan(cards: &Path, out: &mut Vec<PathBuf>) {
    for id in profiles(cards) {
        out.extend(profiles(&id).filter(|p| has_archives(p)));
    }
}

pub fn discover() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        bases.push(home.join(".local/share"));
        bases.push(home.join("Library/Application Support"));
        for app in ["org.citra_emu.citra", "org.azahar_emu.Azahar"] {
            bases.push(home.join(".var/app").join(app).join("data"));
        }
    }
    for key in ["XDG_DATA_HOME", "APPDATA"] {
        bases.extend(env::var_os(key).map(PathBuf::from));
    }
    let mut found = vec![];
    for base in bases {
        for app in ["citra-emu", "azahar-emu", "Citra", "Azahar"] {
            scan(&base.join(app).join("sdmc/Nintendo 3DS"), &mut found);
        }
    }
    found.sort();
    found.dedup();
    found
}

// Accept a user directory, SD card, profile, or the folder opened by
// the emulator's Save Data / Extra Data command, including its parents.
pub fn locate(folder: &Path) -> Result<Vec<PathBuf>> {
    let folder = folder.canonicalize()?;
    let mut found = vec![];
    for suffix in ["sdmc/Nintendo 3DS", "Nintendo 3DS", ""] {
        scan(&folder.join(suffix), &mut found);
    }
    for root in folder.ancestors().take(6) {
        let rel = folder
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let matches = |dir: &str| {
            dir.to_ascii_lowercase()
                .starts_with(&format!("{}/", rel.to_ascii_lowercase()))
                || dir.eq_ignore_ascii_case(&rel)
        };
        if (rel.is_empty() || matches(CART) || matches(SD)) && has_archives(root) {
            found.push(root.to_owned());
            break;
        }
    }
    found.sort();
    found.dedup();
    if found.is_empty() {
        return Err("No USA save archive here".into());
    }
    Ok(found)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub root: PathBuf,
    slots: [Option<Vec<u8>>; 5],
    index: Option<Vec<u8>>,
}

fn archive(root: &Path, dir: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in dir.split('/') {
        let mut next = path.join(part);
        if matches!(part, "0019a200" | "000019A2") {
            let alt = path.join(if part == "0019a200" {
                "0019A200"
            } else {
                "000019a2"
            });
            if !next.try_exists()? {
                next = alt;
            } else if alt.try_exists()? && next.canonicalize()? != alt.canonicalize()? {
                return Err("Ambiguous save archive".into());
            }
        }
        match next.symlink_metadata() {
            Ok(m) if m.is_dir() => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err("Invalid archive folder".into()),
        }
        path = next;
    }
    Ok(path)
}

fn read_file(path: &Path, size: usize) -> Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() == (size + 0x80) as u64 => (),
        _ => return Err(format!("Invalid save file {}", path.display()).into()),
    }
    let mut data = vec![0; size + 0x80];
    fs::File::open(path)?.read_exact(&mut data)?;
    if &data[..8] != b"DDS4GAME" || data[12..16] != (size as u32).to_le_bytes() {
        return Err("Invalid DDS4GAME container".into());
    }
    if size != 32 {
        let level = u16::from_le_bytes([data[0xe4], data[0xe5]]);
        let name = crate::data::text(&zakuro_core::memory::TextCodec::ShiftJis, &data[0x80..0x92]);
        if name.is_empty() || name.contains('\u{fffd}') || !(1..=999).contains(&level) {
            return Err("Invalid player header".into());
        }
    }
    Ok(Some(data))
}

impl Import {
    pub fn read(root: &Path, data: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let profile = data.canonicalize()?;
        if root.starts_with(&profile) || profile.starts_with(&root) {
            return Err("Overlapping save folders".into());
        }
        let cart = archive(&root, CART)?;
        let sd = archive(&root, SD)?;
        let mut slots: [Option<Vec<u8>>; 5] = Default::default();
        for (i, slot) in slots.iter_mut().enumerate() {
            let path = if i == 0 {
                cart.join("sdds4game1.sav")
            } else {
                sd.join(format!("sdds4game{i}.sav"))
            };
            *slot = read_file(&path, 0x2a7a4)?;
        }
        if slots.iter().all(Option::is_none) {
            return Err("No saved games".into());
        }
        Ok(Self {
            root,
            slots,
            index: read_file(&cart.join(INDEX), 32)?,
        })
    }

    pub fn preview(&self) -> [Preview; 5] {
        self.slots.each_ref().map(|slot| match slot {
            None => Preview::Empty,
            Some(file) => Preview::Header(file[0x80..0xe8].try_into().unwrap()),
        })
    }

    pub fn install(self, data: &Path) -> Result<()> {
        let scratch = tempfile::tempdir_in(data)?;
        let candidate = scratch.path().join("user");
        let user = data.join("user");
        if user.try_exists()? {
            hash(&user, Some(&candidate))?;
        }
        // Match the title's FormatInfo (size, directories, files, duplicate).
        for (dir, info) in [
            ("savedata/000400000019A200", [0x40000u32, 0, 6, 0]),
            ("extdata/00000000000019A2", [0, 2, 256, 0]),
        ] {
            fs::create_dir_all(candidate.join(dir))?;
            replace(
                &candidate.join(format!("{dir}.format")),
                Some(&info.map(u32::to_le_bytes).concat()),
            )?;
        }
        fs::create_dir_all(candidate.join(slot_file(1)).parent().unwrap())?;
        replace(
            &candidate.join(slot_file(0)).with_file_name(INDEX),
            self.index.as_deref(),
        )?;
        for (i, slot) in self.slots.iter().enumerate() {
            replace(&candidate.join(slot_file(i)), slot.as_deref())?;
        }
        publish(data, &candidate)?;
        println!("imported_slots={}", self.slots.iter().flatten().count());
        Ok(())
    }
}

fn replace(path: &Path, contents: Option<&[u8]>) -> Result<()> {
    if path.try_exists()? {
        fs::remove_file(path)?;
    }
    if let Some(bytes) = contents {
        let mut out = fs::File::create_new(path)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        if fs::read(path)? != bytes {
            return Err("Staged save verification failed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preferences::{Direction::*, Menu, Page, Restart},
        saves,
    };

    fn file(level: u8) -> Vec<u8> {
        let mut bytes = vec![0; 0x2a824];
        bytes[..8].copy_from_slice(b"DDS4GAME");
        bytes[12..16].copy_from_slice(&0x2a7a4u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"Test");
        bytes[0xe4] = level;
        bytes
    }

    #[test]
    fn import_is_confirmed_rechecked_paired_and_reversible() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let data = temp.path().join("game");
        let user = data.join("user");
        let cards = temp.path().join("sdmc/Nintendo 3DS");
        let root = cards.join("0".repeat(32)).join("1".repeat(32));
        let cart = root.join(CART);
        let sd = root.join(SD);
        for dir in [&cart, &sd, user.join(slot_file(1)).parent().unwrap()] {
            fs::create_dir_all(dir)?;
        }
        fs::write(user.join(slot_file(2)), file(30))?;
        fs::write(user.join("keep"), b"local")?;
        let old = hash(&user, None)?;
        let main = cart.join("sdds4game1.sav");
        fs::write(&main, file(1))?;
        fs::write(sd.join("sdds4game1.sav"), file(2))?;
        let roots = locate(&cards)?;
        assert_eq!(roots, vec![root.canonicalize()?]);
        for p in [temp.path(), &cart, &sd, sd.parent().unwrap()] {
            assert_eq!(locate(p)?, roots);
        }
        let mut m = Menu::new(Default::default(), data.clone());
        m.toggle();
        m.row = 10;
        m.action(Accept);
        m.action(Up);
        m.action(Accept);
        assert_eq!(m.page, Page::Sources);
        m.choose_source(cart.clone());
        assert_eq!(m.page, Page::Import);
        assert!(!m.action(Accept));
        assert_eq!(m.page, Page::Sources);
        m.action(Accept);
        m.action(Down);
        fs::write(&main, file(3))?;
        assert!(!m.action(Accept));
        assert!(m.restart.is_none());
        assert_eq!(hash(&user, None)?, old);
        assert!(saves::list(&data)?.is_empty());
        m.action(Back);
        m.action(Accept);
        let source = hash(&cards, None)?;
        m.action(Down);
        assert!(m.action(Accept));
        let Some(Restart::Import(files)) = m.restart else {
            panic!()
        };
        files.install(&data)?;
        assert_eq!(hash(&cards, None)?, source);
        assert_eq!(fs::read(user.join(slot_file(0)))?, file(3));
        assert_eq!(fs::read(user.join(slot_file(1)))?, file(2));
        assert!(!user.join(slot_file(2)).exists());
        assert_eq!(fs::read(user.join("keep"))?, b"local");
        saves::restore(&data, &saves::list(&data)?[0])?;
        assert_eq!(hash(&user, None)?, old);
        Ok(())
    }

    #[test]
    fn reject_wrong_region_empty_damaged_or_linked_archives() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let data = temp.path().join("game");
        let root = temp.path().join("source");
        let wrong = root.join("title/00040000/00166b00/data/00000001");
        fs::create_dir_all(&wrong)?;
        fs::create_dir_all(&data)?;
        fs::create_dir_all(root.join(CART))?;
        fs::write(wrong.join("sdds4game1.sav"), file(4))?;
        assert!(locate(&wrong).is_err());
        assert!(Import::read(&root, &data).is_err());
        let slot = root.join(CART).join("sdds4game1.sav");
        let mut bad = file(10);
        bad[0] = 0;
        for bytes in [bad, file(0), file(1)[..0xe8].to_vec()] {
            fs::write(&slot, bytes)?;
            assert!(Import::read(&root, &data).is_err());
        }
        fs::write(&slot, file(4))?;
        assert!(Import::read(&root, &root).is_err());
        let sd = root.join(SD.to_ascii_lowercase());
        fs::create_dir_all(&sd)?;
        fs::write(sd.join("sdds4game4.sav"), file(14))?;
        assert!(
            matches!(Import::read(&root,&data)?.preview()[4],Preview::Header(h) if h[0x64]==14)
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&slot, sd.join("sdds4game2.sav"))?;
            assert!(Import::read(&root, &data).is_err());
        }
        Ok(())
    }
}
