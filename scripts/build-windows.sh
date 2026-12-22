#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
exec bash "$PWD/engine/scripts/windows-common.sh" dagda "$@"
