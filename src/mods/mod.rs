//! One immutable, per-launch content tree. User saves and installed packages
//! stay outside this tree and are never renamed or overlaid by profiles.
mod donor;
mod movies;
mod japanese;

pub fn verify_base_resources(path: &Path) -> Result<()> {
    donor::verify_resources(&Title::load(path)?, 0)
}
pub fn verify_donor(path: &Path) -> Result<()> {
    donor::verify(path)
}
mod names;
pub mod textures;
use crate::engine::{CODE_SHA, TITLE};
const FONTS: &[&str] = &[
    "TsukuMin_9_9",
    "TsukuMin_12_12",
    "TsukuMin_14_14",
    "TsukuMin_16_16",
];
const TITLE_NAME: &str = "Dagda USA v2";
const ARCHIVE: bool = true;
// The two console layouts share a text set. Keep USA v2 code, scripted
// events, the packed game archive and any separately installed DLC.
const TRANSLATIONS: &[install::Translation] = &[install::Translation {
    id: "smt-iva-ru",
    version: "1.0",
    locale: "ru",
    archive: "3c81b2cc631545a7d941713a178d7090d98f04359149f2f0c29dc2422860162d",
    mirror: Some((
        "NINTENDO 3DS/luma/titles/000400000019A200/romfs/",
        971450725,
    )),
    code: CODE_SHA,
    movie_tree: Some("d88e54ed5c27be94cd6ccfe473b05751f2d7011dceafcd4d8503ae511eba77d5"),
    resources: "9aacc077e4eea237f7d5ce8edb5798930a5abc7ff156c8ac4167c7519b05eb23",
}];

#[test]
fn russian_mirror_never_installs_a_guest_executable() -> Result<()> {
    let t = &TRANSLATIONS[0];
    let manifest: Manifest = toml::from_str(&t.manifest())?;
    install::check_manifest(&manifest)?;
    assert!(manifest.code_patch.is_none());
    let fresh = t.movie_tree.unwrap();
    assert_eq!(
        install::installed_translation(t.archive).unwrap().1,
        t.resources
    );
    assert_eq!(install::installed_translation(fresh).unwrap().1, fresh);
    assert!(install::translation(fresh).is_none());
    assert_eq!(manifest.language.unwrap().locale, "ru");
    assert!(install::permitted_size(971450725));
    assert!(!install::permitted_size(971450726));
    assert!(install::translation(&"0".repeat(64)).is_none());
    Ok(())
}
// GameBanana WIP 89786. Every replacement is byte-identical to one of
// three USA models. Keep the four pl04_210 CGFX resources in their
// original format instead of replacing them with incompatible BCH data.
fn normalize_archive(
    file: &mut fs::File,
    progress: &dyn Fn(u8) -> bool,
) -> Result<Option<fs::File>> {
    use std::io::{Read, Seek, Write};
    const SIZE: u64 = 148919;
    const SHA: &str = "c6c09569e7cbf6c34e87faa29433d28c86b15c1f5e0e879fb431ab59394f8adc";
    let mut signature = [0; 6];
    file.rewind()?;
    if file.metadata()?.len() < 6 {
        return Ok(None);
    }
    file.read_exact(&mut signature)?;
    file.rewind()?;
    if signature != *b"7z\xbc\xaf\x27\x1c" {
        return Ok(None);
    }
    if file.metadata()?.len() != SIZE
        || mido::mods::browser::read_archive(file, SIZE, std::io::sink(), progress)? != SHA
    {
        return Err("Unsupported 7z. Choose the original Default Godslayer Appearance archive (000400000019a200_753a0.7z).".into());
    }
    let mut manifest = format!(
        "api = 1\nid = 'default-godslayer'\nversion = '1.0'\ncode_sha256 = '{CODE_SHA}'\n[models]\n"
    );
    for line in include_str!("../../profiles/godslayer.models").lines() {
        let mut parts = line.split_whitespace();
        let stem = parts.next().unwrap();
        for part in parts {
            let source = &part[..2];
            manifest.push_str(&format!(
                "'player/{stem}{part}.bam' = 'player/pl08_000{source}0.bam'\n"
            ));
        }
    }
    let mut out = zip::ZipWriter::new(tempfile::tempfile()?);
    out.start_file(
        "mod.toml",
        zip::write::SimpleFileOptions::default()
            .last_modified_time(zip::DateTime::default())
            .compression_method(zip::CompressionMethod::Stored),
    )?;
    out.write_all(manifest.as_bytes())?;
    Ok(Some(out.finish()?))
}
fn check_code_options(_: &Options, _: &str) -> Result<()> {
    Ok(())
}
fn extended_patch(_: &[u8], _: &[u8]) -> Result<Option<Vec<u8>>> {
    Ok(None)
}
const EXTRA_EXTENSIONS: &[&str] = &["7z"];
pub type Extra = ();
fn inspect_extra(_: &Path, _: &Path, _: fs::File, _: &dyn Fn(u8) -> bool) -> Result<Option<Extra>> {
    Ok(None)
}
fn use_installed(o: &Options) -> bool {
    !o.console
}
fn font_only_locale() -> bool {
    true
}
fn automatic_recovery(o: &Options) -> bool {
    o.frames.is_none()
}
fn built_in_locale(text: &str) -> bool {
    matches!(text, "en" | "ja")
}
fn voice(p: &crate::preferences::Preferences) -> &str {
    &p.voice_locale
}
mod hooks {
    pub const SETTLEMENT_COUNTER: Option<usize> = Some(3);
    pub const RESULT_TOTAL: Option<u32> = None;
    pub const REWARD_PC: u32 = 0x4a0ef8;
    pub const BATTLE_RETURN: u32 = 0x20593c;
    pub const XP_PC: u32 = 0x4c3db4;
    pub const COST_PC: u32 = 0x4bcbb4;
    pub const HERO_COST_PC: u32 = 0x3df57c;
    pub const COST_REGISTER: usize = 1;
    pub const BATTLE: u32 = 0x573920;
    pub const XP_OFFSET: u32 = 0x1e4;
}
include!("../../engine/adapters/framework.rs");
pub(crate) use message::directory as message_directory;

#[test]
fn source_examples_match_installed_scripts() -> Result<()> {
    let data = tempfile::tempdir()?;
    install(data.path(), None, &["training".into(), "payout".into()])?;
    let catalog = install::Catalog::read(data.path())?;
    for name in ["training", "payout"] {
        let dir = catalog.directory(data.path(), name).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join(".mido-install"))?,
            dir.file_name().unwrap().to_string_lossy()
        );
        let source = Path::new("examples/mods").join(name);
        let files = fs::read_dir(&source)?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(fs::read_dir(&dir)?.count(), files.len() + 1);
        for file in files {
            let copy = dir.join(file.file_name());
            assert_eq!(fs::read(file.path())?, fs::read(&copy)?, "{copy:?}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod recovery {
    use super::*;
    #[test]
    fn recovery_needs_explicit_consent_to_start_unmodified() -> Result<()> {
        use crate::preferences::{Direction::*, Menu, Page, Restart};
        let dir = tempfile::tempdir()?;
        let profile = dir.path().join("profile.toml");
        let mut m = Menu::new(Default::default(), dir.path().to_owned());
        fs::write(&profile, r#"packages = ["missing", "working"]"#)?;
        m.install_mods(Selection::recover(
            dir.path(),
            &profile,
            "Missing package".into(),
        ));
        assert!(m.open);
        assert_eq!(m.page, Page::ModFailure);
        assert!(!m.action(Accept));
        assert_eq!(m.page, Page::Mods);
        m.action(Down);
        m.action(Accept);
        assert!(m.mods.changed());
        m.toggle();
        assert!(m.open && !m.mods.changed());
        assert_eq!(m.page, Page::ModFailure);
        m.action(Back);
        assert!(m.open);
        m.action(Down);
        m.action(Accept);
        assert!(!m.open);
        assert_eq!(m.mods.summary(), crate::i18n::SKIPPED);
        assert!(!dir.path().join("mod-profiles").exists());
        fs::write(&profile, "packages = [")?;
        m.install_mods(Selection::recover(dir.path(), &profile, "Bad TOML".into()));
        assert!(!m.mods.editable());
        assert!(m.action(Accept));
        assert_eq!(m.restart, Some(Restart::Game));
        Ok(())
    }
}

use donor::enabled as localized;
fn mount_language(
    o: &Options,
    live: bool,
    title: &Title,
    owners: &mut BTreeMap<String, String>,
    digest: &mut Sha256,
    content: &mut BTreeMap<String, Vec<u8>>,
    names: &mut Option<(Vec<u8>, Vec<u8>)>,
) -> Result<Option<std::sync::Arc<zakuro_fs::layered::Donor>>> {
    Ok(Some(std::sync::Arc::new(donor::mount(
        &o.prefs,
        (!o.verify && live).then_some(o.data.as_path()),
        title,
        owners,
        digest,
        content,
        names,
    )?)))
}

fn example_manifest(name: &str) -> Result<&'static str> {
    Ok(match name {
        "payout" => include_str!("../../examples/mods/payout/mod.toml"),
        "training" => include_str!("../../examples/mods/training/mod.toml"),
        "wardrobe" => include_str!("../../examples/mods/wardrobe/mod.toml"),
        _ => return Err("Unknown built-in mod".into()),
    })
}

#[test]
#[ignore = "Requires the original SMT4A_RU_EN_Audio_MOD.zip in DAGDA_TEST_RU_ZIP"]
fn russian_install_reinstall_and_remove() -> Result<()> {
    let zip = PathBuf::from(std::env::var_os("DAGDA_TEST_RU_ZIP").ok_or("Missing translation")?);
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    for _ in 0..2 {
        install::install(dir, Some(&zip), &[])?;
        let catalog = install::Catalog::read(dir)?;
        assert_eq!(catalog.packages.len(), 1);
        let package = catalog
            .directory(dir, "smt-iva-ru")
            .ok_or("missing package")?;
        let films = package.join("romfs/moflex");
        assert_eq!(fs::read_dir(films)?.count(), 22);
        assert!(!package.join("code.bin").exists());
    }
    let mut batch = Batch::new(dir);
    let mut edit = install::Update::begin(dir, &mut batch)?;
    let installed = edit.next.directory(dir, "smt-iva-ru").unwrap();
    edit.next.packages.retain(|p| p.id != "smt-iva-ru");
    edit.publish(None, None)?;
    batch.finish()?;
    assert!(install::Catalog::read(dir)?.packages.is_empty());
    assert!(!installed.exists());
    Ok(())
}

#[test]
#[ignore = "Requires DAGDA_TEST_RU_ZIP and DAGDA_TEST_GAME"]
fn russian_picker_applies_the_verified_movie_generation() -> Result<()> {
    let archive = PathBuf::from(std::env::var("DAGDA_TEST_RU_ZIP")?);
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let options = crate::Options {
        data: data.to_owned(),
        game: std::env::var("DAGDA_TEST_GAME")?.into(),
        verify: true,
        ..Default::default()
    };
    for _ in 0..2 {
        let picker = reviewed_zip(data, &archive, "smt-iva-ru")?;
        picker.apply(&options)?.finish()?;
        let catalog = install::Catalog::read(data)?;
        let package = catalog.directory(data, "smt-iva-ru").unwrap();
        assert_eq!(fs::read_dir(package.join("romfs/moflex"))?.count(), 22);
    }
    Ok(())
}

#[cfg(test)]
fn reviewed_zip(data: &Path, archive: &Path, id: &str) -> Result<Selection> {
    let mut picker = Selection::reload(data, &data.join("profile.toml"))?;
    picker.import_file(data, archive.to_owned())?;
    let start = std::time::Instant::now();
    while !picker.review().is_some_and(|(name, _)| name == id) {
        if let Some(result) = picker.poll_file() {
            result?;
        }
        assert!(start.elapsed().as_secs() < 120);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    picker.command(data, 1, false, true)?;
    Ok(picker)
}

#[test]
fn changed_zip_with_same_id_and_version_is_rejected() -> Result<()> {
    use std::io::{Seek, Write};
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let archive = data.join("wardrobe.zip");
    let mut file = bundled::bundled("wardrobe")?;
    file.rewind()?;
    std::io::copy(&mut file, &mut fs::File::create(&archive)?)?;
    let picker = reviewed_zip(data, &archive, "wardrobe")?;
    // A ZIP comment changes the source digest while keeping the manifest intact.
    let mut zip = fs::OpenOptions::new().write(true).open(&archive)?;
    zip.seek(std::io::SeekFrom::End(-2))?;
    zip.write_all(b"\x01\x00!")?;
    drop(zip);
    let options = crate::Options {
        data: data.to_owned(),
        ..Default::default()
    };
    let error = picker
        .apply(&options)
        .err()
        .expect("changed ZIP was accepted");
    assert!(
        error.to_string().contains("changed after selection"),
        "{error}"
    );
    assert!(install::Catalog::read(data)?.packages.is_empty());
    Ok(())
}

#[test]
#[ignore = "Requires the original Godslayer archive and USA game"]
fn godslayer_picker_reinstalls_the_same_models() -> Result<()> {
    let archive = PathBuf::from(std::env::var("DAGDA_TEST_GODSLAYER")?);
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let options = crate::Options {
        data: data.to_owned(),
        game: std::env::var("DAGDA_TEST_GAME")?.into(),
        verify: true,
        ..Default::default()
    };
    for _ in 0..2 {
        reviewed_zip(data, &archive, "default-godslayer")?
            .apply(&options)?
            .finish()?;
        let catalog = install::Catalog::read(data)?;
        assert_eq!(catalog.packages.len(), 1);
        let dir = catalog.directory(data, "default-godslayer").unwrap();
        let m: Manifest = toml::from_str(&fs::read_to_string(dir.join("mod.toml"))?)?;
        assert_eq!(m.models.len(), 315);
        assert!(m.models.keys().all(|k| !k.contains("pl04_210")));
    }
    let installed = fs::read(data.join("mods/installed.toml"))?;
    let copy = data.join("changed.7z");
    let mut bytes = fs::read(&archive)?;
    fs::write(&copy, &bytes)?;
    let picker = reviewed_zip(data, &copy, "default-godslayer")?;
    bytes[42] ^= 1;
    fs::write(&copy, bytes)?;
    assert!(picker.apply(&options).is_err());
    assert_eq!(fs::read(data.join("mods/installed.toml"))?, installed);
    Ok(())
}
