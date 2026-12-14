//! Easy Setup accepts one local ZIP per selection. Publish an immutable
//! directory first, then switch its entry in the ordered catalog atomically.
//! Manual profiles and their package directories are never rewritten.
use super::*;
use serde::Serialize;
use std::io::{self, Read, Write};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    #[serde(default)]
    pub packages: Vec<Package>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Package {
    pub id: String,
    version: String,
    directory: String,
}
impl Catalog {
    pub fn read(data: &Path) -> Result<Self> {
        let path = data.join("mods/installed.toml");
        let list: Self = match fs::read_to_string(path) {
            Ok(s) => toml::from_str(&s)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let mut seen = BTreeSet::new();
        for p in &list.packages {
            identifier(&p.id)?;
            if !seen.insert(&p.id)
                || p.directory.len() != 64
                || !p.directory.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err("Invalid package entry in mods/installed.toml".into());
            }
        }
        Ok(list)
    }

    pub fn directory(&self, data: &Path, id: &str) -> Option<PathBuf> {
        self.packages
            .iter()
            .find(|p| p.id == id)
            .map(|p| data.join("mods/packages").join(&p.directory))
    }
}

pub(super) fn identifier(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 128
        || id.starts_with('.')
        || id.ends_with('.')
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
    {
        return Err("Invalid package identifier".into());
    }
    Ok(())
}

fn unpack(file: fs::File, dest: &Path) -> Result<PathBuf> {
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.len() > 8192 {
        return Err("Too many entries in mod ZIP".into());
    }
    let mut remaining = 512u64 << 20;
    let mut manifest = None;
    let mut names = BTreeSet::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name()?.trim_end_matches('/').to_owned();
        safe_path(&name)?;
        if entry.is_symlink()
            || entry.enclosed_name().is_none()
            || !names.insert(name.to_ascii_lowercase())
            || name
                .split('/')
                .any(|c| c.starts_with('.') || c.chars().any(char::is_control))
        {
            return Err("Invalid or duplicate ZIP entry".into());
        }
        let out = dest.join(&name);
        if entry.is_dir() {
            continue;
        }
        if entry.size() > remaining {
            return Err("Mod ZIP exceeds 512 MiB uncompressed".into());
        }
        let parent = out.parent().ok_or("Missing mod directory")?;
        if out.file_name().is_some_and(|n| n == "mod.toml") {
            if manifest.replace(parent.to_owned()).is_some() {
                return Err("Use one mod per ZIP".into());
            }
        }
        fs::create_dir_all(parent)?;
        let mut target = fs::File::create_new(&out)?;
        let n = io::copy(&mut (&mut entry).take(remaining + 1), &mut target)?;
        if n != entry.size() {
            return Err("Mod ZIP entry size mismatch".into());
        }
        remaining -= n;
    }
    manifest.ok_or_else(|| "Expected a Dagda package containing mod.toml".into())
}

// Install selected examples through the same validation and publication
// path as external packages. They contain only manifests and small scripts.
fn bundled(name: &str) -> Result<fs::File> {
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};
    let mut out = ZipWriter::new(tempfile::tempfile()?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut add = |file: &str, text: &str| -> Result<()> {
        out.start_file(file, options)?;
        out.write_all(text.as_bytes())?;
        Ok(())
    };
    match name {
        "wardrobe" => add(
            "mod.toml",
            include_str!("../../examples/mods/wardrobe/mod.toml"),
        )?,
        "payout" => {
            add(
                "mod.toml",
                include_str!("../../examples/mods/payout/mod.toml"),
            )?;
            add(
                "bonus.rhai",
                include_str!("../../examples/mods/payout/bonus.rhai"),
            )?;
        }
        "training" => {
            add(
                "mod.toml",
                include_str!("../../examples/mods/training/mod.toml"),
            )?;
            add(
                "cost.rhai",
                include_str!("../../examples/mods/training/cost.rhai"),
            )?;
            add(
                "xp.rhai",
                include_str!("../../examples/mods/training/xp.rhai"),
            )?;
        }
        _ => return Err("Unknown built-in mod".into()),
    }
    Ok(out.finish()?)
}

pub fn install(data: &Path, archive: Option<&Path>, extras: &[String]) -> Result<()> {
    let mods = data.join("mods");
    let packages = mods.join("packages");
    fs::create_dir_all(&packages)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(mods.join(".install.lock"))?;
    lock.try_lock()?;
    let mut list = Catalog::read(data)?;
    let profile = data.join("profile.toml");
    let manual = if profile.try_exists()? {
        toml::from_str::<Profile>(&fs::read_to_string(profile)?)?.packages
    } else {
        vec![]
    };
    if let Some(path) = archive {
        stage(&packages, fs::File::open(path)?, &manual, &mut list)?;
    }
    for name in extras {
        // A repeat setup or upgrade must not replace a user's package.
        if !manual.contains(name) && !list.packages.iter().any(|p| p.id == *name) {
            stage(&packages, bundled(name)?, &manual, &mut list)?;
        }
    }
    let mut stage = tempfile::NamedTempFile::new_in(&mods)?;
    stage.write_all(toml::to_string_pretty(&list)?.as_bytes())?;
    stage.as_file().sync_all()?;
    stage.persist(mods.join("installed.toml"))?;
    println!(
        "Installed packages: {}. Manage them with F1 or L3.",
        list.packages.len()
    );
    Ok(())
}

fn stage(packages: &Path, mut file: fs::File, manual: &[String], list: &mut Catalog) -> Result<()> {
    use std::io::Seek;
    file.rewind()?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > 512 << 20 {
        return Err("Expected a mod ZIP up to 512 MiB".into());
    }
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    let directory = format!("{:x}", hash.finalize());
    let target = packages.join(&directory);
    file.rewind()?;
    let tmp = tempfile::tempdir_in(&packages)?;
    let content = unpack(file, tmp.path())?;
    let manifest: Manifest = toml::from_str(&fs::read_to_string(content.join("mod.toml"))?)?;
    identifier(&manifest.id)?;
    if manifest.api != 1 || manifest.code_sha256 != CODE_SHA || manifest.version.trim().is_empty() {
        return Err("Choose a Dagda API 1 mod for USA v2".into());
    }
    if manual.contains(&manifest.id) {
        return Err(format!("{} is already in profile.toml", manifest.id).into());
    }
    let item = Package {
        id: manifest.id,
        version: manifest.version,
        directory,
    };
    if !target.try_exists()? {
        fs::rename(&content, &target)?;
    } else if !target.symlink_metadata()?.is_dir() || !target.join("mod.toml").is_file() {
        return Err("The installed package folder needs repair".into());
    }
    let id = item.id.clone();
    if let Some(old) = list.packages.iter_mut().find(|p| p.id == id) {
        *old = item;
    } else {
        list.packages.push(item);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples_preserve_profiles_and_installed_order() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let data = tmp.path();
        let profile = "packages = ['wardrobe']\n";
        fs::write(data.join("profile.toml"), profile)?;
        for _ in 0..2 {
            install(
                data,
                None,
                &["training".into(), "wardrobe".into(), "payout".into()],
            )?;
        }
        let list = Catalog::read(data)?;
        assert_eq!(
            list.packages
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["training", "payout"]
        );
        assert_eq!(fs::read_to_string(data.join("profile.toml"))?, profile);
        assert!(list
            .directory(data, "training")
            .unwrap()
            .join("xp.rhai")
            .is_file());
        assert!(list
            .directory(data, "payout")
            .unwrap()
            .join("bonus.rhai")
            .is_file());
        Ok(())
    }

    #[test]
    fn bad_packages_leave_the_live_index_and_manual_files_alone() -> Result<()> {
        use zip::{write::SimpleFileOptions, ZipWriter};
        let tmp = tempfile::tempdir()?;
        let data = tmp.path();
        install(data, None, &["wardrobe".into()])?;
        let index = data.join("mods/installed.toml");
        let before = fs::read(&index)?;
        let input = data.join("broken.zip");
        for bad in [
            "../bad",
            "C:/bad",
            "x\\y",
            "bad/../file",
            "bad/mod.toml",
            "MOD.TOML",
        ] {
            let mut zip = ZipWriter::new(fs::File::create(&input)?);
            for name in ["mod.toml", bad] {
                zip.start_file(name, SimpleFileOptions::default())?;
                zip.write_all(include_bytes!("../../examples/mods/payout/mod.toml"))?;
            }
            drop(zip.finish()?);
            assert!(install(data, Some(&input), &[]).is_err(), "{bad}");
            assert_eq!(fs::read(&index)?, before);
            assert!(!data.join("mods/packages/bad").exists());
        }
        Ok(())
    }
}
