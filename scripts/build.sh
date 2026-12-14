#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# The Vulkan presenter can acquire swapchain images out of order. Use
# the same per-image semaphore fix as the Linux and Windows packages.
if [[ $(uname -s) == Linux ]] && command -v cmake >/dev/null; then
    export CMAKE="$PWD/scripts/cmake-sdl"
    set -- --features bundled-sdl "$@"
fi
cargo build --locked --release "$@"
