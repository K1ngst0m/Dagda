#!/usr/bin/env bash
# Cross-build from Linux using a MinGW-w64 compiler and the Rust GNU target.
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
host=x86_64-w64-mingw32
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target/windows}"
mkdir -p "$CARGO_TARGET_DIR"
out=$(realpath "$CARGO_TARGET_DIR")
# win32-thread MinGW packages may omit the static POSIX library. A source
# build is optional, stays in target and never needs a system install.
if [[ -n "${WINPTHREADS_SOURCE:-}" ]]; then
    source_dir=$(realpath "$WINPTHREADS_SOURCE")
    prefix="$out/winpthreads"
    mkdir -p "$prefix/build"
    (
        cd "$prefix/build"
        "$source_dir/configure" --host="$host" --disable-shared --enable-static --prefix="$prefix"
        make -j"${CARGO_BUILD_JOBS:-2}" install
    )
    archive="$prefix/lib/libwinpthread.a"
else
    archive=$("$host-gcc" -print-file-name=libwinpthread.a)
fi
if [[ ! -f "$archive" ]]; then
    echo 'Install static winpthreads or set WINPTHREADS_SOURCE to a clean mingw-w64-libraries/winpthreads source directory.' >&2
    exit 1
fi
icon="$out/dagda-icon.o"
"$host-windres" -I "$PWD/scripts" "$PWD/scripts/dagda.rc" -O coff -o "$icon"
export CMAKE="$PWD/scripts/cmake-sdl"
cargo +stable rustc --locked --release --features bundled-sdl --target "$target" --bin dagda "$@" -- -L "native=$(dirname "$archive")" -C "link-arg=$icon"
exe="$out/$target/release/dagda.exe"
imports=$("$host-objdump" -p "$exe" | awk '/DLL Name:/ {print $3}')
if grep -Eiq '^(libwinpthread|libgcc|libstdc[+][+]|SDL3).*\.dll$' <<<"$imports"; then
    printf 'Unexpected runtime dependency in %s\n%s\n' "$exe" "$imports" >&2
    exit 1
fi
printf '%s\n' "$exe"
