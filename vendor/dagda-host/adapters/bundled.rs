use super::*;
use std::io::Write;
// Install selected examples through the same validation and publication
// path as external packages. They contain only manifests and small scripts.
pub(super) fn bundled(name: &str) -> Result<fs::File> {
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};
    let mut out = ZipWriter::new(tempfile::tempfile()?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut add = |file: &str, text: &str| -> Result<()> {
        out.start_file(file, options)?;
        out.write_all(text.as_bytes())?;
        Ok(())
    };
    add("mod.toml", example_manifest(name)?)?;
    match name {
        "wardrobe" => (),
        "payout" => {
            add(
                "bonus.rhai",
                include_str!("../../../examples/mods/payout/bonus.rhai"),
            )?;
        }
        "training" => {
            add(
                "cost.rhai",
                include_str!("../../../examples/mods/training/cost.rhai"),
            )?;
            add(
                "xp.rhai",
                include_str!("../../../examples/mods/training/xp.rhai"),
            )?;
        }
        _ => return Err("Unknown built-in mod".into()),
    }
    Ok(out.finish()?)
}

#[cfg(test)]
mod tests {
    use super::super::install::Catalog;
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
        install(data, None, &["training".into()])?;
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
                zip.write_all(include_bytes!("../../../examples/mods/payout/mod.toml"))?;
            }
            drop(zip.finish()?);
            assert!(install(data, Some(&input), &[]).is_err(), "{bad}");
            assert_eq!(fs::read(&index)?, before);
            assert!(!data.join("mods/packages/bad").exists());
        }
        Ok(())
    }
}
