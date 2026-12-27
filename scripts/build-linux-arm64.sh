#!/usr/bin/env bash
# Build for ARM64 Linux, natively or cross-compiled from x86_64 Debian/Ubuntu.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ! -x engine/scripts/cmake-sdl ]]; then
    echo 'Run git submodule sync && git submodule update --init first.' >&2
    exit 1
fi
target=aarch64-unknown-linux-gnu
if [[ $(uname -m) != aarch64 ]]; then
    command -v aarch64-linux-gnu-gcc >/dev/null || { echo 'Missing aarch64-linux-gnu-gcc' >&2; exit 1; }
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
    export PKG_CONFIG_ALLOW_CROSS=1
    export PKG_CONFIG_LIBDIR=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig
fi
export CMAKE="$PWD/engine/scripts/cmake-sdl"
exec cargo build --locked --release --target "$target" --features bundled-sdl "$@"
