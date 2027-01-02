mod achievements;
mod actions;
mod battle;
mod camera;
mod camp;
mod controls;
mod data;
mod database;
mod desktop;
mod dialogue;
mod display;
mod dlc;
mod engine;
mod film;
mod fusion;
mod game;
#[path = "../engine/adapters/hid.rs"]
mod hid;
mod inventory;
mod journal;
mod look;
mod map;
mod mapper;
mod menu;
mod mods;
mod name;
mod pad;
mod preferences;
mod projection;
mod region;
mod results;
mod saves;
mod setup;
mod shop;
mod status;
mod ui;
mod whisper;

use mido::i18n;
#[cfg(debug_assertions)]
use mido::scene;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};
use zakuro_common::Screen;
use zakuro_core::{replay::Replay, FrameOutcome};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELP: &str = "dagda --game <USA v2 .3ds or .cci> [--data <directory>] [--resolution 1..4]
    [--aspect 5:3|16:9|21:9|16:10] [--no-interpolation] [--fullscreen] [--headless --frames N] [--console] [--trace] [--replay inputs.txt | --raw-replay inputs.txt] [--dump 100,200] [--clock milliseconds]
    --diagnose   Save a local support ZIP for this run. Use --logs to open the reports folder.
    --record NEW_FILE --data DIR    Record live guest input until exit or restart. Play with --raw-replay.
    [--dlc FILE | --no-dlc] [--jp-donor FILE] [--voice-locale en|ja] [--movie-policy auto|en|ja|ja-en]
    [--text-locale LOCALE] [--ui-locale en|ja|zh-Hans|ru]
    [--profile profile.toml | --safe-mode] [--manage-mods]
    --prepare --game FILE [--dlc FILE] [--jp-donor FILE] [--install-mod ZIP_OR_7Z] [--install-textures ZIP_OR_FOLDER]
    --backup | --list-backups | --restore <id>    Manage saves under --data
    --verify   Check title and code revision without opening saves";
#[derive(Default)]
struct Options {
    game: PathBuf,
    dlc: Option<dlc::Package>,
    dlc_error: Option<String>,
    remember_game: bool,
    data: PathBuf,
    resolution: u32,
    interpolate: bool,
    aspect: f32,
    console: bool,

    headless: bool,
    replay: Option<PathBuf>,
    record: Option<PathBuf>,
    raw_replay: bool,
    clock: Option<u64>,
    frames: Option<u64>,
    dump: BTreeSet<u64>,
    profile: Option<PathBuf>,
    safe_mode: bool,
    manage_mods: bool,
    verify: bool,
    trace: bool,
    prefs: preferences::Preferences,
}
fn default_data() -> PathBuf {
    if let Some(data) = mido::profile::launcher() {
        return data;
    }
    let root = mido::profile::data_root();
    data_under(root.as_deref().unwrap_or(Path::new(".")))
}

fn data_under(root: &Path) -> PathBuf {
    let current = root.join("dagda");
    let legacy = root.join("smt4a");
    if matches!(current.try_exists(), Ok(false))
        && (legacy.join("user").is_dir() || legacy.join("settings.toml").is_file())
    {
        log::warn!("Using existing SMT4A data in {}", legacy.display());
        return legacy;
    }
    current
}

#[cfg(any(test, debug_assertions))]
fn developer_env(key: &str) -> Option<std::ffi::OsString> {
    env::var_os(format!("DAGDA_{key}")).or_else(|| env::var_os(format!("SMT4A_{key}")))
}

impl Options {
    fn parse() -> Result<Self> {
        let mut dlc_path = None;
        let mut no_dlc = false;
        let mut donor = None;
        let mut languages = std::collections::BTreeMap::new();
        let mut manage = None;
        let mut game = None;
        let mut data = None;
        let mut resolution = None;
        let mut interpolate = true;
        let mut aspect = None;
        let mut console = false;
        let mut fullscreen = false;
        let mut headless = false;
        let mut profile = None;
        let mut safe_mode = false;
        let mut manage_mods = false;
        let mut verify = false;
        let mut trace = false;
        let mut clock = None;
        let mut frames = None;
        ::mido::support::stage("load game and content");
        let mut replay = None;
        let mut record = None;
        let mut raw_replay = false;
        let mut dump = BTreeSet::new();
        let mut args = ::mido::support::diagnostics::arguments();
        while let Some(arg) = args.next() {
            let name = arg.to_string_lossy();
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("Missing value for {name}"))
            };
            match name.as_ref() {
                "--help" | "-h" => {
                    println!("{HELP}");
                    std::process::exit(0)
                }
                "--backup" | "--list-backups" => manage = Some(name.into_owned()),
                "--restore" => manage = Some(value()?.to_string_lossy().to_string()),
                "--jp-donor" => donor = Some(PathBuf::from(value()?)),
                s if s.starts_with("--jp-donor=") => donor = Some(PathBuf::from(&s[11..])),
                "--voice-locale" | "--movie-policy" | "--text-locale" | "--ui-locale" => {
                    languages.insert(
                        name.to_string(),
                        value()?.into_string().map_err(|_| "Invalid locale")?,
                    );
                }
                "--no-dlc" => no_dlc = true,
                "--dlc" => dlc::select(&mut dlc_path, PathBuf::from(value()?))?,
                s if s.starts_with("--dlc=") => dlc::select(&mut dlc_path, PathBuf::from(&s[6..]))?,
                "--game" => game = Some(PathBuf::from(value()?)),
                "--data" => data = Some(PathBuf::from(value()?)),
                "--fullscreen" => fullscreen = true,
                "--console" => console = true,
                "--headless" => headless = true,
                "--no-interpolation" => interpolate = false,
                "--aspect" => {
                    let name = value()?.to_string_lossy().into_owned();
                    preferences::parse_ratio(&name)
                        .ok_or("Use --aspect 5:3, 16:9, 21:9 or 16:10")?;
                    aspect = Some(name);
                }
                "--trace" => trace = true,
                "--profile" => profile = Some(PathBuf::from(value()?)),
                "--manage-mods" => manage_mods = true,
                "--safe-mode" => safe_mode = true,
                "--verify" => verify = true,
                "--frames" => frames = Some(value()?.to_string_lossy().parse()?),
                "--resolution" => resolution = Some(value()?.to_string_lossy().parse()?),
                "--record" => hid::select(&mut record, value()?.into())?,
                "--replay" | "--raw-replay" => {
                    if replay.is_some() {
                        return Err("Specify one input recording".into());
                    }
                    raw_replay = arg == "--raw-replay";
                    replay = Some(PathBuf::from(value()?));
                }
                "--clock" => clock = Some(value()?.to_string_lossy().parse()?),
                "--dump" => {
                    for token in value()?.to_string_lossy().split(',') {
                        dump.insert(token.parse()?);
                    }
                }
                _ if !name.starts_with('-') && game.is_none() => game = Some(arg.into()),
                _ => return Err(format!("Unknown option {name}\n{HELP}").into()),
            }
        }
        hid::validate(
            record.as_deref(),
            data.is_some(),
            !(headless || console || verify || manage_mods || manage.is_some() || replay.is_some()),
        )?;
        if let Some(command) = manage {
            let data = data.unwrap_or_else(default_data);
            {
                let _session = saves::Session::acquire(&data)?;
                match command.as_str() {
                    "--backup" => {
                        println!("{}", saves::backup(&data)?.ok_or("No saves available")?)
                    }
                    "--list-backups" => {
                        for id in saves::list(&data)? {
                            println!("{id}")
                        }
                    }
                    id => saves::restore(&data, id)?,
                }
            }
            std::process::exit(0)
        }
        let isolated = data.is_some();
        let data = data.unwrap_or_else(default_data);
        if !verify {
            saves::Session::recover_mods(&data)?;
        }
        let mut prefs = if console || safe_mode || verify {
            preferences::Preferences::default()
        } else {
            preferences::Preferences::load(&data)?
        };
        if !safe_mode {
            if let Some(p) = donor.filter(|p| !p.as_os_str().is_empty()) {
                prefs.jp_donor = Some(std::path::absolute(p)?);
            }
            for (key, dest) in [
                ("--voice-locale", &mut prefs.voice_locale),
                ("--movie-policy", &mut prefs.movie_policy),
                ("--text-locale", &mut prefs.text_locale),
                ("--ui-locale", &mut prefs.ui_locale),
            ] {
                if let Some(v) = languages.remove(key) {
                    *dest = v;
                }
            }
            if !matches!(prefs.voice_locale.as_str(), "en" | "ja")
                || !matches!(prefs.movie_policy.as_str(), "ja" | "en" | "auto" | "ja-en")
            {
                return Err("Invalid voice or movie language".into());
            }
        }
        let mut remember_game = false;
        let game = if let Some(path) = game {
            engine::verify(&path).map_err(|err| {
                let catalog = i18n::Catalog::new(&prefs.ui_locale, Default::default());
                catalog
                    .get(&i18n::error_line(&err.to_string()))
                    .into_owned()
            })?;
            path
        } else if headless || verify || replay.is_some() || record.is_some() || console {
            return Err(HELP.into());
        } else if let Some(path) = (!safe_mode).then(|| preferences::recalled(&data)).flatten() {
            path
        } else {
            let Some(path) = preferences::select_game(&prefs.ui_locale)? else {
                std::process::exit(0)
            };
            engine::verify(&path).map_err(|err| {
                let catalog = i18n::Catalog::new(&prefs.ui_locale, Default::default());
                catalog
                    .get(&i18n::error_line(&err.to_string()))
                    .into_owned()
            })?;
            remember_game = !safe_mode;
            path
        };
        if let Some(name) = aspect {
            prefs.aspect = name;
        }
        interpolate &= prefs.interpolation;
        fullscreen |= prefs.fullscreen;
        prefs.fullscreen = fullscreen;
        if console {
            prefs.aspect = "5:3".into();
            interpolate = false;
        }
        let resolution = resolution.unwrap_or(if console { 1 } else { prefs.resolution });
        if !(1..=4).contains(&resolution) {
            return Err("Resolution must be 1 through 4".into());
        }
        // Show the actual launch settings, including CLI and Launcher
        // overrides. A restart should only change options the player edited.
        prefs.resolution = resolution;
        prefs.interpolation = interpolate;
        let aspect = prefs.ratio()?;
        if headless && frames.unwrap_or(0) == 0 {
            return Err("Use --frames N for a headless run".into());
        }
        if replay.is_some() && (!isolated || clock.is_some()) {
            return Err("Replay requires isolated --data and uses its recorded clock".into());
        }
        if no_dlc && dlc_path.is_some() {
            return Err("Use either --dlc or --no-dlc".into());
        }
        // Easy Setup owns its selection, including the absence of a selection.
        let mut dlc_error = None;
        let dlc = if let Some(path) = dlc_path {
            Some(dlc::check(&path, &prefs.ui_locale)?)
        } else if no_dlc
            || headless
            || console
            || safe_mode
            || verify
            || replay.is_some()
            || !content::local_session(true)
        {
            None
        } else {
            match content::fallback(&data, "dlc.toml", true, false, |p| {
                dlc::check(p, &prefs.ui_locale)
            }) {
                Ok(package) => package,
                Err(e) => {
                    let catalog = i18n::Catalog::new(&prefs.ui_locale, Default::default());
                    let message = format!("{e}\n{}", catalog.get(i18n::DLC_RECOVER));
                    sdl3::messagebox::show_simple_message_box(
                        sdl3::messagebox::MessageBoxFlag::WARNING,
                        "Dagda",
                        &message,
                        None,
                    )
                    .map_err(|_| message)?;
                    dlc_error = Some(e.to_string());
                    None
                }
            }
        };
        Ok(Self {
            game,
            dlc,
            dlc_error,
            remember_game,
            data,
            prefs,
            resolution,
            interpolate,
            aspect,
            console,

            headless,
            replay,
            record,
            raw_replay,
            clock,
            frames,
            dump,
            profile,
            safe_mode,
            manage_mods,
            verify,
            trace,
        })
    }
}

fn save_ppm(path: &Path, rgba: &[u8], w: u32, h: u32) -> Result<()> {
    use std::io::Write;
    let mut output = std::io::BufWriter::new(fs::File::create(path)?);
    write!(output, "P6\n{w} {h}\n255\n")?;
    for px in rgba.chunks_exact(4) {
        output.write_all(&px[..3])?
    }
    output.flush()?;
    Ok(())
}
#[path = "../engine/adapters/content.rs"]
mod content;

fn run() -> Result<()> {
    if env::args_os().any(|arg| arg == "--prepare") {
        return setup::run();
    }
    let options = Options::parse()?;
    run_with(options, |_, _, _, _| Ok(()))
}

fn run_with(
    mut options: Options,
    mut before_poll: impl FnMut(u64, &mut desktop::Desktop, &Options, &ui::Ui) -> Result<()>,
) -> Result<()> {
    let mut achievements = if options.record.is_none() {
        achievements::Session::start(&options)
    } else {
        None
    };
    let _session = (!options.verify)
        .then(|| saves::Session::acquire(&options.data))
        .transpose()?;
    loop {
        if std::mem::take(&mut options.remember_game) {
            if let Err(e) = preferences::remember(&options.data, &options.game) {
                log::warn!("Could not remember game file: {e}");
            }
        }
        let Some((restart, prefs)) = play(&mut options, &mut before_poll, &mut achievements)?
        else {
            // completed= is emitted before guest and GPU teardown.
            ::mido::support::stage("session released");
            eprintln!("session_released=true");
            return Ok(());
        };
        // All guest handles and textures have now been dropped. Keep the
        // profile lock across the restore and through the following boot.
        match restart {
            preferences::Restart::Restore(name) => saves::restore(&options.data, &name)?,
            preferences::Restart::Import(files) => files.install(&options.data)?,
            _ => (),
        }
        options.resolution = prefs.resolution;
        options.aspect = prefs.ratio()?;
        options.interpolate = prefs.interpolation;
        options.prefs = prefs;
        if options.record.take().is_some() {
            println!("Recording ended at restart");
        }
        println!("restarting");
    }
}

fn play(
    options: &mut Options,
    before_poll: &mut impl FnMut(u64, &mut desktop::Desktop, &Options, &ui::Ui) -> Result<()>,
    achievements: &mut Option<achievements::Session>,
) -> Result<Option<(preferences::Restart, preferences::Preferences)>> {
    let active = mods::Active::load(options)?;
    if options.verify {
        println!("Verified USA v2");
        if let Some(package) = &options.dlc {
            println!(
                "Verified USA DLC v{} ({} add-ons)",
                zakuro_fs::version_name(package.version),
                package.count
            );
        }
        return Ok(None);
    }
    if options.console && !options.headless {
        return Err("Console diagnostics require --headless".into());
    }
    if options.replay.is_none() && !options.headless {
        if let Some(id) = saves::backup(&options.data)? {
            println!("startup_backup={id}");
        }
    }
    let mut first = Some(active);
    mido::presenter::run_with_software(|renderer, startup| {
        let active = match first.take() {
            Some(active) => active,
            None => mods::Active::load(options)?,
        };
        let mut desktop = (!options.headless)
            .then(|| {
                desktop::Desktop::open_game(
                    &options.prefs,
                    &options.data,
                    options.frames.is_some(),
                    renderer,
                    options.interpolate,
                )
            })
            .transpose()?;
        startup.opened(desktop.as_ref().is_some_and(|d| d.shared.is_some()));
        play_session(
            options,
            before_poll,
            achievements,
            active,
            &mut desktop,
            renderer,
            startup,
        )
    })
}

fn play_session(
    options: &mut Options,
    before_poll: &mut impl FnMut(u64, &mut desktop::Desktop, &Options, &ui::Ui) -> Result<()>,
    achievements: &mut Option<achievements::Session>,
    mut active: mods::Active,
    desktop: &mut Option<desktop::Desktop>,
    renderer: mido::presenter::Renderer,
    startup: &mut mido::presenter::Startup,
) -> Result<Option<(preferences::Restart, preferences::Preferences)>> {
    let mut replay = options.replay.as_deref().map(Replay::open).transpose()?;
    let clock = hid::clock(replay.as_ref(), options.clock, options.record.is_some());
    let shared = desktop.as_ref().and_then(|d| d.shared.clone());
    active.selection.diagnose();
    let mut system = engine::boot(options, clock, &mut active, shared, renderer)?;
    use ::mido::support::diagnostics as diag;
    let p = &options.prefs;
    diag::display(
        &system.gpu,
        options.resolution,
        p.full_screen(),
        options.safe_mode,
        p.volume,
        p.mute,
    );
    diag::language("text", &p.text_locale);
    diag::language("ui", &p.ui_locale);
    diag::language("voice", &p.voice_locale);
    diag::facts(&[
        ("dlc_mounted", system.dlc.len() as u64),
        ("dlc_warning", options.dlc_error.is_some() as u64),
        ("filter", p.filter as u64),
        ("filter_layers", p.layers() as u64),
        ("ui_scale", p.ui_scale as u64),
        (
            "texture_pack",
            active.live_textures.mounted().is_some() as u64,
        ),
    ]);
    if let Some(d) = desktop.as_mut() {
        d.playback.renderer(system.gpu.draws_on_gpu());
    }
    if desktop.is_some() && !options.console {
        system.gpu.compose_transfers();
        let profile = include_str!("../profiles/usa.fragments");
        let layered = options.prefs.filtered();
        system.gpu.prewarm_fragments(profile, layered);
        system
            .gpu
            .prewarm_mesh(profile, layered, || display::mesh(system.title.as_ref()?));
    }
    if let Some(session) = achievements {
        session.boot(active.modified);
    }
    if !options.headless {
        println!(
            "display gpu={} actual_scale={} interpolation_enabled={} filter={:?}",
            system.gpu.draws_on_gpu(),
            system.gpu.scale(),
            system.gpu.interpolates(),
            options.prefs.filter
        );
    }
    println!("startup safe={} manage_mods={} fullscreen={} ui={} text={} voice={} movies={} layers={} gain={} sharpness={}",
        options.safe_mode,options.manage_mods,options.prefs.full_screen(),options.prefs.ui_locale, options.prefs.text_locale,options.prefs.voice_locale, options.prefs.movie_policy,options.prefs.layers(),options.prefs.filter_gain,options.prefs.sharpness);
    if let Some(host) = desktop.as_mut() {
        host.menu.isolated = options.safe_mode;
        host.menu.textures.live = std::mem::take(&mut active.live_textures);
        host.menu
            .install_mods(std::mem::take(&mut active.selection));
        if std::mem::take(&mut options.manage_mods)
            && !options.safe_mode
            && !host.menu.open
            && replay.is_none()
        {
            host.menu.toggle();
            host.menu.page = preferences::Page::Mods;
            host.menu.row = 0;
        }
    }
    let creator = desktop.as_ref().map(|d| d.canvas.texture_creator());
    let mut texture = desktop::Pictures::default();
    let mut overlay = None;
    let frames = options.frames.unwrap_or(u64::MAX);
    // Benchmark only bounded desktop replays. Never skip late pictures. Keep
    // measurement I/O outside each timed interval and preserve the recorded clock.
    let bench = desktop.is_some()
        && options.frames.is_some()
        && replay.is_some()
        && std::env::var("DAGDA_BENCHMARK").as_deref() == Ok("1");
    if let Some(host) = desktop.as_mut() {
        host.configure_pacing(bench);
    }
    let mut metrics = mido::metrics::Trace::open(
        &options.data,
        desktop.is_some() && replay.is_some() && options.frames.is_some(),
    )?;
    let mut timings = if bench {
        use std::io::Write;
        let mut file =
            std::io::BufWriter::new(fs::File::create(options.data.join("benchmark.tsv"))?);
        writeln!(file, "frame\tbetween\tmovie\tdump\tinput_ns\tguest_ns\tstate_ns\tui_ns\tdisplay_ns\tpresent_ns")?;
        Some(file)
    } else {
        None
    };
    let mut completed = 0;
    let mut between = 0u64;
    let smooth = system.gpu.interpolates();
    let start = std::time::Instant::now();
    let capture = options.data.join("captures");
    if !options.dump.is_empty() {
        fs::create_dir_all(&capture)?
    }
    let mut audio_trace = if options.trace {
        Some(std::io::BufWriter::new(fs::File::create(
            options.data.join("audio.tsv"),
        )?))
    } else {
        None
    };
    let mut observer = game::Game::default();
    observer.dlc.package = options.dlc.clone();
    observer.dlc.unavailable = options.dlc_error.clone();
    observer.dlc.launcher = dlc::launcher();
    observer.dlc.safe = options.safe_mode;
    let mut film = film::Film::default();
    let mut movie_pair = film::MoviePair::default();
    let mut uploaded_movie = None;
    let mut nav = controls::Navigation::default();
    let mut ui = if !options.console && (!options.headless || !options.dump.is_empty()) {
        Some(ui::Ui::new(
            &options.data,
            system.title.as_ref().ok_or("Missing cartridge")?,
            &active.ui,
            options.safe_mode
                || desktop
                    .as_ref()
                    .is_some_and(|h| h.menu.mods.failure().is_some()),
            &system.memory.text_codec,
            &options.prefs.ui_locale,
        )?)
    } else {
        None
    };
    let add_ons = dlc::MenuData::mounted(&system.dlc, ui.is_some())?;
    observer.recipes = add_ons.recipes;
    if let Some(ui) = ui.as_mut() {
        ui.mount_portraits(add_ons.portraits);
    }
    let dump_height = dump_height().unwrap_or(ui::H);
    let dump_size = (
        (dump_height as f32 * options.aspect).round() as u32,
        dump_height,
    );
    let mut field_icon = None;
    if options.headless {
        if let Some(ui) = ui.as_mut() {
            ui.resize(dump_size, options.aspect);
            #[cfg(debug_assertions)]
            if developer_env("TEST_GAMEPAD").as_deref() == Some(std::ffi::OsStr::new("1")) {
                let mut menu = preferences::Menu::new(options.prefs.clone(), options.data.clone());
                menu.pad_prompts = true;
                ui.input_source(&menu);
                ui.field_icons(&mut system, &menu, &mut field_icon);
            }
        }
    }
    let mut preparing_title = true;
    let mut party_preview = mods::textures::PartyPreview::default();
    let mut trace = options
        .trace
        .then(|| fs::File::create(options.data.join("state.jsonl")).map(std::io::BufWriter::new))
        .transpose()?;
    let mut look = look::Look::default();
    let mut camera = mido::camera::Camera::new();
    let mut map_actions = mapper::Actions::default();
    #[cfg(debug_assertions)]
    let scenes = scene::Scene::begin(
        options.headless && options.replay.is_some(),
        developer_env,
        &mut system,
    )?;
    #[cfg(debug_assertions)]
    let first_tick = scenes.start;
    #[cfg(not(debug_assertions))]
    let first_tick = 0u64;
    let compare = options.headless
        && !options.console
        && !options.dump.is_empty()
        && env::var_os("DAGDA_COMPARE_FILTERS").is_some();
    let mut layered = false;
    let mut recorder = hid::start(options.record.as_deref(), clock, startup)?;
    'play: for frame in first_tick.saturating_add(1)..=frames {
        let begin = bench.then(std::time::Instant::now);
        let mut input = Default::default();
        let mut toggle = false;
        let mut turn = 0.;
        let mut drag = (0., 0.);
        if let Some(host) = desktop.as_mut() {
            // Never restart gameplay or discard an interactive menu.
            startup.frame(frame);
            loop {
                host.naming(
                    observer.view.page == game::Page::Name
                        && observer.view.choice.is_none()
                        && replay.is_none(),
                );
                host.menu.replaying = replay.is_some();
                host.menu.busy = observer.file_busy;
                before_poll(frame, host, options, ui.as_ref().unwrap())?;
                host.field_keys = observer
                    .map
                    .as_ref()
                    .map_or(map::FieldKeys::Off, |m| m.keys);
                host.field_camera = !options.console
                    && replay.is_none()
                    && observer.view.page == game::Page::Field
                    && observer.view.choice.is_none()
                    && observer.map.as_ref().is_some_and(map::Map::free_look);
                host.local_minimap =
                    host.field_camera && observer.map.as_ref().is_some_and(|m| m.world.is_none());
                if !host.poll(system.keyboard_request())? {
                    if let Some(restart) = host.menu.restart.take() {
                        if replay.is_none() {
                            if restart == preferences::Restart::Choose {
                                match host.choose_game() {
                                    Ok(Some(path)) => {
                                        options.game = path;
                                        options.remember_game = !options.safe_mode;
                                    }
                                    Ok(None) => continue,
                                    Err(e) => {
                                        log::warn!("Cannot open game: {e}");
                                        host.menu.notice = e.to_string();
                                        host.menu.touch();
                                        continue;
                                    }
                                }
                            }
                            if restart == preferences::Restart::Mods {
                                if let Err(e) = host
                                    .menu
                                    .mods
                                    .apply(options)
                                    .and_then(|batch| host.menu.finish_mods(batch))
                                {
                                    log::error!("Cannot apply mod profile: {e}");
                                    host.menu.page = preferences::Page::Mods;
                                    host.menu.row = 0;
                                    host.menu.notice = e.to_string();
                                    host.menu.touch();
                                    continue;
                                }
                            }
                            println!(
                                "restart_frame={completed} unmapped={}",
                                system.memory.fault_summary().len()
                            );
                            return Ok(Some((restart, host.menu.prefs.clone())));
                        }
                    }
                    // The player can quit from recovery or the mod manager
                    // before the first guest instruction executes.
                    if completed == 0 {
                        return Ok(None);
                    }
                    break 'play;
                }
                if !host.menu.open {
                    break;
                }
                startup.interactive();
                host.pause_audio()?;
                look = look::Look::default();
                let ui = ui.as_mut().unwrap();
                ui.fit = Default::default();
                ui.resize(host.canvas.output_size()?, 16. / 9.);
                ui.options(&host.menu, &system.memory);
                host.present(
                    creator.as_ref().unwrap(),
                    &mut texture,
                    &mut overlay,
                    ui,
                    false,
                    &[],
                    0,
                    0,
                    options.aspect,
                )?;
                host.pace(false);
            }
            if let (Some(response), Some(button)) = (&host.text, host.confirm_text.take()) {
                system.answer_keyboard(response, button)
            }
            if !host.typed.is_empty() {
                nav.type_name(&observer, &host.typed);
            }
            if observer.view.page == game::Page::Field
                && observer.view.choice.is_none()
                && replay.is_none()
            {
                toggle = host.map_input(observer.map.as_ref());
                if host.scale_tap && !toggle && !host.peek {
                    ui.as_mut().unwrap().toggle_minimap();
                }
                if observer.map.as_ref().is_some_and(map::Map::free_look) {
                    turn = host.turn_delta();
                } else {
                    host.stop_turning();
                }
                drag = host.map_drag(observer.map.as_ref().is_some_and(|m| m.open));
            } else {
                host.stop_turning();
                host.map_drag(false);
            }
            if smooth && system.gpu.interpolates() != host.interpolate() {
                system.set_interpolation(host.interpolate());
            }
            input = host.input;
            if replay.is_none() && (input != Default::default() || host.clicked) {
                startup.interactive();
            }
        }
        if let Some(recording) = &mut replay {
            input = recording.input(frame - 1)
        }
        // Captures from hardware already contain HID samples. Applying PC
        // shortcuts again would turn the recorded C stick into L/R presses.
        if !options.console && !options.raw_replay {
            if let Some(host) = desktop
                .as_ref()
                .filter(|h| h.clicked && h.text.is_none() && replay.is_none())
            {
                if let Some(intent) = host
                    .pointer
                    .filter(|&p| ui.as_ref().is_none_or(|ui| ui.pointer_allowed(p)))
                    .and_then(|p| ui.as_ref()?.intent_at(observer.view, p))
                {
                    nav.command(&observer, observer.view, intent, frame);
                }
            }
            nav.apply(&observer, &mut input, frame);
            nav.prepare_grid_move(&observer, &mut system.memory, &mut input, frame);
            nav.title_services(&mut observer, &mut input);
            if let Some(change) = observer.dlc.change.take() {
                if let Some(host) = desktop.as_mut().filter(|_| replay.is_none()) {
                    match host.change_dlc(&options.data, change) {
                        Ok(None) if change == dlc::Change::Select => (),
                        Ok(package) => {
                            options.dlc = package;
                            options.dlc_error = None;
                            return Ok(Some((preferences::Restart::Game, host.menu.prefs.clone())));
                        }
                        Err(e) => {
                            observer.dlc.error = Some(e.to_string());
                            observer.view.revision += 1;
                        }
                    }
                }
            }
            let field = observer.view.page == game::Page::Field && observer.view.choice.is_none();
            let free = desktop
                .as_ref()
                .map_or(options.prefs.camera.free_camera, |h| {
                    h.menu.prefs.camera.free_camera
                });
            let motion = desktop.as_ref().map_or(Default::default(), |h| h.motion);
            let walking =
                field && !toggle && observer.map.as_ref().is_some_and(map::Map::free_look);
            camera.update(free, walking, &input, motion);
            if free {
                look = Default::default();
            } else {
                look.update(
                    observer.map.as_ref().filter(|_| field),
                    &mut input,
                    turn,
                    toggle,
                );
            }
            map_actions.update(field, toggle, &mut input.buttons);
        }
        let confirm = input
            .buttons
            .contains(zakuro_core::services::hid::PadState::A);
        // Sparse headless dumps need coverage only while the visible buffers
        // and their interpolation twins are being populated.
        let visible = !options.headless
            || options
                .dump
                .range(frame..=frame.saturating_add(30))
                .next()
                .is_some();
        let needed = !options.console
            && visible
            && (compare
                || desktop
                    .as_ref()
                    .map_or(&options.prefs, |h| &h.menu.prefs)
                    .filtered());
        if needed != layered {
            let layers = if needed {
                display::layers(system.title.as_ref().unwrap())
            } else {
                Default::default()
            };
            system.gpu.display_layers(layers);
            layered = needed;
        }
        let started = std::time::Instant::now();
        if let Some(host) = desktop.as_mut() {
            host.request_sample(&mut system.gpu);
            let files = matches!(
                observer.view.page,
                game::Page::Title | game::Page::Load | game::Page::Save
            );
            if files || matches!(observer.view.page, game::Page::Camp | game::Page::List) {
                host.expect_navigation(&input, files);
            }
        }
        if let Some(recorder) = &mut recorder {
            recorder.record(input);
        }
        system.set_input(input);
        let faults = system.memory.fault_summary().len();
        if let (Some(ui), Some(host)) = (&ui, &desktop) {
            ui.field_icons(&mut system, &host.menu, &mut field_icon);
        }
        let outcome = system.run_frame();
        let guest_end = (bench || metrics.is_some()).then(std::time::Instant::now);
        map_actions.finish();
        if outcome != FrameOutcome::Completed {
            return Err(format!("{outcome:?} at frame {frame}").into());
        }
        if system.memory.fault_summary().len() != faults {
            eprintln!("frame {frame}: unmapped page")
        }
        completed = frame;
        between += system.shows_between() as u64;
        if replay.is_some() || options.headless {
            if let Some(keyboard) = system.keyboard_request() {
                system.answer_keyboard("Zakuro", keyboard.buttons.len().saturating_sub(1));
            }
        }
        observer.update(
            &mut system,
            frame,
            trace.as_mut().map(|w| w as &mut dyn std::io::Write),
        )?;
        observer.hold_grid = nav.hold_grid(observer.view);
        if let Some(session) = achievements {
            session.tick(&system.memory, &observer);
        }
        if let Some(ui) = ui.as_mut() {
            let percent = desktop
                .as_ref()
                .map_or(options.prefs.ui_scale, |h| h.menu.prefs.ui_scale);
            let fit = ui::layout::Fit::for_game(&observer, percent);
            if !observer.hold_grid && ui.fit != fit && observer.view.page != game::Page::Hidden {
                ui.fit = fit;
                ui.invalidate();
                if options.headless {
                    ui.resize(dump_size, options.aspect);
                }
            }
            crate::projection::interface_size(percent);
            ui.track_portrait(&observer, system.title.as_ref().unwrap());
            ui.pan_map(
                &observer,
                drag,
                input
                    .buttons
                    .contains(zakuro_core::services::hid::PadState::Y),
            );
            let inspect = desktop.as_ref().is_some_and(|host| host.inspect_controls());
            ui.motion.request_hints(
                inspect || (observer.view.page != game::Page::Field && input.c_stick_y > 0.68),
            );
            ui.motion.tick(&observer, frame, confirm);
            let packs = desktop
                .as_ref()
                .map_or(&active.live_textures, |h| &h.menu.textures.live);
            ui.track_summon(&observer, system.title.as_ref().unwrap(), packs);
            // A fade reuses the last visible canvas. Sparse captures need
            // the same pre-exit image as a window that redraws every tick.
            // Compose just the overlay and only in the lead-up to a dump.
            if options.headless
                && options
                    .dump
                    .range(ui.motion.exit_window())
                    .next()
                    .is_some_and(|&f| f > frame)
            {
                ui.prepare(&observer, system.title.as_ref().unwrap());
                ui.compose(&observer, None, None);
            }
        }
        let samples = system.take_audio();
        if let Some(out) = audio_trace.as_mut() {
            use sha2::{Digest, Sha256};
            use std::io::Write;
            let mut sum = 0u64;
            let mut hash = Sha256::new();
            for s in samples.iter().flatten() {
                hash.update(s.to_le_bytes());
                sum += i64::from(*s).pow(2) as u64;
            }
            writeln!(
                out,
                "{frame}\t{}\t{}\t{sum}\t{:x}",
                film::playing(&system.memory) as u8,
                samples.len(),
                hash.finalize()
            )?;
        }
        let dump = options.dump.contains(&frame);
        #[cfg(debug_assertions)]
        if dump && options.trace {
            observer.inspect(&system.memory, &capture, frame)?
        }
        let mut composed = None;
        let mut overlay_end = None;
        let mut output_end = None;
        if let Some(host) = desktop.as_mut() {
            host.push_audio(&samples)?
        }
        let movie =
            !options.console && (desktop.is_some() || dump) && film::playing(&system.memory);
        system.gpu.movie_playback(movie && desktop.is_some());
        let draw = desktop
            .as_mut()
            .map_or(dump, |d| d.draw_frame(frame, bench || dump, movie, started));
        if !options.console
            && !draw
            && (desktop.is_some() || options.dump.contains(&frame.saturating_add(1)))
        {
            system.track_top();
        }
        if !movie || !draw || !desktop.as_ref().is_some_and(|h| h.sampling()) {
            movie_pair.clear();
        }
        if !options.console && draw {
            let ui = ui.as_mut().unwrap();
            let pointer = desktop.as_ref().and_then(|d| d.pointer);
            let keyboard = system
                .keyboard_request()
                .zip(desktop.as_ref().and_then(|d| d.text.as_deref()));
            if let Some(host) = desktop.as_ref() {
                // Fullscreen size may be confirmed only after the first present.
                if host.presented > 0
                    && std::mem::take(&mut preparing_title)
                    && !ui.active
                    && observer.view.page == game::Page::Hidden
                    && keyboard.is_none()
                {
                    ui.fit = ui::layout::Fit::for_view(observer.view, host.menu.prefs.ui_scale);
                    ui.prepare_title(host.canvas.output_size()?, options.aspect);
                }
                // A movie with no overlay need not recreate a 4K canvas
                // during the same refresh as the swapchain.
                if ui.active
                    || observer.view.page != game::Page::Hidden
                    || observer.skill_change.is_some()
                    || observer.choices.is_some()
                    || observer.partner_offer.is_some()
                    || keyboard.is_some()
                {
                    ui.resize(host.canvas.output_size()?, options.aspect);
                }
                ui.input_source(&host.menu);
                if !ui.active && observer.view.page == game::Page::Hidden && host.ready_for_art() {
                    ui.prepare_static_art();
                }
            }
            composed = bench.then(std::time::Instant::now);
            ui.prepare(&observer, system.title.as_ref().unwrap());
            ui.compose(&observer, pointer, keyboard);
            overlay_end = bench.then(std::time::Instant::now);
            if desktop.as_ref().is_some_and(|h| h.peek) && keyboard.is_none() {
                ui.active = false;
                ui.invalidate();
            }
            let prefs = desktop.as_ref().map_or(&options.prefs, |d| &d.menu.prefs);
            let size = match desktop.as_ref() {
                Some(h) => h.game_size(options.aspect)?,
                None => dump_size,
            };
            if compare && dump {
                display::compare(
                    &mut system,
                    ui,
                    &observer,
                    options.aspect,
                    frame,
                    &capture,
                    dump_size,
                )?;
            }
            // Repeated film frames need the same SDL texture, even if
            // the UI over it changed. A capture always reads the source.
            let source = (movie && desktop.is_some())
                .then(|| system.direct_source(Screen::Top))
                .flatten()
                .map(|id| (id, system.gpu.scale(), options.aspect.to_bits()));
            let previous = uploaded_movie.take();
            // Compose once at window resolution for SDL. Unfiltered sparse
            // captures need the retained picture from the preceding readback,
            // which can already be gone from the live GPU surface. Movies
            // need the original texels for replication checks.
            let (filter, layers, gain, sharpness) = (
                prefs.filter as u32,
                prefs.layers(),
                prefs.filter_gain,
                prefs.sharpness,
            );
            let composited = if !movie && (desktop.is_some() || prefs.filtered()) {
                display::render(
                    &mut system,
                    ui,
                    size,
                    options.aspect,
                    filter,
                    layers,
                    gain,
                    sharpness,
                    match desktop.as_mut() {
                        Some(host) if !dump => {
                            host.target(creator.as_ref().unwrap(), &mut texture, size)?
                        }
                        _ => None,
                    },
                )?
            } else {
                None
            };
            output_end = bench.then(std::time::Instant::now);
            if let Some(pixels) = composited {
                if let Some(host) = desktop.as_mut() {
                    host.present(
                        creator.as_ref().unwrap(),
                        &mut texture,
                        &mut overlay,
                        ui,
                        true,
                        pixels,
                        size.0,
                        size.1,
                        options.aspect,
                    )?;
                }
                if dump {
                    save_ppm(
                        &capture.join(format!("screen-{frame}.ppm")),
                        pixels,
                        size.0,
                        size.1,
                    )?;
                }
                if let Some(host) = desktop.as_mut() {
                    if host.sample_due() && system.gpu.next_sample() {
                        let creator = creator.as_ref().unwrap();
                        let target = host.target(creator, &mut texture, size)?;
                        if let Some(pixels) = display::render(
                            &mut system,
                            ui,
                            size,
                            options.aspect,
                            filter,
                            layers,
                            gain,
                            sharpness,
                            target,
                        )? {
                            host.additional_sample();
                            host.present(
                                creator,
                                &mut texture,
                                &mut overlay,
                                ui,
                                true,
                                pixels,
                                size.0,
                                size.1,
                                options.aspect,
                            )?;
                        }
                    }
                }
            } else if !dump && source.is_some() && source == previous && texture.has_movie_surface()
            {
                uploaded_movie = previous;
                desktop.as_mut().unwrap().present(
                    creator.as_ref().unwrap(),
                    &mut texture,
                    &mut overlay,
                    ui,
                    false,
                    &[],
                    0,
                    0,
                    options.aspect,
                )?;
            } else {
                // The disabled LCD is transparent black at every scale.
                // Never grow and stream an entire image for that constant.
                let blank = !dump
                    && !movie
                    && (system.lcd_force_black || system.gpu.framebuffers[0].address_left() == 0);
                let direct = match source {
                    Some(((screen, between), _, _)) => system.gpu.movie_view(screen, between),
                    None => None,
                };
                let fallback;
                let (pixels, w, h) = if blank {
                    (&[0u8; 4][..], 1, 1)
                } else if let Some((pixels, scale)) = direct {
                    uploaded_movie = source;
                    (
                        pixels,
                        Screen::Top.width() * scale,
                        Screen::Top.height() * scale,
                    )
                } else {
                    fallback = system
                        .gpu
                        .shows_directly()
                        .then(|| system.upright_screen(Screen::Top, system.shows_between()))
                        .flatten()
                        .or_else(|| system.upright_screen(Screen::Top, false))
                        .unwrap_or_else(|| system.read_screen_scaled(Screen::Top));
                    (fallback.0.as_slice(), fallback.1, fallback.2)
                };
                let (pixels, w, h) = if movie {
                    film.fit(pixels, w, h, options.aspect)
                } else {
                    (pixels, w, h)
                };
                if let Some(host) = desktop.as_mut() {
                    if smooth && movie && source.is_some() && host.sampling() {
                        if let Some(mid) = movie_pair.push(pixels, (w, h), host.sample_due()) {
                            host.present(
                                creator.as_ref().unwrap(),
                                &mut texture,
                                &mut overlay,
                                ui,
                                false,
                                mid,
                                w,
                                h,
                                options.aspect,
                            )?;
                            host.additional_sample();
                        }
                    } else {
                        movie_pair.clear();
                    }
                    host.present(
                        creator.as_ref().unwrap(),
                        &mut texture,
                        &mut overlay,
                        ui,
                        false,
                        pixels,
                        w,
                        h,
                        options.aspect,
                    )?
                }
                if dump {
                    let output = ui.capture(pixels, w, h, options.aspect, dump_height, movie);
                    save_ppm(
                        &capture.join(format!("screen-{frame}.ppm")),
                        output.data(),
                        output.width(),
                        output.height(),
                    )?
                }
            }
        }
        if options.console && dump {
            for (name, screen) in [("top", Screen::Top), ("bottom", Screen::Bottom)] {
                let (pixels, w, h) = system.read_screen_scaled(screen);
                save_ppm(&capture.join(format!("{name}-{frame}.ppm")), &pixels, w, h)?;
            }
        }
        party_preview.update(&system, &observer);
        system.gpu.stage_replacements();
        if desktop.is_some() && observer.view.page == game::Page::Hidden {
            observer
                .pending_atlas
                .prepare(&system, observer.atlas.as_ref());
        }
        if observer.view.page == game::Page::Field
            && desktop
                .as_ref()
                .is_some_and(|host| host.spare_time() > std::time::Duration::from_millis(5))
        {
            if let Some(ui) = &mut ui {
                ui.prepare_party_tile(&system);
            }
        }
        // The field stays visible while Camp is opening. Use the same
        // preparation time as a load from the actual menu request onward.
        let transition = observer.view.page == game::Page::Hidden
            || observer.file_busy
            || (observer.view.page == game::Page::Field
                && input
                    .buttons
                    .contains(zakuro_core::services::hid::PadState::Y)
                && observer.map.as_ref().is_some_and(|m| {
                    !m.open && matches!(m.keys, map::FieldKeys::Walking | map::FieldKeys::World)
                }));
        if let (Some(trace), Some(host), Some(guest_end)) = (&mut metrics, &desktop, guest_end) {
            use game::Page;
            use mido::metrics::{Scene, Tick};
            let view = observer.view;
            let scene = match view.page {
                _ if movie => Scene::Movie,
                Page::Field if observer.map.as_ref().is_some_and(|m| m.world.is_some()) => {
                    Scene::World
                }
                Page::Field => Scene::Field,
                Page::Battle => Scene::Combat,
                Page::Title | Page::Load | Page::Name => Scene::Boot,
                _ if view.fusion_sheet
                    || view.mido_line
                    || observer.camp.as_ref().is_some_and(|c| c.fusion.is_some()) =>
                {
                    Scene::Fusion
                }
                Page::List | Page::Units
                    if fusion::search_page(view.mode)
                        || matches!(
                            view.mode,
                            fusion::FIRST
                                ..=fusion::COMPACT_SECOND
                                    | fusion::INHERIT
                                    | fusion::PARENTS
                                    | fusion::RECOMMENDED
                                    | fusion::PREVIEW
                                    | fusion::RECIPE
                                    | fusion::CEREMONY
                        ) =>
                {
                    Scene::Fusion
                }
                Page::Dialogue => Scene::Dialogue,
                Page::Hidden => Scene::Other,
                _ => Scene::Menu,
            };
            trace.record(
                Tick {
                    frame,
                    scene,
                    between: system.shows_between(),
                    dump,
                    start: started,
                    guest_end,
                },
                &host.playback,
                host.presented,
            )?;
        }
        if let (Some(file), Some(first), Some(guest), Some(state), Some(overlay), Some(output)) = (
            &mut timings,
            begin,
            guest_end,
            composed,
            overlay_end,
            output_end,
        ) {
            let stamp = [
                first,
                started,
                guest,
                state,
                overlay,
                output,
                std::time::Instant::now(),
            ];
            let ns: [u64; 6] =
                std::array::from_fn(|i| stamp[i + 1].duration_since(stamp[i]).as_nanos() as u64);
            use std::io::Write;
            let [i, g, s, u, o, p] = ns;
            writeln!(
                file,
                "{frame}\t{}\t{movie}\t{dump}\t{i}\t{g}\t{s}\t{u}\t{o}\t{p}",
                system.shows_between()
            )?;
        } else if let Some(host) = desktop.as_mut() {
            host.pace(transition)
        }
        #[cfg(debug_assertions)]
        scenes.finish_frame(&options.data, &mut system, frame)?;
        if frame % 10000 == 0 {
            println!("frame={frame} of {frames}")
        }
    }
    if let Some(host) = desktop.as_ref() {
        host.playback_summary();
        println!(
            "presented={} audio_samples={} elapsed_ms={}",
            host.presented,
            host.audio_frames,
            start.elapsed().as_millis()
        )
    }
    if let Some(trace) = metrics {
        trace.finish()?;
    }
    let live = desktop
        .as_ref()
        .map_or(&active.live_textures, |host| &host.menu.textures.live);
    mido::metrics::texture_summary(live.mounted().as_deref());
    if let Some(mut file) = timings {
        use std::io::Write;
        file.flush()?;
    }
    let stats = system.recompiled.as_mut().unwrap().plugin_state().unwrap();
    println!(
        "interpolated={between} cameras={} projections={}",
        stats.0[1], stats.0[2]
    );
    println!("reward_events={}", stats.0[3]);
    let ran = system.recompiled_instructions;
    if ran == 0 {
        return Err("No AOT instructions executed".into());
    }
    println!(
        "completed={completed} direct_instructions={ran} unmapped={}",
        system.memory.fault_summary().len()
    );
    Ok(None)
}
fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    ::mido::support::run("Dagda", env!("CARGO_PKG_VERSION"), run);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_install_ignores_empty_legacy_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        assert_eq!(data_under(root), root.join("dagda"));
        fs::create_dir(root.join("smt4a")).unwrap();
        assert_eq!(data_under(root), root.join("dagda"));
    }

    #[test]
    fn reuse_legacy_saves_until_dagda_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("smt4a/user")).unwrap();
        assert_eq!(data_under(root), root.join("smt4a"));
        fs::create_dir(root.join("dagda")).unwrap();
        assert_eq!(data_under(root), root.join("dagda"));
    }

    #[test]
    fn reuse_legacy_settings_without_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("smt4a");
        fs::create_dir(&legacy).unwrap();
        fs::write(legacy.join("settings.toml"), "").unwrap();
        assert_eq!(data_under(tmp.path()), legacy);
    }
}

fn dump_height() -> Option<u32> {
    env::var("DAGDA_DUMP_HEIGHT")
        .ok()?
        .parse()
        .ok()
        .filter(|h| (240..=4320).contains(h))
}
