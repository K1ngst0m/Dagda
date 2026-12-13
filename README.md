# Dagda

**PC port of Shin Megami Tensei IV: Apocalypse (SMT4A) / Shin Megami Tensei IV: FINAL (SMT4F) / 真・女神転生IV FINAL**

![Shin Megami Tensei IV: Apocalypse](media/cover.webp)

Dagda brings *Shin Megami Tensei IV: Apocalypse* (SMT4A) to PC. In Japan the game was released as *Shin Megami Tensei IV: FINAL* (真・女神転生IV FINAL, SMT4F). This Rust port combines both screens into one interface and supports dual audio, multiple languages and mods.

No game files are included. Supply your own legally obtained, decrypted USA v2 `.3ds` or `.cci` copy (Title ID `000400000019A200`). Optionally pair your own decrypted Japanese base copy (*Shin Megami Tensei IV: FINAL*, Title ID `0004000000166B00`) for Japanese voices, cutscenes, or Japanese text.

## Features

- **Unified single-screen UI**: Replaces the 3DS dual-screen split with mouse- and controller-friendly overlays on the main viewport across exploration, battle (including Horde targeting and Boss encounters), Demon Whisper skill inheritance, Cathedral of Shadows (Special Fusion, Compendium, multi-row search), Shops & Fitting Room, Scout negotiation, multi-objective Tokyo Mapper, dialogues, and five-slot save/load.
- **Dual-audio & multi-language (EN / JP / zh-Hans)**:
  - Play in English out of the box, or mount your own decrypted Japanese base copy (`--jp-donor`, `F1` settings, or RecompLauncher optional input) for zero-copy Japanese voices (`8,857` audio files) and cutscenes (`12` `.moflex` movies with `auto` / `en` / `ja` policy).
  - Live Japanese text & asset conversion with versioned caching (`1,415` converted assets + native Shift-JIS `TsukuMin` fonts) and in-process `F1` language switching without touching saves.
  - Built-in trilingual single-screen PC UI (`en` / `ja` / `zh-Hans`) with CJK layout and wrapping, plus declarative directory language packs for community translations.
- **Display & frame pacing**: 1x–4x internal Vulkan rendering, native Hor+ 5:3 / 16:10 / 16:9 / 21:9 aspect ratios with preserved 2D and video proportions, and optional 30-to-60 Hz frame interpolation (keeping 30 Hz guest simulation timing intact).
- **PC controls & QoL**: Keyboard, mouse, and SDL3 controller support with full remapping, Xbox/PlayStation/Switch button prompts, right-stick and mouse camera turning, in-game settings (`F1`), and atomic five-slot save/ExtData backup & restore.
- **Modding & texture packs**: Ordered mod profiles (`profile.toml`), dependency and conflict checks, pre-boot recovery UI, text patching with extended CJK font generation (up to 6,355 glyphs), zero-copy layered RomFS asset replacement, Citra/Azahar PNG texture pack support, deterministic Rhai script hooks, and IPS/IPS32/BPS patches.
- **RecompLauncher ready**: Ships with a schema-validated `recomplauncher.json` manifest (including optional `jp-donor` input, settings integration, and save/ExtData backup management).

## Screenshots

| | | |
| :---: | :---: | :---: |
| ![Shesha Boss Battle](media/screenshots/boss-shesha.webp)<br>Shesha Boss Battle | ![Medusa Boss Battle](media/screenshots/boss-medusa.webp)<br>Medusa Boss Battle | ![Odin Boss Battle](media/screenshots/boss-odin.webp)<br>Odin Boss Battle |
| ![Toki Boss Battle](media/screenshots/boss-toki.webp)<br>Toki Boss Battle | ![Zhong Kui Boss Challenge](media/screenshots/boss-zhong-kui.webp)<br>Zhong Kui Boss Challenge | ![Metropolitan Government Plaza](media/screenshots/explore-plaza.webp)<br>Metropolitan Government Plaza |
| ![Shinjuku Exploration](media/screenshots/explore-shinjuku.webp)<br>Shinjuku Exploration | ![Battle Target Selection](media/screenshots/battle-targeting.webp)<br>Battle Target Selection | ![Camp & Party Overview](media/screenshots/camp-menu.webp)<br>Camp & Party Overview |
| ![Field Skills & Ailments](media/screenshots/field-skills.webp)<br>Field Skills & Ailments | ![Cathedral of Shadows Fusion Search](media/screenshots/fusion-search.webp)<br>Cathedral of Shadows Fusion Search | ![Five-Slot Save & Load](media/screenshots/save-load.webp)<br>Five-Slot Save & Load |
| ![Hunter Association Bar](media/screenshots/hunter-association.webp)<br>Hunter Association Bar | ![Tokyo Overworld Mapper](media/screenshots/tokyo-mapper.webp)<br>Tokyo Overworld Mapper | ![Tokyo Overworld Exploration](media/screenshots/tokyo-overworld.webp)<br>Tokyo Overworld Exploration |
| ![Horde Battle Targeting](media/screenshots/battle-horde.webp)<br>Horde Battle Targeting | ![Compendium Fusion Results](media/screenshots/fusion-results.webp)<br>Compendium Fusion Results | ![Fusion Results List View](media/screenshots/fusion-list.webp)<br>Fusion Results List View |

## Usage

Launch `dagda` (`dagda.exe` on Windows) and select your decrypted game file, or pass it directly:

```bash
dagda --game /path/to/usa-v2.3ds
```

Optional dual-audio and localization flags (also configurable inside `F1` settings):

```bash
dagda --game /path/to/usa-v2.3ds \
  --jp-donor /path/to/smt4f-jp-base.cia \
  --voice-locale ja \
  --movie-policy auto \
  --text-locale en \
  --ui-locale zh-Hans
```

- Press `F1` (or `F6` / left-stick click) to pause and open settings, languages, controls, mods, and save backups.
- Use `--safe-mode` to skip mods and donor overrides, `--verify` to validate game and mod files, or `--data DIR` for an isolated profile directory.
- Keep `user/savedata` and `user/extdata` together when backing up saves.

New installations use a `dagda` folder under your system’s application data directory. If that folder does not exist, Dagda keeps using an existing `smt4a` folder containing `user/` or `settings.toml` and logs its location. Files stay in place. An explicit `--data` path takes priority, followed by `RECOMPLAUNCHER_DATA`.

## Roadmap

- **Dagda rebrand** *(complete)*. The desktop app, release packages and RecompLauncher manifest now use the Dagda name.
- **Unified 1080p/4K HD & Curated Retro Shaders** *(next)*: Native-resolution PC UI rendering, 16x anisotropic filtering, `NEAREST` pixel-art preservation, curated `LCD3x` / `CRT-Hyllian Classic` / subtle-grain presets with guest dialogue text & PC UI dual protection and highlight-safe brightness compensation, plus texture pack compatibility rules (`[textures]` exclusions & pre-warming).
- **Full Mainline Playthrough Verification** *(in progress)*: Continuing continuous dual-path (PC single-screen vs. console-mode byte-identical savedata/ExtData) verification from mid-game through late-game dungeons and endings.
- **Public Release & Ecosystem**: Official RecompLauncher catalog submission, clean-room Mod & Language Pack Hub, and native physical hardware validation on Windows and Apple Silicon macOS.

## Building from Source

### Linux

Requires Rust 1.95+ and SDL3 (or CMake when building bundled SDL3):

```bash
./scripts/build.sh
# Or build with bundled SDL3:
./scripts/build.sh --features bundled-sdl
```

For a portable Linux build (Ubuntu 22.04 / glibc 2.35 baseline):

```bash
./scripts/build-linux.sh
```

### Windows (Cross-build from Linux)

Requires MinGW-w64 (`x86_64-w64-mingw32`), CMake, and the `x86_64-pc-windows-gnu` Rust target:

```bash
./scripts/build-windows.sh
```

### macOS Apple Silicon (Experimental)

Requires Xcode command line tools, Python 3, CMake, and a standalone `libMoltenVK.dylib` from a [MoltenVK release](https://github.com/KhronosGroup/MoltenVK/releases):

```bash
./scripts/build-macos.sh /path/to/libMoltenVK.dylib /path/to/MoltenVK/LICENSE
```

### Tests & Packaging

```bash
cargo test --locked -p dagda
python3 scripts/package.py --help
```

For replay automation, set `DAGDA_BINARY` and optionally `DAGDA_RUNNER` for `scripts/regress.sh`. Integration tests use `DAGDA_TEST_*` variables such as `DAGDA_TEST_GAME`. Debug builds use `DAGDA_SCENE_LOAD` and `DAGDA_SCENE_SAVE`. The corresponding `SMT4A_*` names still work as fallbacks.

## License

MIT. See [LICENSE](LICENSE) and third-party notices in `vendor/`.
