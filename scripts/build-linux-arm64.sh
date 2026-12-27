#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ! -x engine/scripts/build-linux-arm64.sh ]]; then
    echo 'Run git submodule sync && git submodule update --init first.' >&2
    exit 1
fi
exec engine/scripts/build-linux-arm64.sh "$@"
