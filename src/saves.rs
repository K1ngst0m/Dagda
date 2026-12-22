pub mod emulator;
use crate::Result;
pub use dagda_host::saves::{backup, check, list, restore, Session};
use dagda_host::saves::{hash, publish};
#[cfg(test)]
use std::fs;
use std::{fs::File, path::Path};

pub enum Preview {
    Empty,
    Unavailable,
    Header([u8; 0x68]),
}

// Read the same slot header used by the Load screen. The primary slot is
// cartridge data. Slots 2–5 have a separate, one-based ExtData namespace.
pub(crate) fn slot_file(slot: usize) -> String {
    if slot == 0 {
        "savedata/000400000019A200/sdds4game1.sav".into()
    } else {
        format!("extdata/00000000000019A2/sdds4/sdds4game{slot}.sav")
    }
}
fn header(path: &Path) -> std::io::Result<Preview> {
    use std::io::Read;
    let mut file = match File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Preview::Empty),
        other => other?,
    };
    let mut container = [0u8; 0x80];
    file.read_exact(&mut container)?;
    let size = u32::from_le_bytes(container[12..16].try_into().unwrap());
    if &container[..8] != b"DDS4GAME"
        || size != 0x2a7a4
        || file.metadata()?.len() != u64::from(size) + 0x80
    {
        return Ok(Preview::Unavailable);
    }
    let mut raw = [0u8; 0x68];
    file.read_exact(&mut raw)?;
    Ok(Preview::Header(raw))
}
pub fn preview(data: &Path, name: &str) -> Result<[Preview; 5]> {
    check(data, name)?;
    let root = data.join("backups").join(name);
    Ok(std::array::from_fn(|i| {
        header(&root.join(slot_file(i))).unwrap_or(Preview::Unavailable)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_distinguishes_missing_slots_from_bad_headers() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let data = temp.path();
        let slot = |i| data.join("user").join(slot_file(i));
        fs::create_dir_all(slot(0).parent().unwrap())?;
        fs::create_dir_all(slot(4).parent().unwrap())?;
        let mut bytes = vec![0; 0x2a824];
        bytes[..8].copy_from_slice(b"DDS4GAME");
        bytes[12..16].copy_from_slice(&0x2a7a4u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"Test");
        bytes[0xe4] = 14;
        fs::write(slot(4), &bytes)?;
        fs::write(slot(1), &bytes[..0xe8])?;
        bytes[0] = 0;
        fs::write(slot(0), bytes)?;
        let id = backup(data)?.unwrap();
        let result = preview(data, &id)?;
        assert!(matches!(result[0], Preview::Unavailable));
        assert!(matches!(result[1], Preview::Unavailable));
        assert!(matches!(result[2], Preview::Empty));
        assert!(matches!(result[4],Preview::Header(h) if &h[..4]==b"Test" && h[0x64]==14));
        assert!(preview(data, "../user").is_err());
        Ok(())
    }
}
