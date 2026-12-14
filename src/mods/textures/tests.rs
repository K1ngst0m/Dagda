use super::*;
use std::io::Write;
use zip::{write::SimpleFileOptions, ZipWriter};

const DEMON: &str = "Demons/tex1_8x8_BB_0.png";
const FONT: &str = "UI & Misc/Font/tex1_8x8_CC_0.png";

fn png() -> Vec<u8> {
    let mut image = vec![];
    png::Encoder::new(&mut image, 1, 1)
        .write_header()
        .unwrap()
        .write_image_data(&[123])
        .unwrap();
    image
}

fn zip(path: &Path, files: &[(&str, &[u8])]) -> Result<()> {
    let mut archive = ZipWriter::new(fs::File::create(path)?);
    for &(name, bytes) in files {
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(bytes)?;
    }
    archive.finish()?;
    Ok(())
}

#[test]
fn numbered_archive_selection_mapping_and_reload() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("data");
    let one = tmp.path().join("Art-20261213T072713Z-1-001.zip");
    let two = tmp.path().join("Art-20261213T072713Z-1-002.zip");
    let image = png();
    zip(&two, &[(&format!("SMTIVAHD/{FONT}"), &image)])?;
    assert!(stage(&data, &two, |_| true).is_err());
    zip(
        &one,
        &[
            (&format!("SMTIVAHD/{DEMON}"), &image),
            ("SMTIVAHD/3D Models Textures/tex1_8x8_DD_0.png", &image),
            ("SMTIVAHD/Backgrounds/tex1_8x8_EE_0.png", &image),
            ("SMTIVAHD/UI & Misc/icon.png", &image),
            ("SMTIVAHD/pack.json", br#"{"textures":{"AA":"icon.png"}}"#),
            ("SMTIVAHD/unrelated.png", &image),
            ("SMTIVAHD/mod.toml", b"ignored"),
        ],
    )?;
    prepare(&data, &two)?;
    let first = Library::read(&data)?;
    let p = &first.packs[0];
    assert_eq!(p.name, "SMTIVAHD");
    assert_eq!(p.counts.len(), 5);
    assert_eq!(p.counts[&Category::Fonts], 1);
    assert_eq!(p.counts[&Category::Models], 1);
    assert_eq!(p.disabled, BTreeSet::from([Category::Backgrounds]));
    assert!(p.prewarm);
    assert_eq!(p.selected(), 4);
    assert_eq!(p.open(&data).unwrap().counts(), (4, 0));
    assert!(!root(&data)
        .join(&p.directory)
        .join("SMTIVAHD/mod.toml")
        .exists());
    let mut next = first.clone();
    next.packs[0]
        .disabled
        .extend([Category::Models, Category::Fonts]);
    next.packs[0].prewarm = false;
    next.commit(&data, &first, None)?;
    prepare(&data, &one)?;
    let loaded = Library::read(&data)?;
    assert!(loaded == next);
    assert_eq!(loaded.packs[0].open(&data).unwrap().counts().0, 2);
    let mut restored = loaded.packs[0].clone();
    restored.recommended();
    assert_eq!(&restored, p);
    assert!(first.commit(&data, &first, None).is_err());
    Ok(())
}

#[test]
fn folder_update_switch_and_remove_only_installed_copies() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("data");
    let source = tmp.path().join("Local");
    let other = tmp.path().join("Other");
    let loose = data.join("mods/000400000019A200/textures");
    for dir in [&source, &other, &loose] {
        fs::create_dir_all(dir.join("Demons"))?;
        fs::write(dir.join(DEMON), png())?;
    }
    prepare(&data, &source)?;
    let first = Library::read(&data)?;
    let old = root(&data).join(&first.packs[0].directory);
    let mut prefs = first.clone();
    prefs.packs[0].disabled.insert(Category::Demons);
    prefs.commit(&data, &first, None)?;
    fs::write(source.join("tex1_8x8_22_0.png"), png())?;
    prepare(&data, &source)?;
    assert!(!old.exists());
    prepare(&data, &other)?;
    let current = Library::read(&data)?;
    let p = &current.packs[0];
    assert_eq!(p.selected(), 1);
    assert_eq!(p.counts[&Category::Other], 1);
    assert!(!p.enabled && current.packs[1].enabled);
    assert!(stage(&data, &root(&data).join(&p.directory), |_| true).is_err());
    Library::default().commit(&data, &current, None)?;
    for dir in [&source, &other, &loose] {
        assert_eq!(fs::read(dir.join(DEMON))?, png());
    }
    assert_eq!(fs::read_dir(root(&data))?.count(), 1);
    Ok(())
}

#[test]
fn rejected_updates_leave_the_library_and_saves_alone() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("data");
    let path = tmp.path().join("pack.zip");
    let stale = data.join(".restore-old");
    fs::create_dir_all(&stale)?;
    let image = png();
    zip(&path, &[(DEMON, &image)])?;
    prepare(&data, &path)?;
    let current = Library::read(&data)?;
    assert!(stage(&data, &path, |_| false).is_err());
    let wrong = tmp.path().join("0004000000000001");
    fs::create_dir_all(&wrong)?;
    fs::write(wrong.join("tex1_8x8_CC_0.png"), &image)?;
    assert!(stage(&data, &wrong, |_| true).is_err());
    for bad in [
        vec![(DEMON, &image[..image.len() - 6])],
        vec![(DEMON, &image), ("pack.json", b"{")],
        vec![(DEMON, &image), ("demons/TEX1_8x8_BB_0.png", &image)],
        vec![("0004000000000001/tex1_8x8_2_0.png", &image)],
        vec![("../tex1_8x8_CC_0.png", &image)],
        vec![("random.png", &image)],
    ] {
        zip(&path, &bad)?;
        assert!(prepare(&data, &path).is_err());
        assert!(Library::read(&data)? == current);
        assert_eq!(fs::read_dir(root(&data))?.count(), 2);
    }
    assert!(stale.is_dir() && !data.join("user").exists());
    assert_eq!(current.packs[0].open(&data).unwrap().counts().0, 1);
    Ok(())
}

#[test]
fn categories_filter_before_hash_collisions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("data");
    let path = tmp.path().join("pack.zip");
    let image = png();
    zip(
        &path,
        &[(DEMON, &image), ("Backgrounds/tex1_8x8_BB_0.png", &image)],
    )?;
    prepare(&data, &path)?;
    let mut lib = Library::read(&data)?;
    let p = &mut lib.packs[0];
    assert_eq!(p.selected(), 2);
    assert_eq!(p.open(&data).unwrap().counts().0, 1);
    p.disabled.insert(Category::Backgrounds);
    assert_eq!(p.open(&data).unwrap().counts().0, 1);
    p.disabled.insert(Category::Demons);
    assert!(p.open(&data).is_none());
    Ok(())
}

#[test]
fn archives_with_a_shared_title_folder_keep_their_own_names() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path().join("profile");
    for name in ["One", "Two"] {
        let archive = tmp.path().join(format!("{name}.zip"));
        zip(&archive, &[(&format!("000400000019A200/{DEMON}"), &png())])?;
        prepare(&data, &archive)?;
    }
    let packs = Library::read(&data)?.packs;
    assert_eq!(
        packs.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["One", "Two"]
    );
    let wrong = tmp.path().join("0004000000000001/textures");
    fs::create_dir_all(&wrong)?;
    fs::write(wrong.join("tex1_8x8_CC_0.png"), png())?;
    assert!(prepare(&data, &wrong).is_err());
    Ok(())
}
