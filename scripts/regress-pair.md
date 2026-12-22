# Testing a shared engine change

Keep before-build binaries for each game. Build the candidate on Dagda main, then check out that commit under Masakado's `engine/` and build Masakado. Use `./scripts/build.sh` in each repository. From the Dagda root, the examples below use absolute paths for both binaries and private inputs.

```sh
CMAKE="$PWD/scripts/cmake-sdl" cargo test --locked --release -p dagda-host -p dagda --features dagda/bundled-sdl
(cd "$MASAKADO" && CMAKE="$PWD/engine/scripts/cmake-sdl" cargo test --locked --release --features bundled-sdl)
python3 scripts/regress-pair.py \
  --iv "$IV_BEFORE" "$MASAKADO/target/release/masakado" "$IV_ROM" "$IV_FIXTURE" \
  --iva "$IVA_BEFORE" "$PWD/target/release/dagda" "$IVA_ROM" "$IVA_FIXTURE"
```

Each private fixture needs a matching `user/` tree with cartridge saves and a raw HID `inputs.txt` beginning with its clock. Use a 5,250-frame IV route through Camp and combat, and a 5,100-frame Apocalypse route that loads a character and reaches the field. Check that the route reaches the expected scene when preparing a new fixture. The runner checks title IDs before starting either game. It compares traces, instruction counts, audio, captures and both save trees, and checks the source saves after the run. Keep ROMs, recordings and saves outside Git.

- The default runs console diagnostics. Add `--native` for the headless single-screen view and optionally `--iva-profile examples/mods/training.toml` for the bundled Apocalypse rules.
- Add `--desktop` instead for shared Vulkan through real SDL windows on an isolated display. Use the same display settings for both binaries. This mode disables pacing for bounded replays and checks the actual presenter, so it cannot measure latency or audio quality. For allocation failures also exercise the failing allocation, verify a single clean fallback and check that menu interaction prevents restarts.
- For startup or timing changes, separately test normal-speed playback with and without interpolation, then test on the target hardware. Compare work and late frames without captures. For backup changes include interruption, cancellation, restore and a cold read of each slot format.

A shared behavior change may intentionally change output. Inspect each affected scene, explain the expected change and retain the comparisons for unrelated state.
