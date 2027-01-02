# Dagda

> 💬 **Single-screen UI feedback**
>
> Adapting the 3DS layouts and controls to a single screen takes a lot of work. With limited time, I’ve been able to polish some screens more than others. A few are still basic while I look for a better approach.
>
> If something looks off or feels awkward to use, please [open an issue](https://github.com/K1ngst0m/Dagda/issues/new?template=ui-ux.yml). Design ideas are welcome too. Your feedback helps me refine the UI.

Native PC port of *Shin Megami Tensei IV: Apocalypse* (*Shin Megami Tensei IV: FINAL* / 真・女神転生IV FINAL).

For the original *Shin Megami Tensei IV* on PC, see [Masakado](https://github.com/K1ngst0m/Masakado).

https://github.com/user-attachments/assets/84eb3791-a8f6-44d7-ae64-766815dd4fb5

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

| ![Odin](media/screenshots/boss-odin.webp)<br>Odin | ![Toki](media/screenshots/boss-toki.webp)<br>Toki | ![Dual Boss Battle](media/screenshots/dual-boss.webp)<br>Dual Boss Battle | ![Ichigaya Battle](media/screenshots/mixed-street.webp)<br>Ichigaya Battle |
| :---: | :---: | :---: | :---: |
| ![Messiah Blast](media/screenshots/joint-attack.webp)<br>Messiah Blast | ![Dagda’s Offer](media/screenshots/dagda-revival.webp)<br>Dagda’s Offer | ![Asahi](media/screenshots/asahi-phone.webp)<br>Asahi | ![Mido’s Fusion Search](media/screenshots/fusion-list.webp)<br>Mido’s Fusion Search |
| ![Fairy Forest](media/screenshots/fairy-forest.webp)<br>Fairy Forest | ![Ikebukuro Underground](media/screenshots/ikebukuro-scan.webp)<br>Ikebukuro Underground | ![Firmament](media/screenshots/firmament-leap.webp)<br>Firmament | ![Crimson Corridor](media/screenshots/red-bridge.webp)<br>Crimson Corridor |
| ![Ichigaya at Night](media/screenshots/tokyo-overworld.webp)<br>Ichigaya at Night | ![Tokyo Mapper](media/screenshots/tokyo-mapper.webp)<br>Tokyo Mapper | ![Mikado Castle](media/screenshots/mikado-castle.webp)<br>Mikado Castle | ![Hunter Association](media/screenshots/hunter-association.webp)<br>Hunter Association |

## Getting Started

Run `dagda` (`dagda.exe` on Windows) and pick your decrypted game file, or pass it directly:

```bash
dagda --game /path/to/smt4a-usa-v2.3ds
```

On **Steam Deck**, extract the Linux x64 archive in Desktop Mode, run `dagda` once to select your game, then add it to Steam as a non-Steam game. Leave Proton disabled. If the AppImage exits on launch in Steam Game Mode, open **Properties → Launch Options** for the shortcut and enter `APPIMAGE_EXTRACT_AND_RUN=1 %command%`. This runs the AppImage without a FUSE mount.

To enable Japanese voices or text (also configurable in-game via `F1`):

```bash
dagda --game /path/to/smt4a-usa-v2.3ds \
  --jp-donor /path/to/smt4f-jp-base.cia \
  --voice-locale ja \
  --ui-locale zh-Hans
```

With a Japanese base copy selected, choose **Languages → Movies → JP audio + EN subs** or add `--movie-policy ja-en`. This keeps the USA video and its English subtitles for all 12 voiced cutscenes. The shorter Japanese track in scene 004 ends with about 1.43 seconds of padding. Set **Voice** separately for dialogue outside movies. **Follow voices** retains its previous behavior.

- Press **`F1`** (or `F6` / L3) anytime for settings, language, controls, mods, and save backups.
- Use `--safe-mode` to start without mods or donor overrides, or `--data DIR` for a portable profile folder.
- For manual backups, keep `user/savedata` and `user/extdata` together.

### Optional USA add-on content

Use one decrypted USA DLC `.cia` (Title ID `0004008C0019A200`) with the USA v2 game. The 3DS shop is unavailable.

- **Standalone** — Choose **Add-On Content → Choose CIA** at the title screen. Selecting a valid file restarts Dagda and remembers its location. Keep the CIA there. **Disconnect** clears the link and restarts without deleting files.
- **RecompLauncher** — Choose **USA add-on content** in **Easy Setup**. Clear the input there to play without it.
- **Command line** — Add `--dlc /path/to/usa-dlc.cia` for one launch or `--no-dlc` to skip the remembered file.

Check the detected count under **Add-On Content**, then load your existing save. As the story progresses, check **Quests → Challenge quests** and your inbox. The count includes bonuses and difficulty options. One add-on can provide several quests.

### Exploring in 3D

Move with **WASD** and look around with the mouse or right stick. Left-click to attack, right-click to center and press **E** or Enter to interact. Remapping Confirm or R disables the extra E shortcut. Hold **Alt** for the cursor or press **M** or **Select / View** for Mapper. Press **N** or click the right stick (**R3**) to switch the local minimap between close and wide views. Menus, dialogue and battles release the cursor automatically.

Open **F1 or L3 → Camera** to adjust mouse sensitivity, invert Y or restore horizontal stick turning and left-button dragging with **Classic**.

### Fast-forward

Hold **Left Shift** for 2× speed. Open **F1 or L3 → Fast-forward** to choose 1.5×, 2× or 3×, switch between Hold and Toggle, or assign RT/R2 to fast-forward in place of ZR. Opening settings returns to normal speed.

Fast-forward speeds up gameplay and raises audio pitch. Actual speed depends on system performance. Frame interpolation smooths motion at normal speed and pauses at 2× and above.

### Import saves from Citra or Azahar

Close the emulator and save your current progress. Open **F1 → Save backups → Import saves**. Preview a detected profile or choose the emulator’s `sdmc` folder or the original USA save directory. Dagda pairs the cartridge and SD slots from that profile.

**Import and restart** replaces all five slots, including empty ones. The source stays untouched. To undo an import, open **Save backups**, select the previous backup by date and confirm **Restore and restart**.

### Manage mods

Save first. Open **L3 or F1 → Mods → Manage mods**. Choose **Browse with controller** or **Choose file** and select the original archive. Save before choosing **Apply and restart**. A matching ID updates the installed copy. **Uninstall mod** removes a managed package.

The original [Default Godslayer appearance archive](https://gamebanana.com/wips/89786) (`000400000019a200_753a0.7z`) installs through the same picker without extraction. Dagda maps 315 outfit parts to the matching models in the USA game. Four `pl04_210` parts retain their original appearance because their model format differs. Other 7z archives are unsupported.

**In use** shows what loaded this session. Review pending changes and choose **Apply and restart**. If two packages conflict, your previous setup stays in place. Switch one off and retry. For a missing dependency, enable it first. In **Manage mods → Change load order**, select the required package and move it above the one that needs it.

### Optional screen effects

The USA v2 game supports two optional packages in `examples/mods`. Open **F1 or L3 → Mods → Manage mods**, install one ZIP, then choose **Apply and restart**. Choose `Dagda-focus.zip` to reduce edge doubling while keeping the glow, or `Dagda-clear.zip` to remove bloom for a darker picture. Disable the first package before trying the other. Disable both to restore the original lighting.

Thanks to the [community ghosting fix](https://gbatemp.net/threads/shin-megami-tensei-iv-and-iv-a-ghosting-fix.684175/) for the patch locations.

### Russian text and interface

The importer recognizes the `SMT4A_RU_EN_Audio_MOD.zip` edition linked in [issue 6](https://github.com/K1ngst0m/Dagda/issues/6). Use the original ZIP and select Russian text with `--text-locale ru`. Reinstall the same ZIP if you installed it with v0.5.0. Set Movies to Auto for the 22 included Russian-subtitled videos with their English audio. An explicit English or Japanese movie selection overrides these videos. The game keeps its USA v2 code, scripts and DLC. Select Russian separately for the interface and game text under Languages, or use `--ui-locale ru --text-locale ru`. The interface works without the optional game translation.

### RecompLauncher

Easy Setup checks your game files. Choose an optional Dagda mod ZIP or the original Godslayer 7z, or tick a bundled mod to install it. In **Startup**, select **Manage mods** to review packages before playing, or **Safe mode** to skip custom settings, mods and Japanese resources. Switch back to **Play** for normal startup.

The launcher and F1 share language, display and sound settings. **Follow Launcher** opens full screen in Big Picture. Press L3 and choose **Quit game** to return to the library.

When RecompLauncher provides an achievement list, Dagda reports new milestones as you play. Loading an existing save skips past milestones. Mods that change gameplay put the session in Casual mode.

### Display and texture packs

The PC interface renders at the window’s pixel density. Eligible 3D materials use up to 16× anisotropic filtering. In **F1 → Display preset**, Native HD skips post-processing. Handheld LCD and Retro CRT use 1.1× brightness compensation and leave UI and text sharp. Open **Custom** to set the filter, brightness, sharpness and three independent layers. UI and text includes both game HUD and PC controls.

Drop a Citra or Azahar texture ZIP or folder onto the game window, or select it in RecompLauncher’s **Easy Setup → HD Texture Pack**. Keep all numbered Google Drive ZIPs in one folder and select any part. If you extracted the parts separately, keep their numbered folders together.

Press **F1** or **L3** and open **Mods → Texture Packs** to install, update or uninstall a pack. Open **Texture Categories** to choose which artwork to replace. SMTIVAHD defaults to all categories except backgrounds. If **Fonts** shows 7 instead of 14, choose **Update Texture Pack** with both ZIPs present. Save your game before applying changes and restarting.

One installed pack can be active at a time. When all are off, Dagda uses the existing `mods/000400000019A200/textures` folder and `[textures]` settings in `profile.toml`.

The game caches decoded UI sheets and generated language fonts under `cache/` in your data directory. You can remove this directory with the game closed. The next launch rebuilds it from your game and enabled mods.

To record a session, use `--data DIR --record NEW_FILE` with a separate copy of your saves. Play back from the same starting saves with `--raw-replay NEW_FILE`. Recording includes the game clock and button inputs, including name entry. Existing files are never overwritten.

### Recovering from a graphics crash

If the game closes unexpectedly during startup, launch it again. After an interrupted start with shared Vulkan, the next interactive launch tries a separate Vulkan device. If that start also fails, the game can try software rendering. Your saved graphics settings stay unchanged.

To request the separate device directly, set the environment variable `MIDO_RENDERER=upload`. In Steam on Linux, enter `MIDO_RENDERER=upload %command%` in Launch Options. Remove the override to restore automatic selection. As a last resort, `MIDO_RENDERER=software` runs at 1×. Slow systems may skip pictures and stretch or briefly repeat audio while rendering catches up.

### Reporting a problem

To [report a bug](https://github.com/K1ngst0m/Dagda/issues/new?template=bug.yml), capture one run with the same settings and mods.

- **RecompLauncher** — Select **Launch → Diagnostics → On** in game settings, then press **Play**. For a setup failure, tick **Create a setup diagnostic ZIP** during Easy Setup instead.
- **Standalone or Steam** — Add `--diagnose` to your usual launch arguments. For example, use `.\dagda.exe --diagnose` on Windows or `./dagda --diagnose` on Linux.

Reproduce the problem and quit. The diagnostics folder opens automatically on desktop. You can also select **Open Diagnostic Reports** in RecompLauncher or run `--logs` in standalone mode. After a crash, relaunch to find the interrupted run. Turn off Diagnostics or remove the flag when done. The ZIP under **diagnostics** includes local session events, selected technical settings and runtime counters. It excludes raw commands, personal paths, saves and game files. Review it before attaching it to your issue. Nothing is uploaded automatically.

Run `dagda --logs` to open the report folder, even if the game never reaches the title screen. On Windows you can also open `%APPDATA%\Mido\reports\Dagda`. On Linux use `$XDG_DATA_HOME/Mido/reports/Dagda` (normally `~/.local/share/Mido/reports/Dagda`).

The error dialog offers **Open logs** and **Copy report**. For a sudden exit, look for the session at the time of the failure. The next launch marks an unfinished session as `interrupted`. A forced exit can also leave that marker. A failure before the program starts can leave no report.

If you cannot generate a ZIP, describe the problem and include your OS, build and launch method. Reports stay local. The game keeps up to ten recent logs, each limited to 32 KiB. Please keep game files and saves private.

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
- Test the remaining DLC quests and rewards.
- Test on Windows PCs, Steam Deck, and Apple Silicon Macs.

## Building from Source

Clone with `--recurse-submodules` or run `git submodule update --init` to get the pinned [Mido](https://github.com/K1ngst0m/Mido) engine.

### Linux
Requires Rust 1.95+. The build script uses bundled SDL3 with CMake and falls back to system SDL3 if CMake is unavailable.

```bash
./scripts/build.sh
# Portable glibc 2.35 build (via Podman):
./scripts/build-linux.sh
```

### Linux ARM64 (experimental)

Build on ARM64 Linux with the dependencies in `engine/scripts/linux-packages.txt`. For cross-compilation on Debian or Ubuntu, install the ARM64 versions of the development libraries, `gcc-aarch64-linux-gnu` and `g++-aarch64-linux-gnu`. The output is a Linux tarball.

```sh
rustup target add aarch64-unknown-linux-gnu
./scripts/build-linux-arm64.sh
python3 scripts/package.py linux target/aarch64-unknown-linux-gnu/release/dagda --arm64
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
./engine/scripts/test.sh
python3 scripts/package.py --help
```

## License

MIT. See [LICENSE](LICENSE) and third-party notices in `vendor/` and `engine/vendor/`.
