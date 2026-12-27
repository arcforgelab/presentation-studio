#!/usr/bin/env python3
"""Create and verify a source archive without exporting local data or private fixtures."""
from pathlib import Path
import argparse
import json
import os
import runpy
import stat
import subprocess
import tempfile
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
PACKAGE = f"Ekkya-Studio-{VERSION}-Source"
FILES = [
    "Cargo.toml", "Cargo.lock", "LICENSE", ".gitignore", "README.md", "design-qa.md",
    "run.sh", "run.ps1", "packaging/.gitignore", "benchmarks/operator/README.md", "benchmarks/operator/Cargo.toml",
    "benchmarks/operator/Cargo.lock",
]
# Include the public landing page and the precise release asset allowlist only.
FILES += ["website/index.html", *("website/" + item for item in
          runpy.run_path(str(ROOT / "packaging/publish.py"))["SITE_FILES"])]
PATHS = [
    "apps", "crates", "docs", "packaging", "scripts", "vendor", "benchmarks/operator/src",
    ".github/workflows",
]
FOLDERS = {"target", "artifacts", ".local", ".git", "__pycache__", "reference", ".venv", ".cache"}
EXCLUDE = {".gitignore", ".env", ".DS_Store", "Thumbs.db"}
ALLOWED = {".rs", ".toml", ".wgsl", ".ttf", ".md", ".txt", ".proto", ".py", ".sh",
           ".yml", ".ps1", ".nsi", ".ico", ".icns", ".desktop", ".svg", ".plist",
           ".png", ".jpg", ".mp4", ".c", ".html", ".xml", ".textproto", ".orig"}
SPECIAL = {
    "packaging/history.json",
    "crates/presenter-runtime/spec/presentation-api.json",
    "crates/presenter-compat/tests/fixtures/schema-basic.pro",
    "crates/presenter-bible/assets/russyn_vpl.txt.gz",
    "apps/presenter/assets/release-public.bin",
    "packaging/macos/Installer.m",
    "scripts/verify_studio_website.cjs",
}


def inventory():
    files = {Path(name) for name in FILES}
    for base in PATHS:
        for directory, subdirs, names in os.walk(ROOT / base):
            subdirs[:] = sorted(d for d in subdirs if d not in FOLDERS and not d.startswith("."))
            for name in sorted(names):
                path = Path(directory) / name
                if name in EXCLUDE or path.suffix in {".pyc", ".pyo"}:
                    continue
                rel = path.relative_to(ROOT)
                if path.is_symlink() or not path.is_file() or name.startswith("."):
                    raise ValueError(f"Unexpected entry {rel}")
                if (path.suffix.lower() not in ALLOWED and rel.as_posix() not in SPECIAL
                        and not name.startswith(("LICENSE", "NOTICE", "SOURCE", "OFL", "COPYING"))):
                    raise ValueError(f"Review source entry before archiving {rel}")
                files.add(rel)
    for path in sorted(files):
        source = ROOT / path
        if source.is_symlink() or not source.is_file() or not source.resolve().is_relative_to(ROOT):
            raise ValueError(f"Missing or external source {path}")
        yield path


def build(output):
    if output.exists():
        raise FileExistsError(output)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        candidate = Path(tmp) / "archive.zip"
        with zipfile.ZipFile(candidate, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=7) as z:
            for file in inventory():
                info = zipfile.ZipInfo(PACKAGE + "/" + file.as_posix())
                info.create_system = 3
                mode = 0o755 if os.access(ROOT / file, os.X_OK) else 0o644
                info.external_attr = (stat.S_IFREG | mode) << 16
                z.writestr(info, (ROOT / file).read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
        with zipfile.ZipFile(candidate) as z:
            if (bad := z.testzip()) is not None:
                raise ValueError(f"Invalid ZIP member {bad}")
            files = z.namelist()
            z.extractall(tmp)
        src = Path(tmp) / PACKAGE
        for name in inventory():
            if (src / name).read_bytes() != (ROOT / name).read_bytes():
                raise ValueError(f"Source changed during export {name}")
        data = subprocess.check_output(["cargo", "metadata", "--locked", "--offline",
                    "--no-deps", "--format-version", "1"], cwd=src)
        packages = json.loads(data)["packages"]
        if not packages or not all(p["version"] == VERSION for p in packages):
            raise ValueError("Workspace version mismatch")
        candidate.rename(output)
        print(f"{output.name} verified {len(files)} files, {len(packages)} packages")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "artifacts" / (PACKAGE + ".zip"))
    parser.add_argument("--list", action="store_true")
    options = parser.parse_args()
    if options.list:
        print("\n".join(str(p) for p in inventory()))
    else:
        build(options.output.resolve())
