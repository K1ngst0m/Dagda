# SMT IV: Apocalypse PC Port

![Shin Megami Tensei IV: Apocalypse](media/cover.webp)

Native PC port of *Shin Megami Tensei IV: Apocalypse* (USA v2), built in Rust with a single-screen UI and mod support.

No game files are included. Supply your own legally obtained, decrypted USA v2 `.3ds` or `.cci` file.

## Features

- **Single-screen UI**: Menus, battle HUD, maps, shops, fusion, and dialogues render as floating overlays on the main viewport using assets loaded from your game file.
- **Display & frame pacing**: 1x–4x internal resolution, 5:3 / 16:10 / 16:9 / 21:9 aspect ratios with preserved 2D and video proportions, and optional 30-to-60 Hz frame interpolation.
- **PC controls & QoL**: Keyboard, mouse, and SDL controller support with full remapping, Xbox/PlayStation/Switch button prompts, right-stick and mouse camera turning, in-game settings (`F1`), and five-slot save backup/restore.
- **Modding**: Ordered mod profiles (`profile.toml`), dependency and conflict checks, startup recovery UI, text patching with extended CJK font generation (up to 6,355 glyphs), zero-copy archive asset and model replacement, deterministic Rhai script hooks, and IPS/IPS32 code patches.
- **RecompLauncher ready**: Includes a `recomplauncher.json` manifest for settings and full save/ExtData backup management.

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

Launch `smt4a` and select your decrypted game file, or pass it directly:

```bash
smt4a --game /path/to/smt4a-usa-v2.3ds
```

- Press `F1` (or `F6` / left-stick click) to pause and open settings, controls, mods, and save backups.
- Use `--safe-mode` to skip mods, `--verify` to validate game and mod files, or `--data DIR` for an isolated profile directory.
- Keep `user/savedata` and `user/extdata` together when backing up saves.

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
cargo test --locked -p smt4a
python3 scripts/package.py --help
```

## License

MIT. See [LICENSE](LICENSE) and third-party notices in `vendor/`.
