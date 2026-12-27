#!/usr/bin/env python3
"""Package the standalone Windows x64 and macOS Universal 2 migration wizard."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
PREFIX = f"Ekkya-Migrator-{VERSION}"
APP = "Ekkya Migrator.app"
BIN = "ekkya-migrator"


def pack(folder, dest):
    with zipfile.ZipFile(dest, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=8) as archive:
        for file in sorted(folder.rglob("*")):
            if file.is_file():
                archive.write(file, file.relative_to(folder))
    with zipfile.ZipFile(dest) as archive:
        if archive.testzip() is not None:
            raise ValueError("Corrupt package")
        if dest.name.endswith("Universal.zip"):
            binary = archive.getinfo(f"{APP}/Contents/MacOS/{BIN}")
            if not (binary.external_attr >> 16) & 0o111:
                raise ValueError("Lost executable permissions")


def universal(folder, build, work):
    contents = work / "unsigned" / APP / "Contents"
    binary = contents / "MacOS" / BIN
    binary.parent.mkdir(parents=True)
    resources = contents / "Resources"
    resources.mkdir()
    shutil.copyfile(ROOT / "packaging/icons/ekkya-studio.icns", resources / "Ekkya.icns")
    info = {
        "CFBundleDevelopmentRegion": "ru", "CFBundleDisplayName": "Ekkya Migrator",
        "CFBundleName": "Ekkya Migrator", "CFBundleExecutable": BIN,
        "CFBundleIdentifier": "ru.ekkya.Migrator", "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": VERSION, "CFBundleVersion": VERSION,
        "CFBundleIconFile": "Ekkya.icns", "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True,
        "NSDocumentsFolderUsageDescription": "Для чтения выбранной папки ProPresenter и сохранения отдельного профиля Ekkya Studio.",
        "NSRemovableVolumesUsageDescription": "Для переноса выбранных данных ProPresenter с внешнего диска или на него.",
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    lipo = shutil.which("lipo") or "llvm-lipo"
    slices = [build / f"{arch}-apple-darwin/release/{BIN}" for arch in ("x86_64", "aarch64")]
    subprocess.run([lipo, "-create", *slices, "-output", binary], check=True)
    binary.chmod(0o755)
    if strip := shutil.which("llvm-strip"):
        subprocess.run([strip, "-S", "-x", binary], check=True)
    signed = folder / APP
    if platform.system() == "Darwin":
        shutil.copytree(contents.parent, signed)
        subprocess.run(["codesign", "--force", "--sign", "-", signed], check=True)
        subprocess.run(["codesign", "--verify", "--strict", signed], check=True)
    else:
        subprocess.run(["rcodesign", "sign", "--timestamp-url", "none", contents.parent, signed], check=True)
    exe = signed / "Contents/MacOS" / BIN
    subprocess.run([lipo, exe, "-verify_arch", "x86_64", "arm64"], check=True)
    if not (signed / "Contents/_CodeSignature/CodeResources").is_file():
        raise ValueError("Missing resource signature")


def notices(targets):
    inventory = {}
    for target in targets:
        meta = json.loads(subprocess.check_output([
            "cargo", "metadata", "--format-version", "1", "--locked", "--offline",
            "--filter-platform", target], cwd=ROOT))
        names = subprocess.check_output([
            "cargo", "tree", "--offline", "--locked", "--target", target, "--prefix", "none",
            "--no-dedupe", "-p", BIN, "--edges", "normal,build"], cwd=ROOT, text=True)
        used = {" ".join(s.split()[:2]) for s in names.splitlines()}
        for pkg in meta["packages"]:
            key = pkg["name"] + " v" + pkg["version"]
            if key in used and pkg["id"] not in meta["workspace_members"]:
                inventory[key] = pkg
    sections = [(ROOT / n).read_text() for n in ("LICENSE", "apps/presenter/assets/inter/LICENSE",
                                                  "vendor/propresenter/LICENSE")]
    for name, pkg in sorted(inventory.items()):
        base = Path(pkg["manifest_path"]).parent
        lines = [name, pkg["license"] or "", pkg["repository"] or ""]
        licenses = {p for expr in ("LICENSE*", "COPYING*", "NOTICE*") for p in base.glob(expr)}
        if pkg["license_file"]:
            licenses.add(base / pkg["license_file"])
        for file in sorted(licenses):
            if file.is_file() and file.resolve().is_relative_to(base.resolve()):
                lines.append(file.read_text(errors="replace"))
        sections.append("\n".join(lines))
    return "\n\n".join(sections)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows", type=Path, help="Path to ekkya-migrator.exe")
    parser.add_argument("--mac-target", type=Path, help="Cargo target directory with both macOS slices")
    parser.add_argument("--output", type=Path, required=True, help="New directory")
    args = parser.parse_args()
    if not args.windows and not args.mac_target:
        parser.error("provide --windows, --mac-target or both")
    targets = {}
    if args.windows:
        with args.windows.open("rb") as stream:
            if stream.read(2) != b"MZ":
                raise ValueError("Expected a Windows executable")
        targets["Windows-x64"] = ["x86_64-pc-windows-gnu"]
    if args.mac_target:
        targets["macOS-Universal"] = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory(dir=dest) as tmp:
        work = Path(tmp)
        for target, architectures in targets.items():
            folder = work / target
            folder.mkdir()
            shutil.copyfile(ROOT / "docs/MIGRATOR.md", folder / "Инструкция.txt")
            (folder / "Third-party.txt").write_text(notices(architectures), encoding="utf-8")
            if target.startswith("Windows"):
                win = dest / f"{PREFIX}-Windows-x64.exe"
                shutil.copyfile(args.windows, win)
                shutil.copyfile(win, folder / "Ekkya Migrator.exe")
            else:
                universal(folder, args.mac_target.resolve(), work)
            pack(folder, dest / f"{PREFIX}-{target}.zip")
    files = sorted(dest.iterdir())
    (dest / "SHA256SUMS.txt").write_text("".join(
        f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n" for f in files))


if __name__ == "__main__":
    main()
