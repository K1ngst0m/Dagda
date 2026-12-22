// Shared by both games. The enclosing module supplies the title-specific
// resource policy, font filenames, hook addresses and texture prefetcher.
mod archive;
mod bundled;
pub(crate) mod charset;
mod code;
mod install;
pub use install::install;
fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
fn half(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
}
mod language;
pub mod logic;
mod message;

mod model;
mod selection;
use crate::{Options, Result};
pub use selection::Selection;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use zakuro_fs::Title;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    #[serde(default)]
    packages: Vec<String>,
    textures: Option<zakuro_gpu::pack::Rules>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    api: u16,
    id: String,
    version: String,
    code_sha256: String,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    conflicts: Vec<String>,
    #[serde(default)]
    overrides: Vec<String>,
    #[serde(default)]
    ui: BTreeMap<String, String>,
    #[serde(default)]
    files: BTreeMap<String, String>,
    #[serde(default)]
    models: BTreeMap<String, String>,
    #[serde(default)]
    archive: BTreeMap<String, String>,
    #[serde(default)]
    messages: Vec<Message>,
    code_patch: Option<String>,
    battle_reward: Option<String>,
    battle_experience: Option<String>,
    skill_cost: Option<String>,
    font: Option<charset::Typeface>,
    language: Option<language::Language>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    file: String,
    id: u32,
    from: String,
    to: String,
}

#[derive(Default)]
pub struct Active {
    pub modified: bool,
    pub live_textures: textures::Live,
    pub typeface: Option<ab_glyph::FontArc>,
    pub textures: Option<zakuro_gpu::pack::Rules>,
    pub codec: charset::Codec,
    pub donor: Option<std::sync::Arc<zakuro_fs::layered::Donor>>,
    temp: Option<TempDir>,
    pub ui: BTreeMap<String, String>,
    pub logic: logic::Rules,
    pub selection: Selection,
}
fn safe_path(p: &str) -> Result<()> {
    if p.is_empty()
        || p.len() > 240
        || p.contains(['\\', ':', '\0'])
        || p.split('/')
            .any(|s| s.is_empty() || s == "." || s == ".." || s.ends_with([' ', '.']))
    {
        return Err(format!("Invalid relative path {p:?}").into());
    }
    Ok(())
}
fn original<'a>(t: &'a Title, p: &str) -> Result<&'a [u8]> {
    safe_path(p)?;
    let file = t.romfs.as_ref().ok_or("No RomFS")?.lookup(p)?;
    t.read_romfs(&file, 0, file.data_size as usize)
        .ok_or_else(|| format!("Missing RomFS file: {p}").into())
}
fn local(root: &Path, path: &str) -> Result<Vec<u8>> {
    safe_path(path)?;
    let file = root.join(path).canonicalize()?;
    if !file.starts_with(root) || !file.is_file() {
        return Err(format!("Invalid package file {path:?}").into());
    }
    Ok(fs::read(file)?)
}
fn claim(owners: &mut BTreeMap<String, String>, key: String, m: &Manifest) -> Result<()> {
    if let Some(prev) = owners.insert(key.clone(), m.id.clone()) {
        if prev.starts_with('@')
            || !m.overrides.contains(&prev)
            || matches!(
                key.as_str(),
                "battle_reward" | "battle_experience" | "skill_cost"
            )
            || prev == m.id
        {
            return Err(format!("Conflicting edits to {key} by {prev} and {}", m.id).into());
        }
    }
    Ok(())
}

impl Active {
    pub fn root(&self) -> Option<PathBuf> {
        self.temp.as_ref().map(|v| v.path().to_path_buf())
    }
    pub fn load(options: &Options) -> Result<Self> {
        match Self::load_inner(options, None) {
            Err(err)
                if !options.safe_mode
                    && !options.verify
                    && !options.headless
                    && automatic_recovery(options)
                    && options.replay.is_none()
                    && !options.console =>
            {
                log::error!("Mod profile could not load: {err}");
                // Drop all artifacts and isolate loose overrides as in safe mode. The
                // desktop stops before the first tick to let the player decide.

                let default = options.data.join("profile.toml");
                let path = options.profile.as_ref().unwrap_or(&default);
                Ok(Self {
                    temp: Some(tempfile::Builder::new().prefix("dagda-").tempdir()?),
                    selection: Selection::recover(&options.data, path, err.to_string()),
                    ..Self::default()
                })
            }
            other => other,
        }
    }
    fn load_inner(options: &Options, trial: Option<&Selection>) -> Result<Self> {
        let mut font_installed = false;
        let mut matched_locale = built_in_locale(&options.prefs.text_locale);
        let mut language_files = 0usize;
        let mut language_size = 0u64;
        let mut result = Self::default();
        let default = options.data.join("profile.toml");
        let path = options.profile.as_ref().unwrap_or(&default);
        let localized = localized(&options.prefs);
        let installed = if !options.safe_mode && options.profile.is_none() && use_installed(options)
        {
            install::Catalog::read(&options.data)?
        } else {
            install::Catalog::default()
        };
        if !localized
            && matched_locale
            && installed.packages.is_empty()
            && !options.safe_mode
            && trial.is_none()
            && options.profile.is_none()
            && !path.exists()
        {
            return Ok(result);
        }
        let temp = tempfile::Builder::new().prefix("dagda-").tempdir()?;
        let files = zakuro_core::mods::dir(temp.path(), TITLE).join("romfs");
        result.temp = Some(temp);
        if options.safe_mode {
            println!("Ignoring all content overrides");
            return Ok(result);
        }
        let built_in = options.profile.is_none() && !path.exists();
        let profile = if built_in {
            "packages = []".to_owned()
        } else {
            fs::read_to_string(path).map_err(|e| format!("Cannot read {} ({e})", path.display()))?
        };
        let mut plan: Profile = toml::from_str(&profile)?;
        if let Some(rules) = plan.textures.take() {
            rules.validate()?;
            result.textures = Some(rules);
        }
        // A staged profile changes the loader's content root. Continue to
        // read the player's texture folder alongside launcher mods and FINAL.
        if options.profile.is_none() {
            result.textures.get_or_insert_with(Default::default);
        }
        if !built_in || !installed.packages.is_empty() {
            result.selection = Selection::read(&options.data, path, &plan.packages, &installed)?;
            for pkg in &installed.packages {
                if plan.packages.contains(&pkg.id) {
                    return Err(format!("{} is also in profile.toml", pkg.id).into());
                }
                plan.packages.push(pkg.id.clone());
            }
        }
        if let Some(proposed) = trial {
            proposed.check(&result.selection)?;
        }
        trial.unwrap_or(&result.selection).filter(&mut plan);
        let root = if built_in {
            options.data.clone()
        } else {
            path.canonicalize()?
                .parent()
                .ok_or("Invalid profile path")?
                .to_owned()
        };
        let title = Title::load(&options.game)?;
        let mut digest = Sha256::new();
        let mut active = BTreeSet::new();
        let mut owners = BTreeMap::new();
        let mut content = BTreeMap::<String, Vec<u8>>::new();
        let mut members = BTreeMap::new();
        let mut patches = code::Patches::default();
        let mut original_code = None;
        let mut translated = BTreeSet::new();
        digest.update(CODE_SHA);
        digest.update(recomp_abi::ABI.to_le_bytes());
        digest.update(profile.as_bytes());
        digest.update(options.prefs.text_locale.as_bytes());
        if localized {
            let mut names = None;
            result.donor = mount_language(
                options,
                trial.is_none(),
                &title,
                &mut owners,
                &mut digest,
                &mut content,
                &mut names,
            )?;
            if let Some((base, patch)) = names {
                patches.add("@ja", &patch, base.len())?;
                digest.update(Sha256::digest(&patch));
                original_code = Some(base);
                owners.insert("code/name_tables".into(), "@ja".into());
            }
        }
        for id in &plan.packages {
            install::identifier(id)?;
            let (base, dir) = match installed.directory(&options.data, id) {
                Some(dir) => (options.data.join("mods/packages").canonicalize()?, dir),
                None => (root.clone(), root.join(id)),
            };
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                return Err(
                    format!("Cannot open package {id} (expected a local directory)").into(),
                );
            }
            let dir = dir.canonicalize()?;
            if !dir.starts_with(&base) || active.contains(id) {
                return Err(format!("Invalid or repeated package {id}").into());
            }
            let manifest = local(&dir, "mod.toml").map_err(|e| format!("{id}/mod.toml ({e})"))?;
            let m: Manifest = toml::from_str(std::str::from_utf8(&manifest)?)
                .map_err(|e| format!("{id}/mod.toml ({e})"))?;
            if m.api != 1 || m.id != *id || m.version.trim().is_empty() || m.code_sha256 != CODE_SHA
            {
                return Err(format!("Incompatible manifest for {id}").into());
            }
            if m.language
                .as_ref()
                .is_some_and(|s| s.locale != options.prefs.text_locale)
            {
                continue;
            }
            for dep in &m.requires {
                if !active.contains(dep) {
                    return Err(format!("{id} requires {dep} earlier in load order").into());
                }
            }
            for dep in &m.conflicts {
                if plan.packages.contains(dep) {
                    return Err(format!("{id} conflicts with {dep}").into());
                }
            }
            // Whole files, archive members, scripts and patches can change
            // progression. Table mirrors validate layout only, not values.
            result.modified |= !m.files.is_empty()
                || !m.archive.is_empty()
                || m.battle_reward.is_some()
                || m.battle_experience.is_some()
                || m.skill_cost.is_some()
                || m.code_patch.is_some();
            digest.update(Sha256::digest(&manifest));
            if let Some(spec) = &m.language {
                matched_locale = true;
                for (target, source) in language::collect(&dir, spec)? {
                    let name = target.to_ascii_lowercase();
                    if translated.contains(&name) {
                        return Err(format!("Translation conflict at {target}").into());
                    }
                    claim(&mut owners, format!("romfs/{name}"), &m)?;
                    let bytes = local(&dir, &source)?;
                    language_files += 1;
                    language_size += bytes.len() as u64;
                    if language_files > 32768 || language_size > 512 << 20 || bytes.len() > 32 << 20
                    {
                        return Err("Language package exceeds the launch budget".into());
                    }
                    language::validate(&target, original(&title, &target)?, &bytes)?;
                    result.modified |= name.ends_with(".tbb") || name.ends_with(".tbl");
                    content.insert(target, bytes);
                }
            }
            if let Some(spec) = &m.font {
                if font_installed {
                    return Err("Only one text alphabet per profile".into());
                }
                let codec = charset::Codec::new(&spec.alphabet)?;
                let bytes = local(&dir, &spec.file)?;
                let font = ab_glyph::FontArc::try_from_vec(bytes)
                    .map_err(|_| "Cannot decode package font")?;
                for font_name in FONTS {
                    let path = format!("font/{font_name}.bcfnt");
                    claim(
                        &mut owners,
                        format!("romfs/{}", path.to_ascii_lowercase()),
                        &m,
                    )?;
                    content.insert(
                        path.clone(),
                        codec.rasterize(&font, original(&title, &path)?)?,
                    );
                }
                result.codec = codec;
                result.typeface = Some(font);
                font_installed = true;
            }
            for (key, text) in &m.ui {
                claim(&mut owners, format!("ui/{key}"), &m)?;
                result.ui.insert(key.clone(), text.clone());
            }
            for (target, path) in &m.files {
                safe_path(target)?;
                let name = target.to_ascii_lowercase();
                if translated.contains(&name) {
                    return Err(format!("Whole file and translation collide on {target}").into());
                }
                claim(&mut owners, format!("romfs/{name}"), &m)?;
                let bytes = local(&dir, path)?;
                if name.ends_with(".bam") {
                    model::validate_file(original(&title, target)?, &bytes)?;
                }
                content.insert(target.clone(), bytes);
            }
            for (target, path) in &m.models {
                claim(
                    &mut owners,
                    format!("romfs/{}", target.to_ascii_lowercase()),
                    &m,
                )?;
                let bytes = original(&title, path)?;
                model::validate(original(&title, target)?, bytes)?;
                content.insert(target.clone(), bytes.to_vec());
            }
            for (target, path) in &m.archive {
                safe_path(target)?;
                let name = target.to_ascii_uppercase();
                claim(&mut owners, format!("archive/{name}"), &m)?;
                members.insert(name, local(&dir, path)?);
            }
            for edit in &m.messages {
                let name = edit.file.to_ascii_lowercase();
                if owners.contains_key(&format!("romfs/{name}")) {
                    return Err(format!("Whole file and translation collide on {name}").into());
                }
                translated.insert(name.clone());
                claim(&mut owners, format!("msg/{name}/{}", edit.id), &m)?;
                let src = match content.get(&edit.file) {
                    Some(v) => v,
                    None => original(&title, &edit.file)?,
                };
                let patched = message::patch(&result.codec, src, edit.id, &edit.from, &edit.to)?;
                content.insert(edit.file.clone(), patched);
            }
            if let Some(path) = &m.code_patch {
                let bytes = local(&dir, path)?;
                if original_code.is_none() {
                    original_code = Some(title.code()?)
                }
                patches.add_file(id, &bytes, original_code.as_ref().unwrap())?;
                digest.update(Sha256::digest(&bytes));
            }
            for (name, path, slot) in [
                ("battle_reward", &m.battle_reward, &mut result.logic.payout),
                (
                    "battle_experience",
                    &m.battle_experience,
                    &mut result.logic.experience,
                ),
                ("skill_cost", &m.skill_cost, &mut result.logic.cost),
            ] {
                if let Some(path) = path {
                    claim(&mut owners, name.into(), &m)?;
                    let script = local(&dir, path)?;
                    digest.update(Sha256::digest(&script));
                    *slot = Some(logic::Rule::new(std::str::from_utf8(&script)?)?);
                }
            }
            println!("package={} version={}", m.id, m.version);
            active.insert(id.clone());
        }
        if !matched_locale && translated.is_empty() && !(font_installed && font_only_locale()) {
            return Err("Install a matching text package or select English.".into());
        }
        if let Some(patch) = patches.finish() {
            let base = original_code.as_ref().unwrap();
            let changed = zakuro_fs::patch::ips(&patch, base)?;
            if changed.len() != base.len() || changed == *base {
                return Err("Code patch does not make a fixed-size edit".into());
            }
            let dir = files.parent().unwrap();
            fs::create_dir_all(dir)?;
            fs::write(dir.join("code.ips"), patch)?;
            println!("patched_code_sha256={:x}", Sha256::digest(&changed));
        }
        if !members.is_empty() {
            if !ARCHIVE {
                return Err("This title has no SDDS4G archive. Use [files] instead.".into());
            }
            if content.keys().any(|x| {
                x.eq_ignore_ascii_case("SDDS4G.HPB") || x.eq_ignore_ascii_case("SDDS4G.HPI")
            }) {
                return Err("Archive and full-file SDDS4G edits conflict".into());
            }
            let (index, append) = archive::build(&title, members)?;
            let tails = files.with_file_name("romfs_append");
            fs::create_dir_all(&tails)?;
            fs::write(tails.join("SDDS4G.HPB"), &append)?;
            digest.update(Sha256::digest(&append));
            content.insert("SDDS4G.HPI".to_string(), index);
        }
        let mut names = BTreeSet::new();
        for (path, data) in content {
            if !names.insert(path.to_ascii_lowercase()) {
                return Err(format!("Path case collision: {path}").into());
            }
            let target = files.join(&path);
            fs::create_dir_all(target.parent().ok_or("Invalid output path")?)?;
            fs::write(target, &data)?;
            digest.update(path.as_bytes());
            digest.update(Sha256::digest(&data));
        }
        let hash = format!("{:x}", digest.finalize());
        println!("mod_profile={hash}");
        if !options.verify && trial.is_none() {
            fs::create_dir_all(&options.data)?;
            let receipt = serde_json::json!({
                "sha256":hash,
                "packages":plan.packages.iter().filter(|id|active.contains(*id)).collect::<Vec<_>>(),
                "owners":owners,
                "language":{
                    "voice":voice(&options.prefs),
                    "movies":options.prefs.movie_policy,
                    "text":options.prefs.text_locale,
                    "ui":options.prefs.ui_locale,
                    "mirror_files":language_files,
                    "mirror_bytes":language_size,
                    "converted":owners.values().filter(|v|*v=="@ja").count(),
                    "donor_files":result.donor.as_ref().map_or(0,|d|d.files.len())
                }
            });
            let out = tempfile::NamedTempFile::new_in(&options.data)?;
            serde_json::to_writer_pretty(out.as_file(), &receipt)?;
            out.as_file().sync_all()?;
            out.persist(options.data.join("loaded-mods.json"))?;
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texture_profile_is_independent_of_packages() {
        let legacy: Profile = toml::from_str("packages = []").unwrap();
        assert!(legacy.textures.is_none());
        let profile: Profile = toml::from_str(
            r#"
            [textures]
            exclude = ["Backgrounds", "Font"]
            prewarm = true
        "#,
        )
        .unwrap();
        assert!(profile.packages.is_empty());
        let rules = profile.textures.unwrap();
        assert_eq!(rules.exclude, ["Backgrounds", "Font"]);
        assert!(rules.prewarm && rules.validate().is_ok());
        assert!(toml::from_str::<Profile>("[textures]\nexcludee=[]").is_err());
    }

    #[test]
    fn portable_relative_paths() {
        for path in ["/etc/w", "../etc", "a/../b", "a//b", "C:/x", "a\\b", "b/."] {
            assert!(safe_path(path).is_err());
        }
        assert!(safe_path("player/model.bam").is_ok());
    }
}
