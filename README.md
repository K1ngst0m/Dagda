# SMT IV Apocalypse

Development preview for the USA v2 game. Supply your decrypted .3ds or .cci file. No game data is included. The single-screen UI is still being developed. A complete playthrough has yet to be verified. Keep a separate copy of your saves.

Launch the program and choose your game, or run `smt4a --game PATH`. Use `--verify` to check the game and any enabled packages. F1 or left stick opens PC settings and remapping. Hold F2 to see the scene beneath a menu. WASD moves, arrows navigate, Enter confirms, Esc cancels, Tab opens Camp, I uses X, Q/E use L/R, F starts, R selects and M or the right stick button opens Mapper once unlocked. Click a row to select it and again to confirm. Use the arrows to change floors, WASD to pan, Enter to zoom, I for the goal, Tab for your position and Esc to return. You can also click the minimap and its controls. F9 mutes, F11 toggles fullscreen and left Shift fast-forwards. Controller support uses SDL. A Vulkan-capable driver is recommended.

Data lives in RecompLauncher's data directory, otherwise under smt4a in XDG data, AppData or Application Support. Use `--data DIR` for a separate profile. Keep `user/savedata` and `user/extdata` together. Existing saves are backed up before interactive play. Use `--list-backups`, `--backup` or `--restore ID` while the game is closed.

Pass `--profile examples/mods/profile.toml` to try the bundled examples in a separate data directory. They change text, clothing and battle payouts. The separate training profile in the same directory changes experience and MP costs. Use `--profile examples/mods/training.toml` to try it. Place your own `profile.toml` and package folders in the data directory for automatic loading. Use `--safe-mode` to skip packages and load default settings. Only install mods from trusted sources.

Build with Rust 1.95 or newer and SDL3 using `./scripts/build.sh`. Use `--features bundled-sdl` to compile SDL with CMake. Run `cargo test --locked -p smt4a` for unit tests. See `scripts/package.py --help` to stage a distribution.
