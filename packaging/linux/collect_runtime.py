#!/usr/bin/env python3
"""Collect a host-matched Linux media runtime without installing system packages.

This is a development bundle for the assembly host's ABI, not a universal Linux
runtime. Only trusted, locally built executables and installed/verified plugins
are inspected with ldd. glibc, the ELF loader and graphics drivers stay external.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile

REQUIRED_PLUGINS = (
    "coreelements", "app", "playback", "typefindfunctions", "videoconvertscale",
    "audioconvert", "audioresample", "audiofx", "volume", "isomp4", "libav", "level",
    "autodetect", "pulseaudio", "videotestsrc", "audiotestsrc",
)
OPTIONAL_PLUGINS = (
    "matroska", "ogg", "vorbis", "theora", "flac", "wavparse", "wavenc",
    "png", "jpeg", "vpx", "mpg123", "audioparsers", "videoparsersbad", "alsa",
    "imagefreeze", "deinterlace", "interleave", "audiomixer", "opus", "rawparse",
    "video4linux2", "nvcodec", "va", "x264", "x265", "flv", "rtmp2",
)
REQUIRED_ELEMENTS = (
    "playbin", "appsink", "qtdemux", "avdec_h264", "avdec_aac", "level",
    "videoconvert", "audioconvert", "audioresample", "scaletempo", "autoaudiosink", "pulsesink",
)
HOST_ONLY = re.compile(
    r"^(?:ld-linux.*|lib(?:c|m|pthread|dl|rt|util|resolv|anl|BrokenLocale)\.so(?:\..*)?"
    r"|libnss_.*|lib(?:GL|GLX|EGL|OpenGL|vulkan|cuda|nvidia).*\.so(?:\..*)?)$"
)


def run(arguments, *, env=None):
    result = subprocess.run(arguments, text=True, capture_output=True, env=env, check=False)
    if result.returncode:
        raise RuntimeError(f"{arguments[0]} failed ({result.returncode}): {result.stderr.strip() or result.stdout.strip()}")
    return result.stdout


def digest(path):
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(block)
    return hasher.hexdigest()


def parse_ldd(output):
    """Return loader names and paths, rejecting any unresolved dependency."""
    dependencies = []
    for raw in output.splitlines():
        line = raw.strip()
        if not line or line.startswith("linux-vdso."):
            continue
        if "=> not found" in line:
            raise ValueError(f"Missing runtime dependency: {line.split('=>', 1)[0].strip()}")
        if "=>" in line:
            name, location = line.split("=>", 1)
            location = re.sub(r"\s+\(0x[0-9a-fA-F]+\)$", "", location.strip())
            if not location.startswith("/"):
                raise ValueError(f"Unrecognized ldd output: {raw}")
            dependencies.append((name.strip(), Path(location)))
        elif line.startswith("/"):
            location = re.sub(r"\s+\(0x[0-9a-fA-F]+\)$", "", line)
            dependencies.append((Path(location).name, Path(location)))
        elif "statically linked" not in line:
            raise ValueError(f"Unrecognized ldd output: {raw}")
    return dependencies


def dependency_closure(roots, *, runner=run):
    libraries = {}
    excluded = set()
    seen = set()
    pending = list(roots)
    while pending:
        source = pending.pop()
        resolved = source.resolve(strict=True)
        if resolved in seen:
            continue
        seen.add(resolved)
        for name, location in parse_ldd(runner(["ldd", str(source)])):
            if HOST_ONLY.match(Path(name).name):
                excluded.add(Path(name).name)
                continue
            if Path(name).name != name or name in (".", ".."):
                raise ValueError(f"Unsafe loader name: {name}")
            location.resolve(strict=True)
            previous = libraries.get(name)
            if previous is not None and previous.resolve() != location.resolve():
                if digest(previous) != digest(location):
                    raise ValueError(f"Conflicting runtime libraries for {name}")
            else:
                libraries[name] = location
                pending.append(location)
    return libraries, sorted(excluded)


def select_plugins(directories):
    selected = {}
    missing = []
    for key in (*REQUIRED_PLUGINS, *OPTIONAL_PLUGINS):
        name = f"libgst{key}.so"
        path = next((directory / name for directory in directories if (directory / name).is_file()), None)
        if path is None:
            if key in REQUIRED_PLUGINS:
                missing.append(name)
        else:
            selected[name] = path
    if missing:
        raise FileNotFoundError("Missing required GStreamer plugins: " + ", ".join(missing))
    return selected


def copy_entry(source, destination):
    sha = digest(source)
    shutil.copy2(source.resolve(strict=True), destination)
    if digest(destination) != sha:
        raise OSError(f"Source changed while copying: {source.name}")
    return {"file": destination.name, "size": destination.stat().st_size, "sha256": sha}


def copy_licenses(sources, destination, *, runner=run):
    """Keep available distro license texts and metadata beside the copied ELF files."""
    if not shutil.which("pacman"):
        return {"packages": [], "note": "Package manager license metadata unavailable on this assembly host"}
    result = subprocess.run(["pacman", "-Qo", "--", *map(str, sources)], text=True, capture_output=True,
                            env={**os.environ, "LC_ALL": "C"}, check=False)
    packages = sorted(set(re.findall(r" is owned by (\S+) (\S+)", result.stdout)))
    metadata = []
    for name, version in packages:
        source = Path("/usr/share/licenses") / name
        texts = []
        if source.is_dir():
            target = destination / name
            for path in source.rglob("*"):
                if path.is_file() and path.resolve().is_relative_to(Path("/usr/share/licenses").resolve()):
                    relative = path.relative_to(source)
                    (target / relative).parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(path, target / relative)
                    texts.append(str(Path(name) / relative))
        info = runner(["pacman", "-Qi", name], env={**os.environ, "LC_ALL": "C"})
        license_line = next((line.partition(":")[2].strip() for line in info.splitlines() if line.startswith("Licenses")), "")
        for identifier in re.findall(r"[A-Za-z0-9.+-]+", license_line):
            spdx = Path("/usr/share/licenses/spdx") / f"{identifier}.txt"
            if spdx.is_file():
                target = destination / "spdx" / spdx.name
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(spdx, target)
                texts.append(str(Path("spdx") / spdx.name))
        metadata.append({"name": name, "version": version, "licenses": license_line, "available_license_texts": texts})
    return {"packages": metadata, "note": "Available host package license texts; codec patent and redistribution review remains separate"}


def verify_runtime(root, inspect="gst-inspect-1.0", *, runner=run):
    with tempfile.TemporaryDirectory(prefix="presenter-runtime-registry-") as temporary:
        environment = os.environ.copy()
        environment["LC_ALL"] = "C"
        environment["LD_LIBRARY_PATH"] = str(root / "lib") + (os.pathsep + environment["LD_LIBRARY_PATH"] if environment.get("LD_LIBRARY_PATH") else "")
        environment["GST_PLUGIN_PATH"] = str(root / "gstreamer-1.0")
        environment["GST_PLUGIN_PATH_1_0"] = environment["GST_PLUGIN_PATH"]
        environment["GST_PLUGIN_SYSTEM_PATH"] = ""
        environment["GST_PLUGIN_SYSTEM_PATH_1_0"] = ""
        environment["GST_PLUGIN_SCANNER"] = str(root / "gst-plugin-scanner")
        environment["GST_PLUGIN_SCANNER_1_0"] = environment["GST_PLUGIN_SCANNER"]
        environment["GST_REGISTRY"] = str(Path(temporary) / "registry.bin")
        environment["GST_REGISTRY_1_0"] = environment["GST_REGISTRY"]
        checks = {}
        for element in REQUIRED_ELEMENTS:
            details = runner([inspect, element], env=environment)
            if str(root / "gstreamer-1.0") not in details:
                raise RuntimeError(f"Required element {element} was not loaded from bundled plugins")
            checks[element] = "loaded from bundled plugin directory"
        return checks


def collect_runtime(output, worker, plugin_dirs, scanner, *, verify=True, runner=run, licenses=True):
    if sys.platform != "linux" or platform.machine() not in ("x86_64", "amd64"):
        raise ValueError("This collector qualifies the current Linux x86_64 host only")
    output = Path(output)
    worker, scanner = Path(worker), Path(scanner)
    if output.exists():
        raise FileExistsError(f"Refusing to overwrite runtime: {output}")
    for path in (worker, scanner):
        if not path.is_file() or not path.stat().st_size:
            raise FileNotFoundError(f"Missing native executable: {path}")
    plugins = select_plugins([Path(path) for path in plugin_dirs])
    inspected = {}
    def cached_ldd(arguments):
        key = Path(arguments[1]).resolve(strict=True)
        if key not in inspected:
            inspected[key] = runner(arguments)
        return inspected[key]
    skipped = {}
    # Optional plugins with unavailable host dependencies must not poison the registry.
    for name, path in list(plugins.items()):
        try:
            dependency_closure([path], runner=cached_ldd)
        except (ValueError, FileNotFoundError, RuntimeError) as error:
            if name in {f"libgst{key}.so" for key in REQUIRED_PLUGINS}:
                raise
            skipped[name] = str(error)
            del plugins[name]
    libraries, excluded = dependency_closure([worker, scanner, *plugins.values()], runner=cached_ldd)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f".{output.name}.staging-", dir=output.parent) as temporary:
        staging = Path(temporary) / output.name
        (staging / "lib").mkdir(parents=True)
        (staging / "gstreamer-1.0").mkdir()
        copied_libraries = [copy_entry(path, staging / "lib" / name) for name, path in sorted(libraries.items())]
        copied_plugins = [copy_entry(path, staging / "gstreamer-1.0" / name) for name, path in sorted(plugins.items())]
        scanner_entry = copy_entry(scanner, staging / "gst-plugin-scanner")
        license_info = copy_licenses([*libraries.values(), *plugins.values(), scanner], staging / "licenses", runner=runner) if licenses else {"packages": [], "note": "License collection disabled for fixture"}
        checks = verify_runtime(staging, runner=runner) if verify else {}
        manifest = {"format_version": 1, "scope": "host-matched Linux x86_64 media runtime", "assembly_host": platform.platform(),
                    "glibc": list(platform.libc_ver()), "host_dependencies": excluded,
                    "libraries": copied_libraries, "plugins": copied_plugins, "plugin_scanner": scanner_entry,
                    "skipped_optional_plugins": skipped, "required_element_checks": checks, "license_inventory": license_info,
                    "external_requirements": ["Compatible host glibc/ELF loader", "Host graphics drivers", "Running PulseAudio-compatible audio server for audible playback"]}
        (staging / "runtime-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        if output.exists():
            raise FileExistsError(f"Refusing to overwrite runtime: {output}")
        staging.rename(output)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--worker", type=Path, required=True)
    parser.add_argument("--plugin-dir", type=Path, action="append")
    parser.add_argument("--scanner", type=Path, default=Path("/usr/lib/gstreamer-1.0/gst-plugin-scanner"))
    args = parser.parse_args()
    project = Path(__file__).resolve().parents[2]
    directories = args.plugin_dir or [project / ".local/runtime/gstreamer-1.0", Path("/usr/lib/gstreamer-1.0")]
    manifest = collect_runtime(args.output.resolve(), args.worker.resolve(), directories, args.scanner.resolve())
    print(f"Collected {len(manifest['plugins'])} plugins and {len(manifest['libraries'])} libraries in {args.output}")
    print("Qualified for this Linux x86_64 host ABI; glibc, graphics drivers and the audio server remain external.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError) as error:
        print(f"Runtime collection failed: {error}", file=sys.stderr)
        sys.exit(1)
