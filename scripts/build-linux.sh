#!/usr/bin/env bash
# Native x86-64, glibc 2.35 build environment. No game, user data or Git credentials are mounted.
set -euo pipefail
cd "$(dirname "$0")/.."
toolchain=$(rustc +stable --print sysroot)
cache=${CARGO_HOME:-"$HOME/.cargo"}
out="$PWD/target/linux"
mkdir -p "$out"
cargo +stable fetch --locked --target x86_64-unknown-linux-gnu
podman build -t localhost/dagda-build:22.04 -f scripts/Containerfile scripts
mounts=()
for source in scripts src smt vendor profiles examples Cargo.lock Cargo.toml build.rs; do
    mounts+=(-v "$PWD/$source:/src/$source:ro")
done
podman run --rm --network=none "${mounts[@]}" -v "$out:/out:rw" -v "$toolchain:/toolchain:ro" \
  --env CARGO_BUILD_JOBS --env RAYON_NUM_THREADS \
  -v "$cache/registry:/root/.cargo/registry:ro" -e CARGO_TARGET_DIR=/out localhost/dagda-build:22.04 "$@"
