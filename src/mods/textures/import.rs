//! Import only color PNGs and pack.json. No mod code or user configuration is
//! installed from a texture archive. Staging is owned by the confirmation UI.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read, Write};

const MAX_FILES: usize = 65_536;
const MAX_PACK: u64 = 16 << 30;
const MAX_PNG: u64 = 256 << 20;
const MAX_CONFIG: u64 = 4 << 20;

pub struct Staged {
    pub(super) temp: tempfile::TempDir,
    pub entry: Entry,
}

// Google Drive exports large folders as multiple complete ZIPs, not the
// split byte streams of a spanned ZIP. Only group the timestamped series.
fn parts(path: &Path) -> Result<Vec<PathBuf>> {
    let stem = path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let single = || Ok(vec![path.to_owned()]);
    let Some((prefix, num)) = stem.rsplit_once('-') else {
        return single();
    };
    let Some((_, stamp)) = prefix.strip_suffix("-1").and_then(|s| s.rsplit_once('-')) else {
        return single();
    };
    if stamp.len() != 16
        || !stamp.ends_with('Z')
        || stamp.as_bytes()[8] != b'T'
        || num.len() != 3
        || !num.bytes().all(|c| c.is_ascii_digit())
    {
        return single();
    }
    let mut series = BTreeMap::new();
    let prefix = format!("{prefix}-");
    for file in fs::read_dir(path.parent().unwrap())? {
        let p = file?.path();
        if !p.extension().is_some_and(|s| s.eq_ignore_ascii_case("zip")) {
            continue;
        }
        if let Some(n) = p
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix(&prefix))
            .filter(|s| s.len() == 3)
            .and_then(|s| s.parse::<usize>().ok())
        {
            series.insert(n, p);
        }
    }
    if series.is_empty() || series.keys().copied().ne(1..=series.len()) {
        return Err("Missing a numbered ZIP. Keep all parts in the same folder.".into());
    }
    Ok(series.into_values().collect())
}

fn validate_title(part: &str) -> Result<()> {
    if part.len() == 16
        && part.starts_with("0004")
        && part.bytes().all(|b| b.is_ascii_hexdigit())
        && u64::from_str_radix(part, 16)? != TITLE
    {
        return Err(format!("Texture folder has a different game ID. Select {TITLE:016X}.").into());
    }
    Ok(())
}

struct CopyPack<'a> {
    out: &'a Path,
    seen: BTreeMap<String, [u8; 32]>,
    bytes: u64,
    files: usize,
    progress: &'a mut dyn FnMut(usize) -> bool,
}
impl CopyPack<'_> {
    fn step(&mut self) -> Result<()> {
        if !(self.progress)(self.files) {
            return Err("Cancelled".into());
        }
        self.files += 1;
        if self.files > MAX_FILES {
            return Err("Too many texture files".into());
        }
        Ok(())
    }
    fn folder(&mut self, from: &Path, dir: &Path, depth: u32) -> Result<()> {
        if depth > 40 {
            return Err("Texture folder nesting is too deep".into());
        }
        for file in fs::read_dir(dir)? {
            self.step()?;
            let file = file?;
            let ty = file.file_type()?;
            let p = file.path();
            if file.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if ty.is_dir() {
                self.folder(from, &p, depth + 1)?;
            } else if ty.is_file() {
                let rel = p
                    .strip_prefix(from)?
                    .to_str()
                    .ok_or("Invalid texture filename")?
                    .replace(std::path::MAIN_SEPARATOR, "/");
                if rel.to_ascii_lowercase().ends_with(".png") || file.file_name() == "pack.json" {
                    self.copy(&rel, file.metadata()?.len(), fs::File::open(&p)?)?;
                }
            }
        }
        Ok(())
    }
    fn archive(&mut self, path: &Path) -> Result<()> {
        let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
        if zip.len() > MAX_FILES {
            return Err("Too many ZIP entries".into());
        }
        for i in 0..zip.len() {
            self.step()?;
            let entry = zip.by_index(i)?;
            if entry.is_symlink() || entry.enclosed_name().is_none() {
                return Err("Invalid ZIP entry".into());
            }
            if entry.is_dir() {
                continue;
            }
            let rel = entry.name()?.replace('\\', "/");
            self.copy(&rel, entry.size(), entry)?;
        }
        Ok(())
    }
    fn copy(&mut self, rel: &str, size: u64, source: impl Read) -> Result<()> {
        // 3.1 ships a separate optional effect removal using duplicate
        // keys. It must never win traversal just by sorting first.
        if rel
            .split('/')
            .any(|part| part.eq_ignore_ascii_case("Digital Haze Filter Removal"))
        {
            return Ok(());
        }
        let config = rel.rsplit('/').next() == Some("pack.json");
        if !config && !rel.to_ascii_lowercase().ends_with(".png") {
            return Ok(());
        }
        super::super::safe_path(rel)?;
        for part in rel.split('/') {
            if part.starts_with('.') || part == "__MACOSX" {
                return Ok(());
            }
            if part.chars().any(char::is_control) {
                return Err("Invalid texture name".into());
            }
            validate_title(part)?;
        }
        if size > if config { MAX_CONFIG } else { MAX_PNG } || size > MAX_PACK - self.bytes {
            return Err("Texture pack exceeds size limit".into());
        }
        let dst = self.out.join(rel);
        let key = rel.to_lowercase();
        if self.seen.contains_key(&key) {
            return Err(format!("Duplicate texture path: {rel}").into());
        }
        fs::create_dir_all(dst.parent().unwrap())?;
        let mut file = fs::File::create_new(&dst)?;
        let mut buf = vec![0u8; 128 * 1024];
        let mut input = source.take(size + 1);
        let mut sha = Sha256::new();
        let mut written = 0;
        loop {
            if !(self.progress)(self.files) {
                return Err("Cancelled".into());
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
            file.write_all(&buf[..n])?;
            written += n as u64;
        }
        drop(file);
        if written != size {
            return Err("Texture size changed during import".into());
        }
        if config {
            Pack::validate_config(&dst)?;
        } else {
            use std::io::{Seek, SeekFrom};
            if size < 45 {
                return Err(format!("Incomplete PNG: {rel}").into());
            }
            let mut png = fs::File::open(&dst)?;
            // Check both ends without decoding multi-gigabyte packs on install.
            let mut end = [0; 12];
            png.seek(SeekFrom::End(-12))?;
            png.read_exact(&mut end)?;
            if &end != b"\0\0\0\0IEND\xae\x42\x60\x82" {
                return Err(format!("Incomplete PNG: {rel}").into());
            }
            png.rewind()?;
            let mut decoder = png::Decoder::new(BufReader::new(png));
            let header = decoder
                .read_header_info()
                .map_err(|e| format!("Invalid PNG {rel}: {e}"))?;
            if header.width == 0
                || header.height == 0
                || header.width > 8192
                || header.height > 8192
            {
                return Err(format!("Unsupported image dimensions: {rel}").into());
            }
        }
        self.seen.insert(key, sha.finalize().into());
        self.bytes += written;
        Ok(())
    }
}

pub fn stage(
    data: &Path,
    source: &Path,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Staged> {
    let base = root(data);
    fs::create_dir_all(&base)?;
    let source = source.canonicalize()?;
    let managed = base.canonicalize()?;
    if managed.starts_with(&source) || source.starts_with(&managed) {
        return Err("Select a pack outside the managed texture directory.".into());
    }
    let temp = tempfile::Builder::new()
        .prefix("pack-")
        .rand_bytes(16)
        .tempdir_in(&base)?;
    let mut copy = CopyPack {
        out: temp.path(),
        seen: BTreeMap::new(),
        bytes: 0,
        files: 0,
        progress: &mut progress,
    };
    let folder = source.is_dir();
    let fallback = if folder {
        source.file_name()
    } else {
        source.file_stem()
    }
    .unwrap_or_default()
    .to_string_lossy();
    validate_title(&fallback)?;
    if folder {
        if fallback.eq_ignore_ascii_case("textures") {
            if let Some(parent) = source
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
            {
                validate_title(parent)?;
            }
        }
        copy.folder(&source, &source, 0)?;
    } else {
        if !source.is_file()
            || !source
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
        {
            return Err("Choose a texture ZIP or folder".into());
        }
        for p in parts(&source)? {
            copy.archive(&p)?
        }
    }
    let mut counts = BTreeMap::new();
    let mut first = None;
    let mut same = true;
    Pack::open_filtered(temp.path(), &Rules::default(), |path| {
        let component = path.iter().next().unwrap().to_string_lossy();
        if let Some(top) = &first {
            if *top != component {
                same = false;
            }
        } else {
            first = Some(component.into_owned());
        }
        *counts.entry(Category::of(path)).or_default() += 1;
        true
    })
    .ok_or("No compatible Citra or Azahar PNGs found")?;
    let mut hash = Sha256::new();
    for (path, sha) in copy.seen {
        hash.update(path.as_bytes());
        hash.update([0]);
        hash.update(sha);
    }
    let digest = format!("{:x}", hash.finalize());
    let name = first
        .filter(|n| {
            same && !folder
                && temp.path().join(n).is_dir()
                && !n.eq_ignore_ascii_case("textures")
                && !n.eq_ignore_ascii_case("load")
                && !n.eq_ignore_ascii_case(&format!("{:016X}", TITLE))
                && Category::of(&Path::new(n).join("x")) == Category::Other
        })
        .unwrap_or_else(|| fallback.into_owned());
    let name: String = name.chars().filter(|c| !c.is_control()).take(96).collect();
    if name.trim().is_empty() {
        return Err("Choose a named texture pack".into());
    }
    let mut entry = Entry {
        directory: temp
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        name,
        digest,
        bytes: copy.bytes,
        counts,
        enabled: true,
        disabled: BTreeSet::new(),
        prewarm: false,
    };
    entry.recommended();
    fs::write(temp.path().join(".dagda"), &entry.digest)?;
    Ok(Staged { temp, entry })
}
