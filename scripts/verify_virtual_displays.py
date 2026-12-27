#!/usr/bin/env python3
"""Wrap native application tests in their own Linux KWin virtual Wayland session."""
import os
import errno
import shutil
from contextlib import contextmanager
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time


@contextmanager
def session_directory():
    # KWin descendants may atomically recreate a cache while dbus-run-session
    # exits. Retry cleanup of this newly allocated directory only.
    path=tempfile.mkdtemp(prefix="presentation-studio-test-")
    try:
        yield path
    finally:
        for attempt in range(12):
            try:
                shutil.rmtree(path)
                break
            except FileNotFoundError:
                break
            except OSError as exc:
                if exc.errno!=errno.ENOTEMPTY or attempt==11:raise
                time.sleep(0.1)

def run(command):
    if not command:
        raise SystemExit("usage: python3 scripts/verify_virtual_displays.py COMMAND [ARG ...]")
    with session_directory() as directory:
        base=Path(directory)
        env=os.environ.copy()
        for name in ("DISPLAY","WAYLAND_DISPLAY","SESSION_MANAGER","DBUS_SESSION_BUS_ADDRESS"):
            env.pop(name,None)
        env.update(XDG_RUNTIME_DIR=directory, XDG_CONFIG_HOME=str(base/"config"),
                   XDG_CACHE_HOME=str(base/"cache"), XDG_DATA_HOME=str(base/"data"),
                   XDG_CURRENT_DESKTOP="KDE", XDG_SESSION_TYPE="wayland",
                   KWIN_FORCE_SW_CURSOR="1", LIBGL_ALWAYS_SOFTWARE="1")
        icd=Path("/usr/share/vulkan/icd.d/lvp_icd.json")
        if icd.is_file():
            env["VK_DRIVER_FILES"]=str(icd)
        if os.environ.get("STUDIO_QA_COMPOSITOR")=="intel":
            env.pop("LIBGL_ALWAYS_SOFTWARE",None)
            env["VK_DRIVER_FILES"]="/usr/share/vulkan/icd.d/intel_icd.json"
            env["__EGL_VENDOR_LIBRARY_FILENAMES"]="/usr/share/glvnd/egl_vendor.d/50_mesa.json"
            env["DRI_PRIME"]="pci-0000_00_02_0"
        width=os.environ.get("STUDIO_QA_WIDTH","1920")
        height=os.environ.get("STUDIO_QA_HEIGHT","1080")
        count=os.environ.get("STUDIO_QA_COUNT","2")
        socket="wayland-studio-test"
        with (base/"kwin.log").open("w+") as log:
            proc=subprocess.Popen(["dbus-run-session","--","kwin_wayland","--virtual",
                "--width",width,"--height",height,"--output-count",count,"--no-lockscreen",
                "--no-global-shortcuts","--no-kactivities","--socket",socket],
                env=env,start_new_session=True,stdout=log,stderr=log)
            try:
                until=time.monotonic()+12
                while not (base/socket).is_socket():
                    if proc.poll() is not None or time.monotonic()>until:
                        log.seek(0)
                        raise RuntimeError("Could not start virtual displays\n"+log.read()[-1800:])
                    time.sleep(.1)
                env["WAYLAND_DISPLAY"]=socket
                if env.get("STUDIO_QA_STAGE_HD") == "1":
                    # This is the new private compositor's socket, never a
                    # screen in the user's KDE session.
                    assert env["XDG_RUNTIME_DIR"] == directory and count == "3"
                    def private_output(*options):
                        return subprocess.check_output(["kscreen-doctor", *options], env=env, text=True, timeout=10)
                    if "Virtual-2" not in private_output("-o"):
                        raise RuntimeError("Third virtual output unavailable")
                    private_output("output.Virtual-2.addCustomMode.1920.1080.60000.reduced")
                    private_output("output.Virtual-2.mode.1920x1080@60")
                    modes = private_output("-o")
                    if "1920x1080@" not in modes:
                        raise RuntimeError("Full HD stage unavailable")
                if os.environ.get("STUDIO_QA_COMPOSITOR")=="intel":
                    env.pop("DRI_PRIME",None)
                    env.pop("__EGL_VENDOR_LIBRARY_FILENAMES",None)
                if os.environ.get("STUDIO_QA_GPU")=="auto":
                    # Exercise the launcher's real adapter preference on this
                    # private Wayland display. The compositor is still isolated.
                    env.pop("VK_DRIVER_FILES",None)
                    env.pop("LIBGL_ALWAYS_SOFTWARE",None)
                if os.environ.get("STUDIO_QA_GPU") in ("intel","nvidia"):
                    path=Path("/usr/share/vulkan/icd.d")/(os.environ["STUDIO_QA_GPU"]+"_icd.json")
                    if not path.is_file():
                        raise RuntimeError("requested GPU driver unavailable")
                    env["VK_DRIVER_FILES"]=str(path)
                    env.pop("LIBGL_ALWAYS_SOFTWARE",None)
                return subprocess.run(command, env=env).returncode
            finally:
                if proc.poll() is None:
                    os.killpg(proc.pid,signal.SIGTERM)
                    try:
                        proc.wait(timeout=4)
                    except subprocess.TimeoutExpired:
                        os.killpg(proc.pid,signal.SIGKILL)
                        proc.wait()


if __name__=="__main__":
    sys.exit(run(sys.argv[1:]))
