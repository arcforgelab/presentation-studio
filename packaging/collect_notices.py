#!/usr/bin/env python3
"""Collect Cargo metadata and available crate license texts for an engineering inventory."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def collect(metadata: dict, output: Path) -> None:
    if output.exists():
        raise FileExistsError(f"Refusing to overwrite existing inventory: {output}")
    output.mkdir(parents=True)
    workspace = set(metadata["workspace_members"])
    packages = []
    for package in sorted(metadata["packages"], key=lambda item: (item["name"], item["version"])):
        if package["id"] in workspace:
            continue
        directory = Path(package["manifest_path"]).resolve().parent
        candidates = set()
        for pattern in ("LICENSE*", "LICENCE*", "COPYING*", "NOTICE*"):
            candidates.update(directory.glob(pattern))
        if package.get("license_file"):
            candidates.add(directory / package["license_file"])
        files = []
        for candidate in sorted(candidates):
            source = candidate.resolve()
            if not source.is_relative_to(directory) or not source.is_file():
                continue
            relative = Path("licenses") / f'{package["name"]}-{package["version"]}' / source.name
            destination = output / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, destination)
            files.append(relative.as_posix())
        packages.append({"name": package["name"], "version": package["version"], "license_expression": package.get("license"), "repository": package.get("repository"), "source": package.get("source"), "available_license_texts": sorted(set(files))})
    inventory = {"inventory_scope": "Cargo dependency metadata for all targets and enabled features; may include dependencies not linked into a particular binary", "qualification": "Engineering inventory, not a completed license audit or commercial codec-rights clearance", "packages": packages}
    (output / "THIRD-PARTY-INVENTORY.json").write_text(json.dumps(inventory, indent=2) + "\n", encoding="utf-8")
    lines = ["Third-party dependency engineering inventory", "", inventory["inventory_scope"], inventory["qualification"], "", "License expressions below come from package metadata. Inspect copied license", "texts and dependency features before redistributing a commercial release.", "GStreamer native libraries/plugins and platform SDKs are external and are not", "enumerated by Cargo metadata. Their licenses need a separate inventory.", ""]
    for package in packages:
        lines.append(f'{package["name"]} {package["version"]}: {package["license_expression"] or "license metadata missing; review required"}')
        if package["repository"]:
            lines.append(f'  Source: {package["repository"]}')
        lines.extend(f"  Text: {path}" for path in package["available_license_texts"])
        if not package["available_license_texts"]:
            lines.append("  No top-level license text was available in the local package directory.")
    (output / "THIRD-PARTY-NOTICES.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--offline", action="store_true", help="Require all dependency sources to exist in the Cargo cache")
    parser.add_argument("--target", action="append", default=[], help="Include a Cargo target triple (repeat for Universal 2)")
    args = parser.parse_args()
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--all-features"]
    for target in args.target:
        command.extend(["--filter-platform", target])
    if args.offline:
        command.append("--offline")
    metadata = json.loads(subprocess.check_output(command, cwd=ROOT, text=True))
    collect(metadata, args.output.resolve())
    print(args.output.resolve())


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Inventory generation failed: {error}", file=sys.stderr)
        sys.exit(1)
