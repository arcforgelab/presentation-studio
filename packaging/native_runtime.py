#!/usr/bin/env python3
"""Create desktop application trees with relocatable GStreamer runtimes.

Use GStreamer's matching 64-bit MinGW (or MSVC) installation on Windows and
the universal 1.0 prefix on macOS. Binaries are inspected, never executed by
the packager. Native platform libraries are resolved by the target OS.
"""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib

from bundle import assemble, BINARIES, ROOT

COMMON = """coreelements app playback typefindfunctions videoconvertscale
audioconvert audioresample audiofx volume isomp4 libav level autodetect videotestsrc
audiotestsrc matroska ogg vorbis theora flac wavparse wavenc png jpeg vpx
mpg123 audioparsers videoparsersbad imagefreeze deinterlace interleave
audiomixer opus rawparse x264 x265 flv rtmp2 gio openh264 alaw id3demux
subparse taglib opusparse""".split()
EXTRA = {
    "windows": ("wasapi", "directsound", "d3d11", "nvcodec"),
    "macos": ("applemedia", "osxaudio", "opengl"),
}
# Only named, documented Windows components may be deferred to System32.
WINDOWS_HOST = frozenset("""advapi32 avrt bcrypt bcryptprimitives cfgmgr32 clbcatq
combase comctl32 comdlg32 crypt32 cryptbase cryptsp d2d1 d3d9 d3d11 d3d12 d3dcompiler_47
dbghelp dnsapi dsound dwmapi dwrite dxgi dxguid dxva2 gdi32 glu32 hid imm32 iphlpapi
kernel32 kernelbase mf mfplat mfuuid mfreadwrite mmdevapi mpr msacm32 msimg32 msvcrt
mswsock ncrypt netapi32 normaliz ntdll ntoskrnl ole32 oleacc oleaut32 opengl32
powrprof propsys psapi rpcrt4 secur32 setupapi shell32 shcore shlwapi sspicli ucrtbase
uiautomationcore user32 userenv usp10 uuid uxtheme version vfw32 wldap32 winhttp
wininet winmm winspool wintrust winusb ws2_32 wsock32 wtsapi32 windowscodecs""".split())


def checked(*args):
    return subprocess.check_output(args, text=True, encoding="utf-8", errors="replace")


def win_dependencies(binary: Path):
    raw = checked("llvm-readobj", "--coff-imports", binary)
    if 'Format: COFF-x86-64' not in raw:
        raise ValueError(f"Expected x86-64 PE: {binary}")
    return set(re.findall(r"^\s*Name: ([^\r\n]+)", raw, flags=re.M))


def mac_dependencies(binary: Path):
    lipo = shutil.which("llvm-lipo") or "lipo"
    otool = shutil.which("llvm-otool") or "otool"
    if set(checked(lipo, "-archs", binary).split()) != {"arm64", "x86_64"}:
        raise ValueError(f"Expected Universal 2 Mach-O: {binary}")
    libs = set()
    for arch in ("arm64", "x86_64"):
        raw = checked(otool, "-arch", arch, "-L", binary)
        libs.update(re.findall(r"^\s*(.+?) \(compatibility version", raw, flags=re.M))
    # "otool -L" also lists the install name of a dylib itself.
    libs.discard("@rpath/"+binary.name)
    return libs


def runtime_files(system: str, prefix: Path, executables: Path):
    windows = system == "windows"
    suffix = ".dll" if windows else ".dylib"
    exe = ".exe" if windows else ""
    scanner = Path("libexec/gstreamer-1.0") / ("gst-plugin-scanner" + exe)
    plugins = [Path("lib/gstreamer-1.0") / ("libgst" + p + suffix)
               for p in [*COMMON, *EXTRA[system]]]
    gio = Path("lib/gio/modules") / ("libgioopenssl.dll" if windows else "libgioopenssl.so")
    roots = [scanner, gio, *plugins]
    for path in roots:
        if not (prefix / path).is_file():
            raise FileNotFoundError(f"Missing runtime component: {path}")
    directory = prefix / ("bin" if windows else "lib")
    available = {f.name.lower(): f for f in directory.glob("*" + suffix)}
    files = {path: prefix / path for path in roots}
    host = set()
    queue = [*files.values(), *(executables / (name+exe) for name in BINARIES)]
    seen = set()
    while queue:
        path = queue.pop()
        resolved = path.resolve(strict=True)
        if resolved in seen:
            continue
        seen.add(resolved)
        refs = win_dependencies(path) if windows else mac_dependencies(path)
        for name in sorted(refs):
            if windows:
                key = name.lower()
                if key.startswith(("api-ms-win-", "ext-ms-win-")) or Path(key).stem in WINDOWS_HOST:
                    host.add(key)
                    continue
                if not key.endswith(".dll") or "/" in key or "\\" in key:
                    raise ValueError(f"Unknown Windows library path {name!r} for {path.name}")
            else:
                if name.startswith(("/usr/lib/", "/System/Library/")):
                    host.add(name)
                    continue
                if not name.startswith("@rpath/") or len(Path(name).parts) != 2:
                    raise ValueError(f"Non-relocatable reference {name!r} in {path.name}")
                key = Path(name).name.lower()
            if key not in available:
                raise FileNotFoundError(f"Missing {name!r} required by {path.name}")
            lib = available[key]
            if not lib.resolve(strict=True).is_relative_to(directory.resolve()):
                raise ValueError(f"External link in runtime: {name}")
            target = Path(lib.name) if windows else Path("lib")/lib.name
            if target not in files:
                files[target] = lib
                queue.append(lib)
    return files, sorted(host), len(plugins)


def stage(system, bin_dir, prefix, licenses, notices, output, strip_windows=False):
    if output.exists():
        raise FileExistsError(output)
    if not licenses.is_dir() or not any(licenses.rglob('*')) or not notices.is_dir():
        raise FileNotFoundError("Both dependency and GStreamer notices are required")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".staging-", dir=output.parent) as temporary:
        stage = Path(temporary)/"app"
        assemble(bin_dir, stage, system, version, notices)
        windows = system == "windows"
        mac = stage/"Ekkya Studio.app"/"Contents"
        executables = stage if windows else mac/"MacOS"
        media = stage if windows else mac/"Resources"/"Media"
        resources = stage/"resources" if windows else mac/"Resources"
        files, host, count = runtime_files(system, prefix, executables)
        strip = shutil.which("x86_64-w64-mingw32-strip") or "llvm-strip"
        for relative, source in sorted(files.items()):
            target = media / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
            if target.suffix == ".dll" and strip_windows:
                # Several upstream MinGW files include full DWARF sections.
                subprocess.run([strip, "--strip-debug", target], check=True)
        shutil.copytree(licenses, resources/"licenses"/"GStreamer")
        if windows and strip_windows:
            for binary in BINARIES:
                subprocess.run([strip, "--strip-debug", executables/(binary+".exe")], check=True)
        manifest = json.loads((stage/"bundle-manifest.json").read_text())
        manifest.update(media_runtime_included=True, gstreamer="Bundled private runtime", host_dependencies=host,
                        plugins=count, runtime_files=sorted(p.as_posix() for p in files),
                        architecture="x86_64" if windows else "Universal 2 (arm64 + x86_64)")
        if not windows:
            manifest['distribution']="ad-hoc development build, no Developer ID or notarization"
        (stage/"bundle-manifest.json").write_text(json.dumps(manifest, indent=2)+'\n')
        if not windows:
            # Keep the private GStreamer prefix intact. Both the plugin scanner
            # and the worker require their own relative path to its libraries.
            worker=executables/"presenter-media-worker"
            tool=shutil.which("llvm-install-name-tool") or "install_name_tool"
            otool=shutil.which("llvm-otool") or "otool"
            path="@executable_path/../Resources/Media/lib"
            flags=checked(otool,"-l","-arch","arm64",worker)
            if path not in flags:
                subprocess.run([tool,"-add_rpath",path,worker],check=True)
            for filename in ("READ-ME-FIRST.txt", "bundle-manifest.json"):
                (stage/filename).replace(resources/filename)
        stage.rename(output)
        return manifest


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--platform', choices=['windows','macos'], required=True)
    for flag in ['bin-dir','prefix','licenses','notices','output']:
        parser.add_argument('--'+flag, type=Path, required=True)
    parser.add_argument('--strip-windows',action='store_true')
    args=parser.parse_args()
    result=stage(args.platform,args.bin_dir,args.prefix,args.licenses,args.notices,
                 args.output.absolute(),args.strip_windows)
    print(f"Verified {result['plugins']} plugins and {len(result['runtime_files'])} runtime files ({result['architecture']})")


if __name__=="__main__":
    main()
