#!/usr/bin/env python3
"""Compare both games on isolated copies of private replay fixtures."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def tree(path):
    if not path.is_dir():
        raise RuntimeError(f"Missing directory {path}")
    return {str(p.relative_to(path)): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in sorted(path.rglob("*")) if p.is_file()}


def validate_fixture(game, fixture):
    title = {"iv": "00040000000E5C00", "iva": "000400000019A200"}[game]
    saves = fixture / "user" / "savedata" / title
    if not any(path.stat().st_size for path in saves.glob("sdds4game[12].sav")):
        raise ValueError(f"{game} fixture {fixture} needs a cartridge save for {title}")
    with (fixture / "inputs.txt").open() as tape:
        if not re.fullmatch(r"clock [0-9]+", tape.readline().strip()):
            raise ValueError(f"{game} replay has no fixed clock")


def run(game, binary, rom, fixture, frames, shots, dest, flags, desktop):
    dest.mkdir()
    shutil.copytree(fixture / "user", dest / "user")
    args = [binary, "--game", rom, "--data", dest, "--resolution", "2",
            "--aspect", "16:10", "--raw-replay", fixture / "inputs.txt",
            "--frames", str(frames), "--trace", "--dump", shots, *flags]
    env = os.environ.copy()
    for key in ("RL_SESSION", "RL_ACH_TEST", "RECOMPLAUNCHER_DATA"):
        env.pop(key, None)
    if desktop:
        # Compare every frame through SDL. Timing is a separate real-time test.
        env.update(DAGDA_BENCHMARK="1", MASAKADO_UNPACED="1")
    else:
        args.append("--headless")
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, errors="replace", env=env)
    if result.returncode:
        raise RuntimeError(result.stdout[-1500:])
    counters = dict(re.findall(r"(\w+)=(\w+)", result.stdout))
    if counters.get("completed") != str(frames) or counters.get("unmapped") != "0":
        raise RuntimeError(result.stdout[-900:])
    if desktop:
        presenters = re.findall(r"^presentation=(.*)$", result.stdout, re.M)
        if presenters != ["shared-vulkan"] or counters.get("presented") != str(frames):
            raise RuntimeError(f"{game} expected {frames} shared Vulkan presents\n{result.stdout[-1300:]}")
        if game == "iv" and int(counters.get("shared_frames", "0")) == 0:
            raise RuntimeError("IV never composed a shared frame")
    captures = tree(dest / "captures")
    prefixes = ("top", "bottom") if "--console" in flags else ("screen",)
    for tick in shots.split(","):
        for name in prefixes:
            if f"{name}-{tick}.ppm" not in captures:
                raise RuntimeError(f"Missing {name} capture at {tick}")
    checks = {"screens": captures, "saves": tree(dest / "user")}
    if game == "iv":
        checks["audio"] = counters["pcm_sha256"]
        checks["direct"] = counters["direct"]
        checks["interpreted"] = counters["interpreted"]
        files = ["trace.tsv"]
    else:
        checks["direct"] = counters["direct_instructions"]
        files = ["state.jsonl", "audio.tsv"]
    for name in files:
        data = (dest / name).read_bytes()
        if not data:
            raise RuntimeError(f"Empty {name}")
        checks[name] = hashlib.sha256(data).hexdigest()
    return checks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for game in ("iv", "iva"):
        parser.add_argument(f"--{game}", nargs=4, metavar=("BEFORE", "AFTER", "GAME", "FIXTURE"),
                            type=Path, required=True, help="Fixture contains inputs.txt and user/")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--desktop", action="store_true", help="Compare shared Vulkan on a private SDL display")
    mode.add_argument("--native", action="store_true", help="Compare single-screen runs")
    parser.add_argument("--iva-profile", type=Path, help="Use a shared manual Dagda profile")
    args = parser.parse_args()
    for game in ("iv", "iva"):
        validate_fixture(game, getattr(args, game)[3])
    for game, frames, shots in (("iv", 5250, "1960,3340,5250"), ("iva", 5100, "1700,3600,4880")):
        old, new, rom, fixture = [p.resolve(strict=True) for p in getattr(args, game)]
        flags = [] if args.native or args.desktop else ["--console"]
        if game == "iva" and args.iva_profile:
            flags += ["--profile", args.iva_profile.resolve(strict=True)]
        original = tree(fixture / "user")
        with tempfile.TemporaryDirectory() as tmp:
            runs = [run(game, exe, rom, fixture, frames, shots, Path(tmp) / tag, flags, args.desktop)
                    for tag, exe in (("before", old), ("after", new))]
        if tree(fixture / "user") != original:
            raise RuntimeError(f"{game} fixture changed")
        changed = [k for k in runs[0] if runs[0][k] != runs[1][k]]
        if changed:
            raise RuntimeError(f"{game} differs in {changed}")
        print(game, frames, "desktop frames passed" if args.desktop else "frames passed", ", ".join(runs[0]))


if __name__ == "__main__":
    main()
