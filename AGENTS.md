# Dagda and Masakado

Reuse first, with game quality taking priority. Dagda main owns the engine used by both games. Masakado pins a Dagda commit in its engine submodule. Keep one implementation for a shared failure or invariant. Before editing, trace both callers and read the corresponding Masakado code at its actual pin.

## Where changes belong

- Put shared desktop, Vulkan presentation, audio clocks, backup transactions, artwork sampling, localization and mod formats in `vendor/dagda-host/src`. Use the existing Zakuro crates for guest CPU, GPU and filesystem work. Keep SDL build fixes in Dagda's `scripts`.
- The three files `vendor/dagda-host/adapters/{framework.rs,textures/library.rs,pack_menu.rs}` are compiled by both games against title-specific types. Keep game-independent behavior in the library. Avoid taking a new dependency on private frontend source files.
- Keep ROM addresses, hook bindings, save slot formats, art direction, layout, and per-device defaults with the game that owns them. Prefer a small parameter or adapter when behavior differs. If sharing hurts fidelity, interaction, stability or performance, keep the smallest necessary part separate. Record the concrete difference and a test or capture that would reveal a regression. Avoid speculative abstractions for a single caller.

## How to verify and deliver

1. Start with targeted tests. For a shared change build both frontends against the same candidate commit, including the host library tests. Test each game against its own previous build and private save copy. See [the paired checks](scripts/regress-pair.md).
2. Match the test to the risk. Desktop startup and presentation require actual SDL windows. Use live input for input changes and check stable frame times and audio on the target device for pacing changes. Keep intentional game-specific differences. Avoid replaying a full route for every small edit.
3. Integrate shared work on Dagda main. Test the exact pin from Masakado and record the gitlink there. When publication is authorized, publish the Dagda commit first and verify it is reachable from upstream main before publishing Masakado. Report untested platforms and local-only pins explicitly.
