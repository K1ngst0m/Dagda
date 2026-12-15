# Dagda

Native PC port of *Shin Megami Tensei IV: Apocalypse* (*Shin Megami Tensei IV: FINAL* / 真・女神転生IV FINAL).

![Shin Megami Tensei IV: Apocalypse](media/cover.webp)

Dagda rebuilds *Shin Megami Tensei IV: Apocalypse* for modern PCs in Rust, unifying the 3DS dual-screen interface into a single-screen layout with widescreen, 60 FPS presentation, dual audio, and mod support.

> **No game files are included.** You must supply your own legally obtained, decrypted USA v2 copy (`.3ds` or `.cci`, Title ID `000400000019A200`). Japanese voices, cutscenes, and text optionally use your own decrypted Japanese *Shin Megami Tensei IV: FINAL* base copy (Title ID `0004000000166B00`).

## Features

- **Single-Screen PC UI**: Replaces the 3DS dual-screen split with a mouse- and controller-friendly interface across exploration, battle, fusion, maps, shops, dialogue, and saves.
- **Widescreen & Smooth Presentation**: 1x–4x Vulkan rendering, 5:3 / 16:10 / 16:9 / 21:9 aspect ratios, and optional 30-to-60 Hz frame interpolation with console-accurate game timing.
- **Dual Audio & Multi-Language**: Play in English out of the box, or pair a Japanese base copy for Japanese voices, cutscenes, and text. Includes English, Japanese, and Simplified Chinese UI plus support for community translation packs.
- **PC Controls & Quality of Life**: Keyboard, mouse, and SDL3 controller remapping (Xbox / PlayStation / Switch prompts), mouse and right-stick camera control, in-game `F1` menu, and five-slot save backups.
- **Modding & Texture Packs**: Mod profiles (`profile.toml`), layered asset/text replacement with extended CJK font support, Rhai scripting, IPS/BPS patches, and Citra/Azahar HD texture packs with category controls.
- **RecompLauncher Ready**: Ships with `recomplauncher.json` for quick setup, launcher-integrated settings, and save/ExtData backups.

## Showcase

[![The same battle on the original 3DS dual screens and Dagda's single screen](media/battle-comparison.webp)](media/battle-comparison.mp4?raw=true)

Dagda puts party stats on the left and commands on the right, keeping enemies in view as you choose skills and switch targets.

| | | |
| :---: | :---: | :---: |
| ![Shesha Boss Battle](media/screenshots/boss-shesha.webp)<br>Shesha Boss Battle | ![Medusa Boss Battle](media/screenshots/boss-medusa.webp)<br>Medusa Boss Battle | ![Odin Boss Battle](media/screenshots/boss-odin.webp)<br>Odin Boss Battle |
| ![Toki Boss Battle](media/screenshots/boss-toki.webp)<br>Toki Boss Battle | ![Zhong Kui Boss Challenge](media/screenshots/boss-zhong-kui.webp)<br>Zhong Kui Boss Challenge | ![Metropolitan Government Plaza](media/screenshots/explore-plaza.webp)<br>Metropolitan Government Plaza |
| ![Shinjuku Exploration](media/screenshots/explore-shinjuku.webp)<br>Shinjuku Exploration | ![Battle Target Selection](media/screenshots/battle-targeting.webp)<br>Battle Target Selection | ![Camp & Party Overview](media/screenshots/camp-menu.webp)<br>Camp & Party Overview |
| ![Field Skills & Ailments](media/screenshots/field-skills.webp)<br>Field Skills & Ailments | ![Cathedral of Shadows Fusion Search](media/screenshots/fusion-search.webp)<br>Cathedral of Shadows Fusion Search | ![Five-Slot Save & Load](media/screenshots/save-load.webp)<br>Five-Slot Save & Load |
| ![Hunter Association Bar](media/screenshots/hunter-association.webp)<br>Hunter Association Bar | ![Tokyo Overworld Mapper](media/screenshots/tokyo-mapper.webp)<br>Tokyo Overworld Mapper | ![Tokyo Overworld Exploration](media/screenshots/tokyo-overworld.webp)<br>Tokyo Overworld Exploration |
| ![Horde Battle Targeting](media/screenshots/battle-horde.webp)<br>Horde Battle Targeting | ![Compendium Fusion Results](media/screenshots/fusion-results.webp)<br>Compendium Fusion Results | ![Fusion Results List View](media/screenshots/fusion-list.webp)<br>Fusion Results List View |

## Getting Started

Run `dagda` (`dagda.exe` on Windows) and pick your decrypted game file, or pass it directly:

```bash
dagda --game /path/to/smt4a-usa-v2.3ds
```

To enable Japanese voices or text (also configurable in-game via `F1`):

```bash
dagda --game /path/to/smt4a-usa-v2.3ds \
  --jp-donor /path/to/smt4f-jp-base.cia \
  --voice-locale ja \
  --ui-locale zh-Hans
```

- Press **`F1`** (or `F6` / L3) anytime for settings, language, controls, mods, and save backups.
- Use `--safe-mode` to start without mods or donor overrides, or `--data DIR` for a portable profile folder.
- For manual backups, keep `user/savedata` and `user/extdata` together.

### Fast-forward

Hold **Left Shift** for 2× speed. Open **F1 or L3 → Fast-forward** to choose 1.5×, 2× or 3×, switch between Hold and Toggle, or assign RT/R2 to fast-forward in place of ZR. Opening settings returns to normal speed.

Fast-forward speeds up gameplay and raises audio pitch. Actual speed depends on system performance. Frame interpolation smooths motion at normal speed and pauses at 2× and above.

### Import saves from Citra or Azahar

Close the emulator and save your current progress. Open **F1 → Save backups → Import saves**. Preview a detected profile or choose the emulator’s `sdmc` folder or the original USA save directory. Dagda pairs the cartridge and SD slots from that profile.

**Import and restart** replaces all five slots, including empty ones. The source stays untouched. To undo an import, open **Save backups**, select the previous backup by date and confirm **Restore and restart**.

### RecompLauncher

Easy Setup checks your game files. Choose an optional Dagda mod ZIP or tick a bundled mod to install it. In **Startup**, select **Manage mods** to review packages before playing, or **Safe mode** to skip custom settings, mods and Japanese resources. Switch back to **Play** for normal startup.

The launcher and F1 share language, display and sound settings. **Follow Launcher** opens full screen in Big Picture. Press L3 and choose **Quit game** to return to the library.

When RecompLauncher provides an achievement list, Dagda reports new milestones as you play. Loading an existing save skips past milestones. Mods that change gameplay put the session in Casual mode.

### Display and texture packs

The PC interface renders at the window’s pixel density. Eligible 3D materials use up to 16× anisotropic filtering. In **F1 → Display preset**, Native HD skips post-processing. Handheld LCD and Retro CRT use 1.1× brightness compensation and leave UI and text sharp. Open **Custom** to set the filter, brightness, sharpness and three independent layers. UI and text includes both game HUD and PC controls.

Drop a Citra or Azahar texture ZIP or folder onto the game window, or select it in RecompLauncher’s **Easy Setup → HD Texture Pack**. For numbered Google Drive ZIPs, keep all parts together and select one.

Press **F1** or **L3** and open **Mods → Texture Packs** to install, update or uninstall a pack. Open **Texture Categories** to choose which artwork to replace. SMTIVAHD defaults to all categories except backgrounds. Save your game before applying changes and restarting.

One installed pack can be active at a time. When all are off, Dagda uses the existing `mods/000400000019A200/textures` folder and `[textures]` settings in `profile.toml`.

## Playthrough status

The Bonds route has been completed on Skirmish in recorded chapters, including the final battle, credits, and both New Game Plus restarts. Single-screen and dual-screen replays produced matching saves for each chapter tested in both modes.

## Roadmap

- Improve frame rates and frame pacing in demanding scenes.
- Plan demon fusions and skill inheritance using your stock and Compendium.
- Show routes across floors in the Mapper.
- Add dialogue history with voice replay.
- Support bilingual subtitles.
- Make community mods and translations easier to find and install.
- Test alternate endings and optional quests.
- Check DLC compatibility.
- Test on Windows PCs, Steam Deck, and Apple Silicon Macs.

## Building from Source

### Linux
Requires Rust 1.95+. The build script uses bundled SDL3 with CMake and falls back to system SDL3 if CMake is unavailable.

```bash
./scripts/build.sh
# Portable glibc 2.35 build (via Podman):
./scripts/build-linux.sh
```

### Windows (Cross-build from Linux)
Requires MinGW-w64 (`x86_64-w64-mingw32`), CMake, and the `x86_64-pc-windows-gnu` Rust target:

```bash
./scripts/build-windows.sh
```

### macOS Apple Silicon (Experimental)
Requires Xcode Command Line Tools, Python 3, CMake, and a standalone `libMoltenVK.dylib` from [MoltenVK](https://github.com/KhronosGroup/MoltenVK/releases):

```bash
./scripts/build-macos.sh /path/to/libMoltenVK.dylib /path/to/MoltenVK/LICENSE
```

### Tests & Packaging

```bash
cargo test --locked -p dagda
python3 scripts/package.py --help
```

## License

MIT. See [LICENSE](LICENSE) and third-party notices in `vendor/`.
