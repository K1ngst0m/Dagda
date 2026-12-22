# Dagda

Read [Mido’s shared rules](engine/AGENTS.md) and check the pinned commit at `engine/`. To initialize or migrate, run `git submodule sync && git submodule update --init`. Look for existing code in Mido first. Fix common behavior once in K1ngst0m/Mido, publish there first when authorized, then pin the tested commit here. Test both games on a shared change. Keep each game’s release independent.

Keep game-specific hooks, slot formats, controls and layouts here. Prefer small adapters where sharing compromises accuracy, stability, performance or art direction. Record the reason with a focused test. Use `./engine/scripts/test.sh` for local checks and `python3 engine/scripts/regress-pair.py --help` for private replays.
