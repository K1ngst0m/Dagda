//! Resolve a package-relative RomFS mirror before the launch is published.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Language {
    pub locale: String,
    pub directory: String,
}

pub(super) fn collect(root: &Path, spec: &Language) -> Result<BTreeMap<String, String>> {
    safe_path(&spec.directory)?;
    let mut dir = root.to_owned();
    for component in spec.directory.split('/') {
        dir.push(component);
        if !dir.symlink_metadata()?.is_dir() {
            return Err("Language root must be a local directory".into());
        }
    }
    let mut pending = vec![dir.clone()];
    let mut names = BTreeSet::new();
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    while let Some(parent) = pending.pop() {
        for entry in fs::read_dir(parent)? {
            let entry = entry?;
            let file = entry.path();
            let target = file
                .strip_prefix(&dir)?
                .to_str()
                .ok_or("Invalid language path")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            safe_path(&target)?;
            if !names.insert(target.to_ascii_lowercase()) || names.len() > 32768 {
                return Err(format!("Conflicting or excessive language paths at {target}").into());
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(file);
                continue;
            }
            if !kind.is_file() {
                return Err(format!("Unsupported language file {target}").into());
            }
            let size = entry.metadata()?.len();
            total = total
                .checked_add(size)
                .ok_or("Language package too large")?;
            if size == 0 || size > 32 << 20 || total > 512 << 20 {
                return Err(format!("Invalid language asset size at {target}").into());
            }
            files.insert(target.clone(), format!("{}/{}", spec.directory, target));
        }
    }
    if files.is_empty() {
        return Err("Empty language package".into());
    }
    Ok(files)
}

pub(super) fn validate(path: &str, old: &[u8], new: &[u8]) -> Result<()> {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let valid = match ext.as_str() {
        "mbm" | "mbm2" => {
            let (a, b) = message::directory(old)?;
            let (x, y) = message::directory(new)?;
            let ids = |d: &[u8], start, end| {
                (start..end)
                    .step_by(16)
                    .map(|i| (word(d, i), word(d, i + 4) != 0))
                    .collect::<Vec<_>>()
            };
            ids(old, a, b) == ids(new, x, y)
        }
        "tbb" => same_table_layout(old, new),
        "tbl" => old.len() == new.len(),
        "cmp" | "stex" => compatible_texture(old, new),
        "bcfnt" => {
            old.len() >= 84
                && new.len() >= 84
                && new.starts_with(b"CFNT")
                && new[35] == old[35]
                && word(new, 12) as usize == new.len()
        }
        _ => false,
    };
    if !valid {
        return Err(format!("Incompatible language asset {path}").into());
    }
    Ok(())
}

fn layout(data: &[u8]) -> Option<[u8; 16]> {
    let raw;
    let d = if data.first() == Some(&17) {
        if zakuro_fs::lz77::decompressed_size(data).ok()? > 32 << 20 {
            return None;
        }
        raw = zakuro_fs::lz77::decompress(data).ok()?;
        &raw[..]
    } else {
        data
    };
    (d.get(..4)? == b"STEX").then(|| d.get(12..28)?.try_into().ok())?
}

pub(super) fn same_table_layout(old: &[u8], new: &[u8]) -> bool {
    if !old.starts_with(b"TBCR") || old.len() < 12 || new.len() != old.len() {
        return false;
    }
    let start = word(old, 4) as usize;
    let count = word(old, 8) as usize;
    if start < 12 + count * 4 || start > old.len() || old[..start] != new[..start] {
        return false;
    }
    (0..count).all(|i| {
        let p = start + word(old, 12 + i * 4) as usize;
        p + 16 <= old.len() && old[p..p + 16] == new[p..p + 16]
    })
}
pub(super) fn compatible_texture(a: &[u8], b: &[u8]) -> bool {
    layout(a).is_some_and(|l| Some(l) == layout(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_escapes_scripts_and_case_collisions() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("romfs");
        fs::create_dir(&dir).unwrap();
        let spec = Language {
            locale: "ko".into(),
            directory: "romfs".into(),
        };
        fs::write(dir.join("a.tbl"), [1]).unwrap();
        assert_eq!(collect(root.path(), &spec).unwrap().len(), 1);
        assert!(validate("event/test.bf", &[0], &[1]).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.path(), dir.join("out")).unwrap();
            assert!(collect(root.path(), &spec).is_err());
            fs::remove_file(dir.join("out")).unwrap();
            fs::write(dir.join("A.tbl"), [2]).unwrap();
            assert!(collect(root.path(), &spec).is_err());
        }
    }
}
