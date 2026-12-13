//! Only verified RomFS extents cross the revision boundary.
use super::*;
use crate::{engine::JP, preferences::Preferences};
use zakuro_fs::{layered::Donor, romfs::FileEntry};
const VOICE: &str = include_str!("../../profiles/ja-voice.paths");
const MOVIES: &str = include_str!("../../profiles/ja-movies.paths");
const TEXT: &str = include_str!("../../profiles/ja-text.paths");

pub fn enabled(p: &Preferences) -> bool {
    p.voice_locale == "ja" || p.movie_policy == "ja" || p.text_locale == "ja"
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

pub fn open(path: &Path) -> Result<Title> {
    let t = Title::load(path).map_err(|e| format!("Cannot read Japanese donor: {e}"))?;
    if t.program_id() != JP.id
        || t.ncch.product_code != JP.product
        || format!("{:x}", Sha256::digest(t.code()?)) != JP.code
    {
        return Err("Expected a decrypted Japanese base game (CTR-P-BG4J)".into());
    }
    Ok(t)
}

pub fn mount(
    p: &Preferences,
    base: &Title,
    owners: &mut BTreeMap<String, String>,
    digest: &mut Sha256,
    content: &mut BTreeMap<String, Vec<u8>>,
) -> Result<Donor> {
    let jp = open(
        p.jp_donor
            .as_deref()
            .ok_or("Choose a Japanese donor file first")?,
    )?;
    let src = index(&jp)?;
    let dst = index(base)?;
    let mut donor = Donor {
        image: jp.shared_image(),
        files: BTreeMap::new(),
    };
    let films = match p.movie_policy.as_str() {
        "auto" => p.voice_locale == "ja",
        "ja" => true,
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
                let f = map.get(path).ok_or_else(|| format!("Missing {path}"))?;
                let data = t
                    .read_romfs(f, 0, f.data_size.try_into()?)
                    .ok_or("Invalid file extent")?;
                hashes[i].update(path.as_bytes());
                hashes[i].update([0]);
                hashes[i].update(Sha256::digest(data));
            }
        }
        for (i, h) in hashes.into_iter().enumerate() {
            let actual = format!("{:x}", h.finalize());
            if actual != expected[i] {
                return Err(format!(
                    "{} {name} files do not match the original",
                    ["USA", "Japanese"][i]
                )
                .into());
            }
            digest.update(actual);
        }
        println!("donor_group={name} files={}", paths.clone().count());
        for path in paths {
            let f = &src[path];
            if name == "text" {
                let a = base
                    .read_romfs(&dst[path], 0, dst[path].data_size as usize)
                    .unwrap();
                let b = jp.read_romfs(f, 0, f.data_size as usize).unwrap();
                if let Some(bytes) = super::japanese::convert(path, a, b) {
                    if bytes != a {
                        owners.insert(format!("romfs/{}", path.to_ascii_lowercase()), "@ja".into());
                        content.insert(path.to_string(), bytes);
                    }
                }
                continue;
            }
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
