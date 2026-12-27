#!/usr/bin/env python3
"""Assemble already-built native binaries without changing the user's installation."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import platform
import plistlib
import shutil
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
BINARIES = ("presenter", "presenter-runtime", "presenter-media-worker")


def assemble(bin_dir: Path, output: Path, target: str, version: str, notices: Path | None = None, runtime_dir: Path | None = None) -> Path:
    if target not in ("linux", "windows", "macos"):
        raise ValueError("Platform must be linux, windows or macos")
    if output.exists():
        raise FileExistsError(f"Refusing to overwrite existing bundle: {output}")
    suffix = ".exe" if target == "windows" else ""
    sources = [bin_dir / f"{name}{suffix}" for name in BINARIES]
    for source in sources:
        if not source.is_file() or source.stat().st_size == 0:
            raise FileNotFoundError(f"Missing or empty native executable: {source}")
    if notices is not None and not notices.is_dir():
        raise FileNotFoundError(f"Notices directory is missing: {notices}")
    if runtime_dir is not None:
        if target != "linux":
            raise ValueError("A collected Linux media runtime cannot be used for another platform")
        for name in ("runtime-manifest.json", "gst-plugin-scanner", "lib", "gstreamer-1.0"):
            if not (runtime_dir / name).exists():
                raise FileNotFoundError(f"Collected runtime is incomplete: {runtime_dir / name}")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f".{output.name}.staging-", dir=output.parent) as temporary:
        staging = Path(temporary) / output.name
        staging.mkdir()
        if target == "macos":
            app = staging / "Ekkya Studio.app"
            executables = app / "Contents" / "MacOS"
            resources = app / "Contents" / "Resources"
            resources.mkdir(parents=True)
            shutil.copy2(ROOT / "packaging/icons/ekkya-studio.icns", resources / "Ekkya.icns")
            with (ROOT / "packaging/macos/Info.plist").open("rb") as stream:
                plist = plistlib.load(stream)
            plist["CFBundleShortVersionString"] = version
            plist["CFBundleVersion"] = version
            with (app / "Contents/Info.plist").open("wb") as stream:
                plistlib.dump(plist, stream, sort_keys=False)
        elif target == "linux":
            executables = staging / "bin"
            resources = staging / "share"
            resources.mkdir()
            shutil.copy2(ROOT / "packaging/linux/presentation-studio.desktop", resources)
            for script in ("launch.sh", "install.sh"):
                shutil.copy2(ROOT / "packaging/linux" / script, staging / script)
                (staging / script).chmod(0o755)
            shutil.copy2(ROOT / "packaging/linux/presentation-studio.svg", resources / "presentation-studio.svg")
            shutil.copy2(ROOT / "apps/presenter/assets/app-icon.png", resources / "presentation-studio.png")
            shutil.copy2(ROOT / "packaging/linux/INSTALL-RU.txt", staging / "УСТАНОВКА.txt")
            if runtime_dir is not None:
                shutil.copytree(runtime_dir, staging / "runtime")
        else:
            executables = staging
            resources = staging / "resources"
            resources.mkdir()
            shutil.copy2(ROOT / "packaging/icons/ekkya-studio.ico", resources)
        executables.mkdir(parents=True, exist_ok=True)
        for source in sources:
            destination = executables / source.name
            shutil.copy2(source, destination)
            if target != "windows":
                destination.chmod(destination.stat().st_mode | 0o111)
        shutil.copy2(ROOT / "packaging/DEVELOPMENT-BUNDLE.txt", staging / "READ-ME-FIRST.txt")
        lessons = resources / "lessons"
        lessons.mkdir()
        for name in ("slides.mp4", "outputs.mp4"):
            shutil.copy2(ROOT / "apps/presenter/assets/lessons" / name, lessons / name)
        font_license = resources / "licenses" / "DejaVu"
        font_license.mkdir(parents=True)
        shutil.copy2(ROOT / "crates/presenter-render/assets/FONT-LICENSE.txt", font_license / "LICENSE.txt")
        for name, source in (("Roboto", "fonts"), ("Phosphor", "icons"), ("Inter", "inter")):
            directory = resources / "licenses" / name
            directory.mkdir(parents=True)
            shutil.copy2(ROOT / "apps/presenter/assets" / source / "LICENSE", directory / "LICENSE.txt")
        shutil.copy2(ROOT / "packaging" / "EKKYA-NOTICE.txt", resources / "licenses" / "Ekkya-Studio.txt")
        bible_notice = resources / "licenses" / "RUSSYN"
        bible_notice.mkdir(parents=True)
        shutil.copy2(ROOT / "crates/presenter-bible/assets/RUSSYN.md", bible_notice / "SOURCE.md")
        if notices is not None:
            shutil.copytree(notices, resources / "third-party")
        manifest = {"package": "Ekkya Studio", "version": version, "distribution": "unsigned-development", "target_os": target, "assembly_host": platform.platform(), "gstreamer": "bundled host-matched Linux media runtime; glibc and graphics drivers remain external" if runtime_dir is not None else "external; not included", "media_runtime_included": runtime_dir is not None, "binaries": [source.name for source in sources], "third_party_inventory_included": notices is not None}
        (staging / "bundle-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        # Same filesystem as output, so a completed staging tree is published in one rename.
        if output.exists():
            raise FileExistsError(f"Refusing to overwrite existing bundle: {output}")
        staging.rename(output)
    return output


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/debug")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--platform", choices=("linux", "windows", "macos"), default={"darwin": "macos", "win32": "windows"}.get(sys.platform, "linux"))
    parser.add_argument("--version")
    parser.add_argument("--notices", type=Path)
    parser.add_argument("--runtime-dir", type=Path, help="Already collected and verified Linux media runtime")
    args = parser.parse_args()
    version = args.version or tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    print(assemble(args.bin_dir.resolve(), args.output.resolve(), args.platform, version, args.notices, args.runtime_dir.resolve() if args.runtime_dir else None))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        print(f"Bundle creation failed: {error}", file=sys.stderr)
        sys.exit(1)
