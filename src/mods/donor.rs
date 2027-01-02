//! Only verified RomFS extents cross the revision boundary.
use super::*;
use crate::i18n;
use crate::{engine::JP, preferences::Preferences};
use zakuro_fs::{layered::Donor, romfs::FileEntry};
const VOICE: &str = include_str!("../../profiles/ja-voice.paths");
const MOVIES: &str = include_str!("../../profiles/ja-movies.paths");
const TEXT: &str = include_str!("../../profiles/ja-text.paths");

pub fn enabled(p: &Preferences) -> bool {
    p.voice_locale == "ja"
        || matches!(p.movie_policy.as_str(), "ja" | "ja-en")
        || p.text_locale == "ja"
}

fn index(t: &Title) -> Result<BTreeMap<String, FileEntry>> {
    let fs = t.romfs.as_ref().ok_or("Missing RomFS")?;
    let mut pending = vec![(String::new(), fs.root()?)];
    let mut map = BTreeMap::new();
    let mut seen = BTreeSet::new();
    while let Some((prefix, dir)) = pending.pop() {
        for (id, d) in fs.subdirs(&dir) {
            if !seen.insert(id) || seen.len() > 4096 {
                return Err("Invalid donor directories".into());
            }
            let path = if d.name.is_empty() {
                prefix.clone()
            } else {
                format!("{prefix}{}/", d.name)
            };
            pending.push((path, d));
        }
        for (_, f) in fs.files(&dir) {
            if map.insert(format!("{prefix}{}", f.name), f).is_some() {
                return Err("Duplicate RomFS path".into());
            }
        }
    }
    Ok(map)
}

fn error(p: &Preferences, key: &str) -> Box<dyn std::error::Error> {
    i18n::Catalog::new(&p.ui_locale, Default::default())
        .get(key)
        .into_owned()
        .into()
}

pub(super) fn verify(path: &Path) -> Result<()> {
    let mut p = Preferences::default();
    p.jp_donor = Some(path.to_owned());
    let jp = open(&p)?;
    verify_resources(&jp, 1)
}

pub(super) fn verify_resources(title: &Title, version: usize) -> Result<()> {
    let files = index(title)?;
    for (label, group) in [("voices", VOICE), ("cutscenes", MOVIES), ("text", TEXT)] {
        let mut hash = Sha256::new();
        for path in group.lines().skip(2) {
            let f = files
                .get(path)
                .ok_or_else(|| format!("Missing {label}: {path}"))?;
            let bytes = title
                .read_romfs(f, 0, f.data_size.try_into()?)
                .ok_or_else(|| format!("Incomplete {label}: {path}"))?;
            hash.update(path.as_bytes());
            hash.update([0]);
            hash.update(Sha256::digest(bytes));
        }
        if Some(format!("{:x}", hash.finalize()).as_str()) != group.lines().nth(version) {
            return Err(format!(
                "The {label} have changed. Choose the unmodified, decrypted base game."
            )
            .into());
        }
    }
    Ok(())
}

fn open(p: &Preferences) -> Result<Title> {
    use zakuro_fs::FsError;
    let path = p
        .jp_donor
        .as_deref()
        .ok_or_else(|| error(p, i18n::CHOOSE_A_JAPANESE_DONOR_FILE_FIRST))?;
    let t = Title::load(path).map_err(|e| {
        log::warn!("Japanese donor: {e}");
        error(
            p,
            match e {
                FsError::UnknownFormat => i18n::DONOR_FORMAT,
                FsError::Encrypted(_) | FsError::EncryptedCia => i18n::DONOR_ENCRYPTED,
                FsError::NotAGame(_) => i18n::EXPECTED_A_DECRYPTED_JAPANESE_BASE,
                FsError::Io(_) => i18n::DONOR_READ,
                _ => i18n::DONOR_DAMAGED,
            },
        )
    })?;
    if t.program_id() != JP.id
        || t.ncch.product_code != JP.product
        || format!(
            "{:x}",
            Sha256::digest(t.code().map_err(|_| error(p, i18n::DONOR_DAMAGED))?)
        ) != JP.code
    {
        return Err(error(p, i18n::EXPECTED_A_DECRYPTED_JAPANESE_BASE));
    }
    Ok(t)
}

pub fn mount(
    p: &Preferences,
    cache: Option<&Path>,
    base: &Title,
    owners: &mut BTreeMap<String, String>,
    digest: &mut Sha256,
    content: &mut BTreeMap<String, Vec<u8>>,
    names: &mut Option<(Vec<u8>, Vec<u8>)>,
) -> Result<Donor> {
    let jp = open(p)?;
    let src = index(&jp).map_err(|_| error(p, i18n::DONOR_DAMAGED))?;
    let dst = index(base).map_err(|_| error(p, i18n::BASE_DAMAGED))?;
    let damaged = |i: usize| {
        error(
            p,
            if i == 0 {
                i18n::BASE_DAMAGED
            } else {
                i18n::DONOR_DAMAGED
            },
        )
    };
    let mut donor = Donor {
        image: jp.shared_image(),
        files: BTreeMap::new(),
    };
    let films = match p.movie_policy.as_str() {
        "auto" => p.voice_locale == "ja" && p.text_locale != "ru",
        "ja" | "ja-en" => true,
        "en" => false,
        _ => return Err("Invalid movie policy".into()),
    };
    for (active, name, group) in [
        (p.voice_locale == "ja", "voice", VOICE),
        (films, "movies", MOVIES),
        (p.text_locale == "ja", "text", TEXT),
    ] {
        if !active {
            continue;
        }
        let mut paths = group.lines();
        let expected = [paths.next().unwrap(), paths.next().unwrap()];
        let mut hashes = [Sha256::new(), Sha256::new()];
        for path in paths.clone() {
            for (i, (t, map)) in [(base, &dst), (&jp, &src)].into_iter().enumerate() {
                let f = map.get(path).ok_or_else(|| damaged(i))?;
                let data = t
                    .read_romfs(f, 0, f.data_size.try_into()?)
                    .ok_or_else(|| damaged(i))?;
                hashes[i].update(path.as_bytes());
                hashes[i].update([0]);
                hashes[i].update(Sha256::digest(data));
            }
        }
        for (i, h) in hashes.into_iter().enumerate() {
            let actual = format!("{:x}", h.finalize());
            if actual != expected[i] {
                log::warn!(
                    "{} {name} files do not match the original",
                    ["USA", "Japanese"][i]
                );
                return Err(damaged(i));
            }
            digest.update(actual);
        }
        println!("donor_group={name} files={}", paths.clone().count());
        if name == "text" {
            let usa = base.code()?;
            let patch = super::names::patch(&usa, &jp.code()?)?;
            *names = Some((usa, patch));
            for (path, data) in translated_files(cache, paths, base, &jp, &dst, &src)? {
                owners.insert(format!("romfs/{}", path.to_ascii_lowercase()), "@ja".into());
                content.insert(path, data);
            }
            continue;
        }
        if name == "movies" && p.movie_policy == "ja-en" {
            digest.update(b"ja-en-v1");
            for path in paths {
                let us = &dst[path];
                let source = &src[path];
                let video = base
                    .read_romfs(us, 0, us.data_size.try_into()?)
                    .ok_or_else(|| damaged(0))?;
                let audio = jp
                    .read_romfs(source, 0, source.data_size.try_into()?)
                    .ok_or_else(|| damaged(1))?;
                let mixed = super::movies::combine(video.to_vec(), audio)
                    .ok_or_else(|| format!("Cannot combine Japanese audio with {path}"))?;
                owners.insert(format!("romfs/{path}"), "@donor".into());
                content.insert(path.to_owned(), mixed);
            }
            continue;
        }
        for path in paths {
            let f = &src[path];
            owners.insert(
                format!("romfs/{}", path.to_ascii_lowercase()),
                "@donor".into(),
            );
            donor.files.insert(
                path.to_owned(),
                (jp.romfs.as_ref().unwrap().file_data_offset(f), f.data_size),
            );
        }
    }
    Ok(donor)
}
#[test]
fn route_counts() {
    for (group, n) in [(VOICE, 8857), (MOVIES, 12), (TEXT, 1459)] {
        let paths = group.lines().skip(2).collect::<BTreeSet<_>>();
        assert_eq!(paths.len(), n);
        assert!(paths
            .iter()
            .all(|p| safe_path(p).is_ok() && !p.ends_with(".bf")));
    }
}

// Cache paths come exclusively from the compiled manifest. An empty record
// means the verified USA asset stays in place. Never read a path from disk.
fn translated_files(
    cache: Option<&Path>,
    paths: std::str::Lines<'_>,
    base: &Title,
    jp: &Title,
    dst: &BTreeMap<String, FileEntry>,
    src: &BTreeMap<String, FileEntry>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    use std::io::Write;
    let key = format!(
        "{:x}",
        Sha256::digest(format!("ja-4:{CODE_SHA}:{}:{TEXT}", JP.code))
    );
    let entry = cache.map(|p| p.join("language-cache").join(format!("{key}.bin")));
    if let Some(file) = entry.as_ref().filter(|p| {
        p.symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 128 << 20)
    }) {
        if let Ok(bytes) = fs::read(file) {
            if let Some(rows) = decode_cache(paths.clone(), &bytes) {
                println!("language_cache=hit files={}", rows.len());
                return Ok(rows);
            }
        }
    }
    let mut bytes = Vec::new();
    let mut rows = BTreeMap::new();
    for path in paths {
        let a = base
            .read_romfs(&dst[path], 0, dst[path].data_size as usize)
            .ok_or("Missing USA extent")?;
        let b = jp
            .read_romfs(&src[path], 0, src[path].data_size as usize)
            .ok_or("Missing donor extent")?;
        let data = japanese::convert(path, a, b)
            .filter(|d| d != a)
            .unwrap_or_default();
        bytes.extend_from_slice(&u32::try_from(data.len())?.to_le_bytes());
        bytes.extend_from_slice(&data);
        if !data.is_empty() {
            rows.insert(path.to_string(), data);
        }
    }
    let checksum = Sha256::digest(&bytes);
    println!(
        "language_cache=generated files={} sha256={checksum:x}",
        rows.len()
    );
    bytes.extend_from_slice(&checksum);
    if let Some(path) = entry {
        let dir = path.parent().unwrap();
        let write = || -> Result<()> {
            fs::create_dir_all(dir)?;
            let mut f = tempfile::NamedTempFile::new_in(dir)?;
            f.write_all(&bytes)?;
            f.as_file().sync_all()?;
            f.persist(&path)?;
            Ok(())
        };
        if let Err(e) = write() {
            log::warn!("Language cache: {e}")
        }
    }
    Ok(rows)
}

fn decode_cache<'a>(
    paths: impl Iterator<Item = &'a str>,
    bytes: &[u8],
) -> Option<BTreeMap<String, Vec<u8>>> {
    let (mut data, hash) = bytes.split_at_checked(bytes.len().checked_sub(32)?)?;
    let digest = Sha256::digest(data);
    if format!("{digest:x}") != "76066a5f186d03af9934982bd0d0a15dc73da5ec58692a2e13f4c2c800b9ff5a"
        || &digest[..] != hash
    {
        return None;
    }
    let mut rows = BTreeMap::new();
    for path in paths {
        let (length, rest) = data.split_at_checked(4)?;
        let n = u32::from_le_bytes(length.try_into().ok()?) as usize;
        let (row, next) = rest.split_at_checked(n)?;
        if n > 0 {
            rows.insert(path.to_string(), row.to_vec());
        }
        data = next;
    }
    data.is_empty().then_some(rows)
}
