#!/usr/bin/env python3
"""Prepare verified, host-matched Arch codecs locally; never install system packages."""
import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess

VERSION = "1.28.8-1"
PACKAGES = {
    "gst-libav": "92b440cc9cdbcd89523c6b86af75256cbe4c8fcf5257f86bbff0a38dce31b7b0",
    "gst-plugins-good": "fbd6e5b7e8869764bb71cc74a0f701305c558407b7d756b6afa723f89bdfcc73",
}
KEYRING = "/etc/pacman.d/gnupg/pubring.gpg"
SIGNER = "83BC8889351B5DEBBB68416EB8AC08600F108CDF"


def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[3] / ".local/runtime")
    args = parser.parse_args()
    host = run("pacman", "-Q", "gstreamer").stdout.split()[1]
    if host != VERSION:
        raise SystemExit(f"This pinned development bundle requires GStreamer {VERSION}; found {host}. Revalidate the package versions and hashes before updating this script.")
    for tool in ("curl", "gpgv", "tar", "ldd"):
        if not shutil.which(tool):
            raise SystemExit(f"Required tool is missing: {tool}")
    root = args.directory.resolve()
    packages, plugins, unavailable = (root / name for name in ("packages", "gstreamer-1.0", "unavailable-plugins"))
    for directory in (packages, plugins, unavailable):
        directory.mkdir(parents=True, exist_ok=True)
    verification = []
    for package, expected in PACKAGES.items():
        name = f"{package}-{VERSION}-x86_64.pkg.tar.zst"
        path = packages / name
        source = f"https://geo.mirror.pkgbuild.com/extra/os/x86_64/{name}"
        for suffix in ("", ".sig"):
            destination = pathlib.Path(str(path) + suffix)
            if not destination.exists():
                run("curl", "--fail", "--location", "--retry", "2", "--max-time", "120", source + suffix, "--output", str(destination))
        actual = hashlib.sha256(path.read_bytes()).hexdigest()
        if actual != expected:
            raise SystemExit(f"SHA256 mismatch for {name}; nothing will be loaded")
        signature = run("gpgv", "--status-fd", "1", "--keyring", KEYRING, str(path) + ".sig", str(path))
        if f"[GNUPG:] VALIDSIG {SIGNER} " not in signature.stdout:
            raise SystemExit(f"Unexpected signing key for {name}")
        run("tar", "-xf", str(path), "-C", str(plugins), "--strip-components=3", "--wildcards", "usr/lib/gstreamer-1.0/*.so")
        verification.append({"package": name, "source": source, "sha256": actual, "signing_key": SIGNER, "signature": signature.stderr.strip(), "license_metadata": "LGPL-2.1-or-later"})
    missing = {}
    for plugin in sorted(plugins.glob("*.so")):
        result = run("ldd", str(plugin))
        absent = [line.strip() for line in result.stdout.splitlines() if "not found" in line]
        if absent:
            missing[plugin.name] = absent
            shutil.move(str(plugin), str(unavailable / plugin.name))
    (packages / "verification.json").write_text(json.dumps({"packages": verification, "excluded_missing_dependencies": missing}, ensure_ascii=False, indent=2) + "\n")
    print(f"Prepared {len(list(plugins.glob('*.so')))} verified plugins in {plugins}")
    if missing:
        print("Excluded optional plugins with missing host libraries: " + ", ".join(missing))
    print("System packages, system plugin directories, and global environment settings were not modified.")


if __name__ == "__main__":
    main()
