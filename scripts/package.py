#!/usr/bin/env python3
"""Stage only host files. Game data, user paths, caches and test fixtures stay outside."""
import argparse
import hashlib
import json
import plistlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
# Cargo.toml is the single version source for archive names and bundle metadata.
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]

def notices(folder, target):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target, "--features", "bundled-sdl"], cwd=ROOT))
    with (folder / "NOTICES.txt").open("w", encoding="utf-8") as out:
        print((ROOT / "engine/vendor/zakuro-gpu/shaders/NOTICES.txt").read_text(encoding="utf-8"), file=out)
        sdk = ROOT / "vendor/recomp-achievements"
        for part in (".", "third_party/cjson", "third_party/rcheevos"):
            print("Recomp Achievements", part, file=out)
            print((sdk / part / "LICENSE").read_text(encoding="utf-8"), file=out)
        print("Dagda Menu, a subset of Noto Sans SC", file=out)
        print((ROOT / "engine/vendor/LICENSE-menu-font").read_text(encoding="utf-8"), file=out)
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
        h = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
        sha = h.hexdigest()
    file.with_name(file.name + ".sha256").write_text(f"{sha}  {file.name}\n")
    print(file, sha)

def macos_minimum(path, dylib, otool="otool"):
    """Require arm64 code whose runtime dependencies ship with the OS."""
    info = subprocess.check_output([otool, "-arch", "arm64", "-l", path], text=True)
    versions = []
    for command in info.split("Load command ")[1:]:
        fields = dict(line.strip().split(None, 1) for line in command.splitlines()
                      if len(line.strip().split(None, 1)) == 2)
        if fields.get("cmd") in ("LC_LOAD_DYLIB", "LC_LOAD_WEAK_DYLIB", "LC_REEXPORT_DYLIB"):
            name = fields["name"].split(" (offset")[0]
            if not name.startswith(("/System/Library/", "/usr/lib/")):
                raise ValueError(f"{path} depends on unbundled library {name}")
        if fields.get("cmd") == "LC_BUILD_VERSION" and fields.get("platform") in ("1", "macos", "MACOS"):
            versions.append(tuple(map(int, fields["minos"].split("."))))
    kind = "LC_ID_DYLIB" if dylib else "LC_MAIN"
    if not versions or kind not in info:
        raise ValueError(f"Expected an arm64 macOS {'dylib' if dylib else 'executable'} at {path}")
    return max(versions)


def macos_bundle(tree, binary, driver, license_file, otool="otool"):
    minimum = max(macos_minimum(binary, False, otool), macos_minimum(driver, True, otool))
    app = tree / "Dagda.app"
    contents = app / "Contents"
    exe = contents / "MacOS/dagda"
    lib = contents / "Frameworks/libMoltenVK.dylib"
    for src, dest in ((binary, exe), (driver, lib)):
        dest.parent.mkdir(parents=True)
        shutil.copyfile(src, dest)
        dest.chmod(0o755)
    shutil.copyfile(license_file, tree / "LICENSE-MoltenVK")
    resources = contents / "Resources"
    resources.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(ROOT / "scripts/dagda.icns", resources / "dagda.icns")
    with (contents / "Info.plist").open("wb") as out:
        plistlib.dump({
            "CFBundleName": "Dagda",
            "CFBundleIdentifier": "io.github.k1ngst0m.dagda",
            "CFBundleExecutable": exe.name,
            "CFBundleIconFile": "dagda.icns",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": VERSION.split("-")[0],
            "CFBundleVersion": "1",
            "LSMinimumSystemVersion": ".".join(map(str, minimum)),
            "NSHighResolutionCapable": True,
            "LSApplicationCategoryType": "public.app-category.role-playing-games",
        }, out)
    return app


def sign_macos(app, tmp):
    entitlements = tmp / "jit.plist"
    with entitlements.open("wb") as out:
        plistlib.dump({"com.apple.security.cs.allow-jit": True}, out)
    sign = ["codesign", "--force", "--sign", "-", "--timestamp=none"]
    subprocess.run([*sign, app / "Contents/Frameworks/libMoltenVK.dylib"], check=True)
    subprocess.run([*sign, "--entitlements", entitlements, app], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)


def package():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("platform", choices=("windows", "linux", "macos"))
    p.add_argument("binary", type=Path)
    p.add_argument("--fonts", type=Path, help="Directory containing DejaVuSans.ttf and DejaVuSans-Bold.ttf")
    p.add_argument("--font-license", type=Path)
    p.add_argument("--moltenvk", type=Path, help="Apple Silicon libMoltenVK.dylib")
    p.add_argument("--moltenvk-license", type=Path)
    p.add_argument("--appimage", action="store_true")
    p.add_argument("--arm64", action="store_true", help="Package an ARM64 Linux binary")
    p.add_argument("--mod-guide", type=Path, help="Include the mod author guide in the archive")
    args = p.parse_args()
    win = args.platform == "windows"
    mac = args.platform == "macos"
    if mac and not (args.moltenvk and args.moltenvk_license):
        p.error("Provide MoltenVK and its license together for macOS")
    if args.appimage and (win or mac):
        p.error("AppImage is a Linux distribution format")
    if args.arm64 and (args.platform != "linux" or args.appimage):
        p.error("--arm64 packages a Linux tar.gz")
    if bool(args.fonts) != bool(args.font_license):
        p.error("Provide the font directory and its license together")
    with args.binary.open("rb") as stream:
        if not mac and not stream.read(4).startswith(b"MZ" if win else b"\x7fELF"):
            p.error("Binary and platform disagree")
    target, suffix = {
        "macos": ("aarch64-apple-darwin", "macOS-arm64"),
        "linux": ("x86_64-unknown-linux-gnu", "Linux-x64"),
        "windows": ("x86_64-pc-windows-gnu", "Windows-x64"),
    }[args.platform]
    if args.arm64:
        target, suffix = "aarch64-unknown-linux-gnu", "Linux-arm64"
    stem = f"Dagda-{VERSION}-{suffix}"
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as tmp:
        tree = Path(tmp) / stem
        tree.mkdir()
        if mac:
            exe = macos_bundle(tree, args.binary, args.moltenvk, args.moltenvk_license)
        else:
            exe = tree / ("dagda.exe" if win else "dagda")
            shutil.copy2(args.binary, exe)
            strip = shutil.which("x86_64-w64-mingw32-strip" if win else
                                 "aarch64-linux-gnu-strip" if args.arm64 else "strip")
            if strip:
                subprocess.run([strip, "--strip-debug", exe], check=True)
        for doc in ("LICENSE","README.md","engine/vendor/LICENSE-zakuro","engine/vendor/LICENSE-uprising"):
            shutil.copy(ROOT / doc, tree)
        if win:
            shutil.copy(ROOT / "engine/vendor/LICENSE-winpthreads", tree)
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
            dest = exe / "Contents/Resources/fonts" if mac else tree / "fonts"
            dest.mkdir(parents=True)
            shutil.copy(args.fonts/"DejaVuSans.ttf",dest/"Regular.ttf")
            shutil.copy(args.fonts/"DejaVuSans-Bold.ttf",dest/"Bold.ttf")
            shutil.copy(args.font_license,dest/"LICENSE")
        manifest=json.loads((ROOT/"recomplauncher.json").read_text())
        def write_manifest(program):
            manifest["start"]["program"]=[program]
            manifest["prepare"]["program"]=[program]
            (tree/"recomplauncher.json").write_text(json.dumps(manifest,indent=2)+"\n")
        write_manifest(exe.name)
        if mac:
            sign_macos(exe, Path(tmp))
        if win or mac:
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
            file=DIST/"Dagda-x86_64.AppImage"
            write_manifest(file.name)
            (tree/"AppRun").symlink_to("dagda")
            (tree/"dagda.desktop").write_text("[Desktop Entry]\nType=Application\nName=Dagda\nExec=dagda %f\nIcon=dagda\nCategories=Game;RolePlaying;\nTerminal=false\n")
            shutil.copyfile(ROOT / "scripts/dagda.svg", tree / "dagda.svg")
            subprocess.run(["appimagetool","--no-appstream",tree,file],check=True)
            digest(file)
if __name__=="__main__":
    package()
