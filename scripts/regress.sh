#!/usr/bin/env bash
# Run on isolated copies, including slot metadata and title ExtData.
set -euo pipefail
project=$(cd "$(dirname "$0")/.." && pwd)
game=$(realpath "${1:?Pass a decrypted .3ds or .cci file}")
sessions=$(realpath "${2:-$project/../sessions}")
output=${3:-$project/../runs/native}
bin=${DAGDA_BINARY:-${SMT4A_BINARY:-$project/target/release/dagda}}
# An optional executable can schedule each replay independently.
runner=()
runner_path=${DAGDA_RUNNER:-${SMT4A_RUNNER:-}}
if [[ -n "$runner_path" ]]; then runner=("$(realpath "$runner_path")"); fi
mkdir -p "$output"
base=$(mktemp -d "$(realpath "$output")/regression.XXXXXXXX")
echo "$base"
cp "$bin" "$base/dagda"
sha256sum "$base/dagda" > "$base/binary.sha256"
run_one() (
  name=$1
  dir=$base/$name
  original=$sessions/$name
  mkdir "$dir"
  cp -a "$original/data-start" "$dir/data"
  test ! -d "$dir/data/mods"
  export XDG_DATA_HOME=$dir/xdg XDG_CACHE_HOME=$dir/cache XDG_CONFIG_HOME=$dir/config HOME=$dir/home
  mkdir -p "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$HOME"
  export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-2}
  frames=$(awk 'END {print $1+150}' "$original/inputs.txt")
  "${runner[@]}" "$base/dagda" --game "$game" --data "$dir/data" --headless --console --frames "$frames" \
    --replay "$original/inputs.txt" --dump "60,120,180,240,260,300,360,400,500,600,720,770,800,860,875,900,940,980,1000,1040,1100,1250,1600,2000,2500,3000,4000,5000,6000,$frames" >"$dir/log" 2>&1
  grep -q "^completed=$frames direct_instructions=[1-9]" "$dir/log"
  (cd "$dir/data/captures"; sha256sum --check "$project/scripts/golden/$name.sha256") >"$dir/screens.log"
  grep '^completed=' "$dir/log" >"$dir/counters"
  case "$name" in
    g1-opening) fault=31294;;
    g2-boss) fault=0;;
    g3-chapter) fault=173517;;
  esac
  if ((fault)); then
    grep -q 'unmapped=1$' "$dir/counters"
    grep -q "^frame $fault: unmapped page$" "$dir/log"
    grep -q 'access to unmapped guest address 0x00000000' "$dir/log"
  else
    grep -q 'unmapped=0$' "$dir/counters"
  fi
  diff -r "$original/data/user" "$dir/data/user" >"$dir/save.diff"
  (cd "$dir/data/user"; find . -type f -print0 | sort -z | xargs -0 sha256sum) >"$dir/saves.sha256"
  echo "$name MATCH $frames" | tee "$dir/result"
)
failed=0
# Keep the longest route in its own lane. Wait for specific children
# so that a failed route cannot mask the result of a shorter sibling.
run_one g2-boss &
boss=$!
for name in g3-chapter g1-opening; do
  run_one "$name" &
  wait "$!" || failed=1
done
wait "$boss" || failed=1
if ((failed));then echo "FAILED" >"$base/result";exit 1;fi
echo "PASS" >"$base/result"
