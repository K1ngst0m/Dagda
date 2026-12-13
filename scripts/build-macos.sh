#!/bin/bash
# Create a locally signed Apple Silicon bundle using the MoltenVK release dylib.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(uname -s) != Darwin || $(uname -m) != arm64 ]]; then
    echo "Run on Apple Silicon with Xcode command line tools installed." >&2
    exit 1
fi
if [[ $# -lt 2 || ! -f "$1" || ! -f "$2" ]]; then
    echo "Usage: $0 /path/to/libMoltenVK.dylib /path/to/MoltenVK/LICENSE [package options]" >&2
    exit 2
fi
for tool in codesign otool cmake cargo python3; do
    command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }
done
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
target=aarch64-apple-darwin
cargo build --locked --release --target "$target" --features bundled-sdl
python3 scripts/package.py macos "$CARGO_TARGET_DIR/$target/release/dagda" \
    --moltenvk "$1" --moltenvk-license "$2" "${@:3}"
