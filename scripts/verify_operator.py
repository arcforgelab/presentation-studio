#!/usr/bin/env python3
"""Run isolated, windowed native operator smoke checks on a desktop session."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import urllib.request


def request(base: str, path: str, method: str = "GET") -> dict:
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(urllib.request.Request(base + path, method=method), timeout=3) as response:
        return json.load(response)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--reference-workspace", type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    binary = (args.bin_dir / "presenter").resolve()
    env = os.environ.copy()
    if os.name == "posix" and env.get("DISPLAY"):
        env.pop("WAYLAND_DISPLAY", None)
        env["WINIT_UNIX_BACKEND"] = "x11"
    results = []
    cases=[("ru", "show"), ("en", "edit"), ("ru", "edit-shape"), ("ru", "reflow"), ("en", "timer")]
    if args.reference_workspace:
        cases.extend([("ru","stage"),("en","themes"),("en","playlist"),("ru","sources")])
    for language, view in cases:
        name = f"{view}-{language}"
        directory = output / name
        directory.mkdir()
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        base = f"http://127.0.0.1:{port}"
        screenshot = directory / "operator.png"
        with (directory / "operator.log").open("w") as log:
            command=[str(binary), "--smoke-test", "--data-dir", str(directory / "workspace"),
                 "--port", str(port), "--language", language, "--view", view,
                 "--screenshot", str(screenshot)]
            if view in ("stage","themes","playlist","sources"):
                command.extend(["--import",str(args.reference_workspace.resolve()),"--configuration",str(args.reference_workspace.resolve())])
            process = subprocess.Popen(command,
                stdout=log, stderr=subprocess.STDOUT, env=env,
            )
            try:
                code = process.wait(timeout=75)
                assert code == 0, f"Operator exited {code}; inspect {directory / 'operator.log'}"
                assert screenshot.is_file(), "Native screenshot was not produced"
                health = request(base, "/health")
                assert health["service"] == "presenter-runtime"
                state = request(base, "/state")
                (directory / "state-after-operator-exit.json").write_text(
                    json.dumps(state, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
                assert state["current"] is not None, "The show must survive operator exit"
                assert sum(bool(o["enabled"]) for o in state["outputs"]) == 2
                if view in ("stage","themes","playlist","sources"):
                    assert len(state["stage_layouts"])==2
                    assert state["stage_assignments"]
                catalog = request(base, "/workspace")
                presentation = catalog["presentations"][0]
                details = request(base, f'/v1/presentation/{presentation["id"]}')
                assert details["id"]["uuid"] == presentation["id"]
                active = request(base, "/v1/presentation/active")
                assert active["presentation"]["id"]["uuid"]
                opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
                with opener.open(base + f'/v1/presentation/{presentation["id"]}/thumbnail/0?quality=400&thumbnail_type=png', timeout=15) as response:
                    thumbnail = response.read()
                    assert response.headers.get_content_type() == "image/png"
                assert thumbnail[:8] == b"\x89PNG\r\n\x1a\n"
                width, height = struct.unpack(">II", thumbnail[16:24])
                assert max(width, height) == 400
                (directory / "api-thumbnail.png").write_bytes(thumbnail)
                workspace = directory / "workspace" / "demo" / "workspace.json"
                assert json.loads(workspace.read_text())["language"] == language
                results.append({"view": view, "language": language, "exit_code": code,
                                "screenshot": str(screenshot.relative_to(output)),
                                "show_survives_operator_exit": True,
                                "presentation_api_and_png_after_operator_exit": True,
                                "enabled_outputs": 2, "revision": state["revision"]})
            finally:
                if process.poll() is None:
                    process.terminate()
                    process.wait(timeout=5)
                # Only the separately allocated test runtime is addressed here.
                try:
                    request(base, "/shutdown", "POST")
                except (OSError, ValueError):
                    pass
    (output / "results.json").write_text(
        json.dumps(results, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(results, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
