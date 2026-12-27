#!/usr/bin/env python3
"""Exercise the installed operator and its own show in an isolated graphical session.

No media worker or third-party Python packages are needed for this check.
Only the process announced in the temporary workspace's runtime.log can be
stopped. The test never opens the default workspace or uses its display port.
"""
import argparse
import http.client
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import time


def verify(operator, root):
    profile = root / "Проверка запуска"
    profile.mkdir()
    log = profile / "demo" / "runtime.log"
    env = dict(os.environ)
    for key in ("APPDATA", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME"):
        folder = root / key
        folder.mkdir()
        env[key] = str(folder)
    with socket.socket() as reserve:
        reserve.bind(("127.0.0.1", 0))
        port = reserve.getsockname()[1]
    listener = re.compile(rf"listening on http://127\.0\.0\.1:{port} \(PID (\d+)\)")

    def request(path, method="GET"):
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
        try:
            conn.request(method, path)
            reply = conn.getresponse()
            if reply.status not in (200, 204):
                raise RuntimeError(f"{path} returned {reply.status}")
            return json.loads(reply.read() or b"{}")
        finally:
            conn.close()

    def announced():
        return listener.findall(log.read_text(encoding="utf-8", errors="replace")) if log.is_file() else []

    def owned_show():
        pids = announced()
        if not pids:
            return None
        info = request("/health")
        if (info.get("service") != "presenter-runtime" or str(info.get("pid")) != pids[-1]
                or not info.get("instance_id", "").startswith("workspace-")):
            raise RuntimeError("The listener does not match the test show")
        return info

    def run_operator(directory, language, png):
        args = [operator, "--demo", "--data-dir", directory, "--port", str(port),
                "--language", language, "--window-size", "1280x720",
                "--screenshot", png, "--exit-after-capture"]
        subprocess.run(args, cwd=operator.parent, env=env, timeout=90, check=True)
        if not png.is_file() or png.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
            raise RuntimeError("The operator did not render a frame")

    identity = None
    results = []
    try:
        # Distinct languages prove the second operator actually syncs its own
        # catalog. A leftover /health reply or a stale first catalog cannot pass.
        for language, title in [("ru", "Объявления"), ("en", "Announcements")]:
            run_operator(profile, language, root / (language + ".png"))
            health = owned_show()
            if health is None:
                raise RuntimeError("Operator exited without a working show. Check runtime.log in the test profile.")
            if len(announced()) != 1:
                raise RuntimeError("More than one launch in the same workspace")
            peer = (health["pid"], health["instance_id"], health["protocol_version"])
            if identity is not None and peer != identity:
                raise RuntimeError("The second operator did not reconnect to the original show")
            identity = peer
            workspace = request("/workspace")
            state = request("/state")
            presentations = workspace.get("presentations", [])
            if (not presentations or presentations[0]["name"] != title or
                    workspace.get("language") != language or not workspace.get("media")):
                raise RuntimeError("The operator did not synchronize the requested sample workspace")
            outputs = state.get("outputs", [])
            if {o["role"] for o in outputs} != {"audience", "stage"} or any(o["enabled"] for o in outputs):
                raise RuntimeError("Expected two inactive logical screens")
            results.append({"language": language, "pid": health["pid"], "protocol": health["protocol_version"],
                            "documents": len(presentations), "media": len(workspace["media"])})
        # A third operator points to an unrelated folder on this same test port.
        # It must leave the existing show and catalog completely untouched.
        other = root / "Другая библиотека"
        run_operator(other, "ru", root / "conflict.png")
        if ((other / "demo" / "runtime.log").exists() or len(announced()) != 1
                or owned_show()["pid"] != identity[0] or request("/workspace") != workspace):
            raise RuntimeError("Another workspace interfered with the isolated show")
    finally:
        health = owned_show()
        if health is not None:
            request("/shutdown", "POST")
            until = time.monotonic() + 15
            while time.monotonic() < until:
                with socket.socket() as probe:
                    try:
                        probe.bind(("127.0.0.1", port))
                    except OSError:
                        time.sleep(.1)
                        continue
                break
            else:
                raise RuntimeError("The test show did not release its port")
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator", type=Path, required=True, help="Path to presenter.exe")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="Ekkya QA ") as tmp:
        print(json.dumps(verify(options.operator.resolve(strict=True), Path(tmp))))
