#!/usr/bin/env python3
"""Build and verify a universal, per-user AppKit installer in a compressed DMG.

macOS: use the system SDK, codesign and hdiutil.
Cross build: configure CC_* / SDKROOT and put LLVM, rcodesign, hfsprogs
and mozilla/libdmg-hfsplus on PATH. Never mount a foreign filesystem as root.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
APP = "Ekkya Studio.app"
INSTALLER = "Ekkya Studio Installer.app"
NATIVE = platform.system() == "Darwin"
LIPO = shutil.which("lipo") or "llvm-lipo"
OTOOL = shutil.which("otool") or "llvm-otool"


def run(*args):
    subprocess.run(args, check=True)


def compile_installer(source: Path, temp: Path):
    app = source / APP
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    if info.get("CFBundleIdentifier") != "ru.ekkya.Studio":
        raise ValueError("Wrong application")
    version = info["CFBundleShortVersionString"]
    contents = temp / "unsigned" / INSTALLER / "Contents"
    mac = contents / "MacOS"
    resources = contents / "Resources"
    for folder in (mac, resources):
        folder.mkdir(parents=True)
    shutil.copytree(app, resources / APP)
    shutil.copy2(app / "Contents/Resources/Ekkya.icns", resources / "Ekkya.icns")
    info.update(CFBundleName="Ekkya Studio Installer", CFBundleDisplayName="Ekkya Studio Installer",
                CFBundleIdentifier="ru.ekkya.Studio.Installer", CFBundleExecutable="Installer",
                CFBundleVersion=version, NSPrincipalClass="NSApplication")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    locale = resources / "ru.lproj"
    locale.mkdir()
    (locale / "InfoPlist.strings").write_text('"CFBundleDisplayName" = "Установка Ekkya Studio";\n', encoding="utf-16")
    for arch, target in (("x86_64", "x86_64"), ("arm64", "aarch64")):
        cc = os.environ.get("CC_" + target + "_apple_darwin", "clang")
        run(cc, "-arch", arch, "-mmacosx-version-min=13.0", "-fblocks", "-fobjc-arc",
            "-Os", "-Wall", "-Werror", "-framework", "Cocoa", HERE / "Installer.m", "-o", temp / arch)
    run(LIPO, "-create", temp / "x86_64", temp / "arm64", "-output", mac / "Installer")
    (mac / "Installer").chmod(0o755)
    volume = temp / "volume"
    volume.mkdir()
    if NATIVE:
        installer = volume / INSTALLER
        shutil.copytree(contents.parent, installer)
        # The app and GStreamer files live under Resources, where --deep
        # alone doesn't discover all nested code. Sign from the inside out.
        studio = installer / "Contents/Resources" / APP
        studio_resources = studio / "Contents/Resources"
        manifest = json.loads((studio_resources / "bundle-manifest.json").read_bytes())
        for name in manifest["runtime_files"]:
            run("codesign", "--force", "--sign", "-", studio_resources / "Media" / name)
        for name in manifest["binaries"]:
            if name != "presenter":
                run("codesign", "--force", "--sign", "-", studio / "Contents/MacOS" / name)
        for bundle in (studio, installer):
            run("codesign", "--force", "--sign", "-", bundle)
            run("codesign", "--verify", "--deep", "--strict", bundle)
    else:
        run("rcodesign", "sign", "--timestamp-url", "none", contents.parent, volume / INSTALLER)
    return volume, version


def check_signed(bundle: Path):
    root = bundle / "Contents"
    info = plistlib.loads((root / "Info.plist").read_bytes())
    resources = plistlib.loads((root / "_CodeSignature/CodeResources").read_bytes())
    checked = 0
    for name, details in resources["files2"].items():
        if "hash2" in details:
            if hashlib.sha256((root / name).read_bytes()).digest() != details["hash2"]:
                raise ValueError("Resource signature mismatch " + name)
            checked += 1
    media = root / "Resources/Media"
    programs = list((root / "MacOS").iterdir())
    if info["CFBundleIdentifier"] == "ru.ekkya.Studio":
        manifest = json.loads((root / "Resources/bundle-manifest.json").read_bytes())
        if manifest["version"] != info["CFBundleShortVersionString"]:
            raise ValueError("Version mismatch")
        programs += [media / path for path in manifest["runtime_files"]]
    for path in programs:
        if not os.access(path, os.X_OK) or sorted(subprocess.check_output([LIPO, "-archs", path]).split()) != [b"arm64", b"x86_64"]:
            raise ValueError(f"Missing executable or architecture in {path}")
        for arch in ("arm64", "x86_64"):
            commands = subprocess.check_output([OTOOL, "-l", "-arch", arch, path], text=True)
            if "LC_CODE_SIGNATURE" not in commands:
                raise ValueError(f"Missing signature {path}")
            if path.name == "presenter-media-worker" and "@executable_path/../Resources/Media/lib" not in commands:
                raise ValueError("Missing media path")
            for dep in subprocess.check_output([OTOOL, "-L", "-arch", arch, path], text=True).splitlines()[1:]:
                ref = dep.split(" (compatibility version")[0].strip()
                if ref.startswith(("/System/Library/", "/usr/lib/")):
                    continue
                if not ref.startswith("@rpath/") or not ((media / "lib" / Path(ref).name).exists() or path.name == Path(ref).name):
                    raise ValueError(f"Unexpected dependency {ref} for {path}")
    return {"bundle": info["CFBundleIdentifier"], "version": info["CFBundleShortVersionString"],
            "universal_binaries": len(programs), "signed_resources": checked}


def compare(original, extracted):
    def inventory(folder):
        return {p.relative_to(folder): (p.is_dir(), p.stat().st_size if p.is_file() else 0)
                for p in folder.rglob("*")}
    a, b = inventory(original), inventory(extracted)
    if a != b:
        raise ValueError(f"Image inventory differs: {list(a.keys()^b.keys())[:5]}")
    for name, (directory, _) in a.items():
        if directory:
            continue
        with (original / name).open("rb") as first, (extracted / name).open("rb") as other:
            if hashlib.file_digest(first, "sha256").digest() != hashlib.file_digest(other, "sha256").digest():
                raise ValueError(f"Reopened DMG data mismatch: {name}")
    return len(a)


def build(source, output):
    source, output = source.resolve(strict=True), output.absolute()
    if output.exists() or output.is_relative_to(source):
        raise FileExistsError(output)
    output.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as work:
        work = Path(work)
        volume, version = compile_installer(source, work)
        app = volume / INSTALLER / "Contents/Resources" / APP
        results = [check_signed(volume / INSTALLER), check_signed(app)]
        if any(row["version"] != version for row in results):
            raise ValueError("Mismatched installer version")
        dmg = work / "Studio.dmg"
        if NATIVE:
            run("hdiutil", "create", "-format", "UDZO", "-fs", "HFS+", "-volname", "Ekkya Studio",
                "-srcfolder", volume, dmg)
            run("hdiutil", "verify", dmg)
            mount = work / "reopened"
            run("hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mount, dmg)
            try:
                count = compare(volume / INSTALLER, mount / INSTALLER)
            finally:
                run("hdiutil", "detach", mount)
        else:
            raw, reopened = work / "Studio.hfs", work / "verify.hfs"
            size = sum(max(f.stat().st_size,4096) for f in volume.rglob("*"))
            with raw.open("xb") as f:
                f.truncate((size // 1048576 + 96) * 1048576)
            run("mkfs.hfsplus", "-v", "Ekkya Studio", raw)
            run("hfsplus", "-m", "no", raw, "addall", volume)
            run("fsck.hfsplus", "-n", raw)
            run("dmg", "-c", "zlib", "-l", "7", "build", raw, dmg)
            run("dmg", "extract", dmg, reopened)
            run("fsck.hfsplus", "-n", reopened)
            check = work / "reopened"
            check.mkdir()
            subprocess.run(["hfsplus", reopened, "extractall", "/"], cwd=check, check=True)
            count = compare(volume / INSTALLER, check / INSTALLER)
            for name in ("Contents/MacOS/Installer", "Contents/Resources/Ekkya Studio.app/Contents/MacOS/presenter"):
                listing = subprocess.check_output(["hfsplus", reopened, "ls", "/" + INSTALLER + "/" + name.rsplit("/", 1)[0]], text=True)
                if not any(line.startswith("100755") and line.endswith(" " + name.rsplit("/", 1)[1]) for line in listing.splitlines()):
                    raise ValueError("Invalid mode in HFS+ image " + name)
        print(json.dumps({"app_bundles": results, "verified_entries": count}, indent=2))
        dmg.rename(output)


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    opts=parser.parse_args()
    build(opts.source, opts.output)
