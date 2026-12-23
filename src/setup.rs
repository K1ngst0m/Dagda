//! RecompLauncher Easy Setup runs before settings exist. Keep setup separate
//! from game startup so a rejected input cannot open or migrate the save tree.
use crate::{default_data, engine, mods, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn check<T>(input: &str, result: Result<T>) -> Result<T> {
    result.map_err(|e| {
        let line = e.to_string().replace(['\r', '\n'], " ");
        println!("wrong-input {input} {line}");
        line.into()
    })
}

pub fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut data = default_data();
    let (mut game, mut donor, mut archive) = (None, None, None);
    let mut dlc_path = None;
    let mut extras = vec![];
    let mut textures = None;
    while let Some(arg) = args.next() {
        let text = arg.to_str().ok_or("Expected a UTF-8 option")?;
        if text == "--prepare" {
            continue;
        }
        let (key, value) = if let Some((k, v)) = text.split_once('=') {
            (k, PathBuf::from(v))
        } else {
            (
                text,
                PathBuf::from(args.next().ok_or("Missing setup path")?),
            )
        };
        if value.as_os_str().is_empty() {
            continue;
        }
        match key {
            "--dlc" => check("dlc", crate::dlc::select(&mut dlc_path, value))?,
            "--game" => game = Some(value),
            "--jp-donor" => donor = Some(value),
            "--add-example" => extras.push(value.to_string_lossy().into_owned()),
            "--install-textures" => textures = Some(value),
            "--install-mod" => archive = Some(value),
            "--data" => data = value,
            _ => return Err(format!("Unknown setup option {key}").into()),
        }
    }
    println!("progress 0.05 Checking USA v2 game");
    check("game", base(game.as_deref()))?;
    let dlc = dlc_path
        .map(|path| check("dlc", crate::dlc::check(&path, "en")))
        .transpose()?;
    if let Some(path) = &donor {
        println!("progress 0.45 Checking Japanese FINAL voices, cutscenes and text");
        check("jp-donor", mods::verify_donor(path))?;
    }
    let _lock = crate::saves::Session::lock(&data)?;
    let mut batch = mido::mods::transaction::Batch::default();
    if let Some(source) = textures {
        println!("progress 0.55 Checking HD texture pack");
        check(
            "textures",
            mods::textures::install_into(&data, &source, &mut batch),
        )?;
    }
    if archive.is_some() || !extras.is_empty() {
        println!("progress 0.85 Installing Dagda mod");
        let mut prefs = crate::preferences::Preferences::load(&data)?;
        if let Some(path) = &donor {
            prefs.jp_donor = Some(path.clone());
        }
        let options = crate::Options {
            prefs,
            game: game.ok_or("Missing game")?,
            data: data.clone(),
            verify: true,
            ..Default::default()
        };
        check(
            "mod",
            mods::install_into(
                &data,
                Some(&options),
                archive.as_deref(),
                &extras,
                &mut batch,
            ),
        )?;
    }
    fs::create_dir_all(zakuro_core::mods::textures(&data, engine::TITLE))?;
    let marker = tempfile::NamedTempFile::new_in(&data)?;
    serde_json::to_writer(
        marker.as_file(),
        &serde_json::json!({
            "version":env!("CARGO_PKG_VERSION"),
            "usa":engine::CODE_SHA,
            "dlc":dlc.map(|p|serde_json::json!({"version":p.version,"contents":p.count})),
            "japanese":donor.is_some().then_some(engine::JP.code)
        }),
    )?;
    marker.as_file().sync_all()?;
    batch.protect(&data.join("setup.json"))?;
    marker.persist(data.join("setup.json"))?;
    batch.finish();
    println!("progress 1 Ready");
    Ok(())
}

fn base(path: Option<&Path>) -> Result<()> {
    let path = path.ok_or("Choose your decrypted USA v2 .3ds or .cci copy.")?;
    engine::verify(path).map_err(|e| {
        format!("{e} Choose a decrypted, unmodified USA v2 base game (.3ds or .cci).")
    })?;
    mods::verify_base_resources(path)
}
