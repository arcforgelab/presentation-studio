#!/usr/bin/env python3
"""Exercise the shipped NSIS wizard and silent mode in a disposable Wine profile."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from PIL import ImageGrab

from verify_desktop_clicks import connect
from verify_output_windows import eventually


KEY = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\ru.ekkya.Studio"
MARKER = ".ekkya-install"
OWNER = b"ru.ekkya.Studio.user.v1"
NOTE = "Заметки для показа.txt"
SAMPLE = b"keep this document\n"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(args, work, env):
    x, xt, display = connect()  # refuses the user's desktop
    results = []

    def passed(name):
        print("PASS", name, flush=True)
        results.append(name)

    def wine(*command, expected=0):
        proc = subprocess.run(["wine", *command], env=env, cwd=work, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, timeout=240)
        if proc.returncode != expected:
            raise RuntimeError(f"{command[0]} exited {proc.returncode}, expected {expected}: "
                               f"{proc.stdout[-500:]!r} {proc.stderr[-500:]!r}")
        return proc.stdout

    wine("cmd", "/c", "ver")
    profiles = Path(env["WINEPREFIX"]) / "drive_c/users"
    profile, = [p for p in profiles.iterdir() if p.name not in ("Public", "Default", "Default User")]
    root = profile / "AppData/Local/Programs/Ekkya Studio"
    alt = root.with_name("Ekkya Studio (x64)")
    desktop = profile / "Desktop/Ekkya Studio.lnk"
    menu = profile / "AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Ekkya Studio.lnk"
    for path in (root, alt, desktop, menu):
        if path.exists() or not path.resolve().is_relative_to(work):
            raise RuntimeError(f"Expected an unused path inside the test profile: {path}")

    def key(name="Return"):
        code = x.XKeysymToKeycode(display, x.XStringToKeysym(name.encode()))
        assert code
        for state in (1, 0):
            xt.XTestFakeKeyEvent(display, code, state, 0)
        x.XSync(display, 0)
        time.sleep(0.35)

    def window_count(title="Ekkya Studio"):
        tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
        return tree.count('"' + title)

    def capture(name):
        ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(args.output / (name + ".png"))

    def wizard(name, destination, conflict=False, existing=False):
        # /S skips language selection. A blank user profile plus a real
        # language dialog are essential to catch the original regression.
        with subprocess.Popen(["wine", args.installer], env=env, cwd=work,
                              stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT) as proc:
            try:
                if not existing:
                    eventually(lambda: window_count("Installer Language"), "first language prompt")
                else:
                    eventually(lambda: window_count("Installer Language") or window_count(), "existing install")
                # X11 can list the dialog before Wine has assigned keyboard
                # focus. Never send another Return once the prompt is gone.
                for _ in range(3):
                    time.sleep(.45)
                    if not window_count("Installer Language"):
                        break
                    key()
                eventually(window_count, "welcome")
                time.sleep(.4)
                capture(name+"-welcome")
                key()
                key()
                if conflict:
                    eventually(lambda: window_count() == 2, "alternate folder question")
                    capture("alternate")
                    key()  # No is the default
                    assert not alt.exists() and not desktop.exists() and not menu.exists()
                    assert (root / NOTE).read_bytes() == SAMPLE
                    key()
                    eventually(lambda: window_count() == 2, "second alternate folder question")
                    key("Left")
                    key()
                time.sleep(.4)
                capture(name+"-destination")
                previous_stamp = desktop.stat().st_mtime_ns if desktop.exists() else None
                key()
                eventually(lambda: desktop.is_file() and desktop.stat().st_mtime_ns != previous_stamp
                           and (destination / "Uninstall.exe").is_file(),
                           "installation and shortcuts", timeout=240)
                time.sleep(0.6)
                capture(name)
                key()
                assert proc.wait(timeout=12) == 0
            finally:
                if proc.poll() is None:
                    capture("failure")
                    proc.terminate()

    def installed(folder):
        assert (folder / MARKER).read_bytes() == OWNER
        manifest = json.loads((folder / "bundle-manifest.json").read_bytes())
        assert manifest["target_os"] == "windows"
        registry = profile / "AppData/Local/Ekkya Studio/Cache/gstreamer-x64.bin"
        assert registry.is_file() and registry.stat().st_size > 0
        assert not (profile / "AppData/Roaming/PresentationStudio/Presenter/data/runtime.log").exists()
        version = wine(folder / "presenter.exe", "--version").strip()
        assert version == ("Ekkya Studio " + manifest["version"]).encode(), version
        for link in (menu, desktop):
            assert (folder.name + "\\presenter.exe").encode("utf-16le") in link.read_bytes()
        location = wine("reg", "query", KEY, "/reg:64", "/v", "InstallLocation")
        assert location.strip().endswith(("\\" + folder.name).encode())
        if args.bundle:
            for path in args.bundle.rglob("*"):
                if path.is_file():
                    assert digest(path) == digest(folder / path.relative_to(args.bundle)), path

    def uninstall(folder):
        wine(folder / "Uninstall.exe", "/S")
        # The uninstaller runs a second process from the Windows temp directory.
        eventually(lambda: not (folder / "Uninstall.exe").exists() and
                   not (folder / MARKER).exists() and not menu.exists() and not desktop.exists(),
                   "uninstall")
        eventually(lambda: subprocess.run(["wine", "reg", "query", KEY, "/reg:64"], env=env,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=12).returncode == 1,
                   "uninstall registration cleanup")

    wizard("fresh", root)
    installed(root)
    uninstall(root)
    passed("first GUI install with language selection and uninstall")

    root.mkdir(exist_ok=True, parents=True)
    (root / MARKER).touch()
    wizard("repaired", root)
    installed(root)
    uninstall(root)
    passed("GUI retry after a zero-byte owner file")

    root.mkdir(exist_ok=True, parents=True)
    wine(args.installer, "/S")
    installed(root)
    uninstall(root)
    passed("silent install in existing empty folder")

    if args.previous:
        wine(args.previous, "/S")
        (root / NOTE).write_bytes(SAMPLE)
        wizard("upgrade",root,existing=True)
        installed(root)
        assert (root / NOTE).read_bytes() == SAMPLE
        wizard("reinstall", root, existing=True)
        installed(root)
        uninstall(root)
        assert (root / NOTE).read_bytes() == SAMPLE
        passed("GUI upgrade, reinstall and uninstall retain extra files")

    custom=Path(env["WINEPREFIX"])/"drive_c"/"Studio QA"/"My Studio"
    # NSIS requires its native /D= argument to be last and unquoted, including
    # any embedded spaces. Wine adds quotes if passed as one Python argument.
    wine(args.installer,"/S",r"/D=C:\Studio",r"QA\My","Studio")
    installed(custom)
    wine(args.installer,"/S")
    installed(custom)
    uninstall(custom)
    passed("custom directory, remembered path on reinstall and uninstall")

    root.mkdir(exist_ok=True, parents=True)
    (root / NOTE).write_bytes(SAMPLE)
    for content in (None, b"", b"foreign", OWNER + b"\nextra"):
        if content is not None:
            (root / MARKER).write_bytes(content)
        wine(args.installer, "/S", expected=5)
        assert not alt.exists() and not menu.exists() and not desktop.exists()
        assert (root / NOTE).read_bytes() == SAMPLE and not (root / "presenter.exe").exists()
        if content is not None:
            assert (root / MARKER).read_bytes() == content
            (root / MARKER).unlink()
    passed("silent conflict leaves unrelated files and invalid markers intact")

    wizard("side-by-side", alt, conflict=True)
    installed(alt)
    wine(args.installer, "/S")
    installed(alt)
    uninstall(alt)
    assert list(root.iterdir()) == [root / NOTE] and (root / NOTE).read_bytes() == SAMPLE
    passed("decline, accept, update and remove the alternate installation")
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installer", type=Path, required=True)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--bundle", type=Path, help="Compare every installed file with this tree")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.installer = args.installer.resolve(strict=True)
    if args.previous:
        args.previous = args.previous.resolve(strict=True)
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=False)
    if not __debug__:
        raise SystemExit("Run without Python optimization to keep test assertions enabled")
    with tempfile.TemporaryDirectory(dir=args.output) as temp:
        work = Path(temp)
        env = dict(os.environ, HOME=temp, WINEPREFIX=str(work / "wine"), WINEDEBUG="-all",
                   XDG_CONFIG_HOME=str(work / "config"), XDG_CACHE_HOME=str(work / "cache"),
                   XDG_DATA_HOME=str(work / "data"), XDG_RUNTIME_DIR=temp,
                   WINEDLLOVERRIDES="mscoree,mshtml,winemenubuilder.exe=d")
        for key in ("GST_REGISTRY", "GST_REGISTRY_1_0"):
            env.pop(key, None)
        for name in ("DBUS_SESSION_BUS_ADDRESS", "WAYLAND_DISPLAY", "SESSION_MANAGER"):
            env.pop(name, None)
        try:
            results = verify(args, work, env)
        finally:
            if (work / "wine").is_dir():
                subprocess.run(["wineserver", "-w"], env=env, timeout=40, check=True)
    report = {"installer": args.installer.name, "sha256": digest(args.installer),
              "wine": subprocess.check_output(["wine", "--version"], text=True).strip(),
              "passed": results}
    (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
