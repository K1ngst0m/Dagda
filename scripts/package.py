#!/usr/bin/env python3
"""Stage only host files. Game data, user paths, caches and test fixtures stay outside."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"

def notices(folder, target):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target, "--features", "bundled-sdl"], cwd=ROOT))
    with (folder / "NOTICES.txt").open("w", encoding="utf-8") as out:
        for pkg in sorted(metadata["packages"], key=lambda p: p["name"]):
            if not pkg["source"]:
                continue
            print(pkg["name"], pkg["version"], pkg["license"], file=out)
            path = Path(pkg["manifest_path"]).parent
            for name in sorted(path.iterdir()):
                if name.is_file() and name.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
                    print(name.name, name.read_text(errors="replace"), file=out)
            if pkg["name"] == "sdl3-src":
                print((path / "SDL/LICENSE.txt").read_text(), file=out)

def digest(file):
    with file.open("rb") as stream:
        sha = hashlib.file_digest(stream, "sha256").hexdigest()
    file.with_name(file.name + ".sha256").write_text(f"{sha}  {file.name}\n")
    print(file, sha)

def package():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("platform", choices=("windows", "linux"))
    p.add_argument("binary", type=Path)
    p.add_argument("--fonts", type=Path, help="Directory containing DejaVuSans.ttf and DejaVuSans-Bold.ttf")
    p.add_argument("--font-license", type=Path)
    p.add_argument("--appimage", action="store_true")
    p.add_argument("--mod-guide", type=Path, help="Include the mod author guide in the archive")
    args = p.parse_args()
    win = args.platform == "windows"
    if args.appimage and win:
        p.error("AppImage is a Linux distribution format")
    if bool(args.fonts) != bool(args.font_license):
        p.error("Provide the font directory and its license together")
    with args.binary.open("rb") as stream:
        if not stream.read(4).startswith(b"MZ" if win else b"\x7fELF"):
            p.error("Binary and platform disagree")
    target = "x86_64-pc-windows-gnu" if win else "x86_64-unknown-linux-gnu"
    stem = "SMT4A-0.1.0-preview-" + ("Windows" if win else "Linux") + "-x64"
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as tmp:
        tree = Path(tmp) / stem
        tree.mkdir()
        exe = tree / ("smt4a.exe" if win else "smt4a")
        shutil.copy2(args.binary, exe)
        strip = shutil.which("x86_64-w64-mingw32-strip" if win else "strip")
        if strip:
            subprocess.run([strip, "--strip-debug", exe], check=True)
        for doc in ("LICENSE","README.md","vendor/LICENSE-zakuro","vendor/LICENSE-uprising"):
            shutil.copy(ROOT / doc, tree)
        if args.mod_guide:
            shutil.copyfile(args.mod_guide, tree / "MODDING.md")
        notices(tree, target)
        for source in (ROOT / "examples").rglob("*"):
            if source.suffix not in (".toml", ".rhai") or source.is_symlink():
                continue
            out = tree / source.relative_to(ROOT)
            out.parent.mkdir(exist_ok=True,parents=True)
            shutil.copy(source, out)
        if args.fonts:
            dest=tree / "fonts"
            dest.mkdir()
            shutil.copy(args.fonts/"DejaVuSans.ttf",dest/"Regular.ttf")
            shutil.copy(args.fonts/"DejaVuSans-Bold.ttf",dest/"Bold.ttf")
            shutil.copy(args.font_license,dest/"LICENSE")
        manifest=json.loads((ROOT/"recomplauncher.json").read_text())
        def write_manifest(program):
            manifest["start"]["program"]=[program]
            (tree/"recomplauncher.json").write_text(json.dumps(manifest,indent=2)+"\n")
        write_manifest(exe.name)
        if win:
            file=DIST/(stem+".zip")
            with zipfile.ZipFile(file,"w",compression=zipfile.ZIP_DEFLATED) as z:
                for child in sorted(tree.rglob("*")):
                    if child.is_file():
                        z.write(child,child.relative_to(tree))
        else:
            file=DIST/(stem+".tar.gz")
            with tarfile.open(file,"w:gz") as tar:
                tar.add(tree,arcname=stem)
        digest(file)
        if args.appimage:
            file=DIST/"SMT4A-x86_64.AppImage"
            write_manifest(file.name)
            (tree/"AppRun").symlink_to("smt4a")
            (tree/"smt4a.desktop").write_text("[Desktop Entry]\nType=Application\nName=SMT IV Apocalypse\nExec=smt4a %f\nIcon=smt4a\nCategories=Game;RolePlaying;\nTerminal=false\n")
            (tree/"smt4a.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path d="M4 18L18 4H124V110L110 124H4Z" fill="#001624"/><path d="M12 28H41M12 100H41M26 28V100M51 26L80 101L111 26" stroke="#a5f1ff" stroke-width="11" fill="none"/></svg>')
            subprocess.run(["appimagetool","--no-appstream",tree,file],check=True)
            digest(file)
if __name__=="__main__":
    package()
