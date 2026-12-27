#!/usr/bin/env python3
"""Capture the native egui interface through its own inspection CLI.

Every case owns a separate demo directory, loopback port and process group. A
runtime must prove process-group and state-directory ownership before this
script reads its state or requests shutdown. No desktop input is automated.
Only the generated native images are assembled into contact sheets; vendor
reference artwork is not copied into the application or this script.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import time
from typing import Any

from PIL import Image, ImageDraw

from capture_operator_reference import font, request, sha256, verify_owner, write_json


@dataclass(frozen=True)
class Case:
    name: str
    language: str
    size: tuple[int, int]
    view: str = "show"
    menu: str | None = None
    configuration: bool = False
    automation_tab: str | None = None


CASES = [
    *[Case("desktop-"+name,"ru",(1908,1029),"blank",menu=path) for name,path in [
      ("file","File"),("file-import","File/Import"),("file-export","File/Export"),
      ("edit","Edit"),("copy","Edit/Copy"),("paste","Edit/Paste"),
      ("presentation","Presentation"),("clear","Presentation/Clear Groups"),
      ("screens","Screens"),("active","Screens/Active look"),("layouts","Screens/Stage screen"),
      ("view","View"),("mode","View/Slide View"),("preview","View/Preview"),
      ("window","Window"),("new-output","Window/New Windowed Output"),("help","Help")
    ]],
    *[Case("desktop-"+p,"ru",(1908,1029),p) for p in
        ("new-presentation","new-playlist","new-library","search","keymap","clear-groups","looks",
         "edit-shape","reflow","themes","bible","quick-text","copyright","patterns",
         "capture","capture-rtmp","capture-resi","capture-preset","actions","timecode","calendar","stage","mask-editor","planning",
         "messages","timers","macros","overlays","stage-panel")],
    *[Case("desktop-"+p,"ru",(1906,1028),p)for p in ("easy","table","show","print","guide","training","feedback","status")],
    *[Case("screen-"+p+"-ru","ru",(1908,1029),"screens-"+p) for p in ("color","corners","alpha")],
    *[Case("prefs-"+p+"-"+lang,lang,(1908,1029),"settings-"+p) for lang in ("ru","en")
        for p in ("general","updates","account","screens","audio","network","inputs","devices","media","import","integrations","groups","slide labels")],
    Case("desktop-editor","ru",(1908,1029),"edit"),
    Case("desktop-about","ru",(1908,1029),"about"),
    Case("desktop-about-en","en",(1908,1029),"about"),
    Case("desktop-window-en","en",(1908,1029),"blank",menu="Window/New Windowed Output"),
    Case("desktop-help-en","en",(1908,1029),"blank",menu="Help"),
    Case("desktop-view-en","en",(1908,1029),"blank",menu="View"),
    Case("blank-ru", "ru", (1908, 1029), "blank"),
    Case("blank-en", "en", (1908, 1029), "blank"),
    Case("product-ru", "ru", (1908, 1029), "blank", menu="Ekkya Studio"),
    Case("submenu-ru", "ru", (1908, 1029), "blank", menu="Ekkya Studio/Settings"),
    Case("account-ru", "ru", (1908,1029), "settings-account"),
    Case("general-ru", "ru", (1908,1029), "settings-general"),
    Case("updates-ru", "ru", (1908,1029), "settings-updates"),
    Case("update-result-ru", "ru", (1908,1029), "update"),
    Case("screen-prefs-ru", "ru", (1908,1029), "settings-screens"),
    Case("screen-config-ru", "ru", (1908,1029), "screens"),

    Case("splash", "ru", (800, 500), "startup"),
    Case("wizard-create-ru","ru",(706,518),"welcome"),
    Case("wizard-created-ru","ru",(706,518),"created"),
    Case("wizard-ready-ru","ru",(706,518),"ready"),
    Case("wizard-create-en","en",(706,518),"welcome"),
    Case("wizard-created-en","en",(706,518),"created"),
    Case("wizard-ready-en","en",(706,518),"ready"),
    Case("show-ru-wide", "ru", (1728, 951)),
    Case("show-en-wide", "en", (1728, 951)),
    Case("show-ru-small", "ru", (1280, 720)),
    Case("search-ru-wide", "ru", (1728, 951), "search"),
    Case("looks-en-wide", "en", (1728, 951), "looks"),
    Case("arrangements-ru-small", "ru", (1280, 720), "arrangements"),
    Case("menu-file-new-en-wide", "en", (1728, 951), menu="File"),
    Case("menu-file-import-ru-small", "ru", (1280, 720), menu="File/Import"),
    Case("menu-presentation-clear-en-wide", "en", (1728, 951), menu="Presentation/Clear Groups"),
    Case("menu-view-slides-ru-small", "ru", (1280, 720), menu="View/Slide view"),
    Case("settings-en-wide", "en", (1728, 951), "settings"),
    Case("settings-ru-small", "ru", (1280, 720), "settings"),
    Case("screens-en-wide", "en", (1728, 951), "screens"),
    Case("screens-ru-small", "ru", (1280, 720), "screens"),
    Case("editor-en-wide", "en", (1728, 951), "edit"),
    Case("editor-ru-small", "ru", (1280, 720), "edit"),
    Case("stage-en-wide", "en", (1728, 951), "stage", configuration=True),
    Case("stage-ru-small", "ru", (1280, 720), "stage", configuration=True),
    Case("reflow-ru-small", "ru", (1280, 720), "reflow"),
    Case("props-ru-small", "ru", (1280, 720), "props"),
    Case("masks-en-wide", "en", (1728, 951), "masks"),
    Case("patterns-ru-small", "ru", (1280, 720), "patterns"),
    Case("keymap-en-small", "en", (1280, 720), "keymap"),
    Case("automation-ru-small", "ru", (1280, 720), "automation"),
    Case("automation-timeline-en-wide", "en", (1728, 951), "automation", automation_tab="timeline"),
    Case("automation-calendar-ru-small", "ru", (1280, 720), "automation", automation_tab="calendar"),
]


def allocated_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return int(listener.getsockname()[1])


def owned_runtime_health(base: str, operator: subprocess.Popen, state_directory: Path) -> dict:
    health = request(base, "/health")
    verify_owner(health, operator, state_directory)
    command_file = Path(f"/proc/{health['pid']}/cmdline")
    if command_file.is_file():
        command = command_file.read_bytes().decode(errors="replace").split("\0")
        try:
            expected = command[command.index("--instance-id") + 1]
        except (ValueError, IndexError) as error:
            raise RuntimeError("Capture runtime has no explicit workspace identity") from error
        if health["instance_id"] != expected:
            raise RuntimeError("Capture runtime health does not match its process identity")
    return health


def stop_operator(operator: subprocess.Popen) -> None:
    if operator.poll() is None:
        operator.terminate()
        try:
            operator.wait(timeout=5)
        except subprocess.TimeoutExpired:
            operator.kill()
            operator.wait(timeout=5)


def stop_capture_runtime(base: str, health: dict | None, operator: subprocess.Popen,
                         state_directory: Path, result: dict) -> None:
    """Never send shutdown to a port whose owner cannot be verified again."""
    try:
        current = owned_runtime_health(base, operator, state_directory)
    except OSError:
        result["runtime_already_stopped"] = True
        return
    if health and (current["pid"] != health["pid"] or current["instance_id"] != health["instance_id"]):
        raise RuntimeError("Runtime identity changed; refusing the shutdown request")
    request(base, "/shutdown", "POST")
    result["own_runtime_shutdown_requested"] = True
    until = time.monotonic() + 6
    while time.monotonic() < until:
        try:
            latest = request(base, "/health")
            if latest.get("pid") != current["pid"] or latest.get("instance_id") != current["instance_id"]:
                raise RuntimeError("Another process replaced the runtime port during shutdown")
        except OSError:
            result["own_runtime_stopped"] = True
            return
        time.sleep(0.1)
    raise RuntimeError("The verified capture runtime did not stop after shutdown")


def cleanup_unconfirmed_group(operator: subprocess.Popen, state_directory: Path, result: dict) -> None:
    """On startup failure terminate only descendants in the session we created."""
    if os.name != "posix":
        return
    proc = Path("/proc")
    if not proc.is_dir():
        return
    owned = []
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        try:
            if os.getpgid(pid) != operator.pid:
                continue
            args = (entry / "cmdline").read_bytes().decode(errors="replace").split("\0")
            if str(state_directory) in args:
                owned.append(pid)
        except (OSError, ProcessLookupError):
            continue
    # Match the exact isolated runtime argument; a foreign service is never killed.
    for pid in owned:
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    if owned:
        result["own_unconfirmed_runtime_terminated"] = owned


def capture(case: Case, args: argparse.Namespace, output: Path) -> dict[str, Any]:
    directory = output / case.name
    directory.mkdir()
    data_directory = directory / "workspace"
    state_directory = data_directory / "demo" / "show-state"
    screenshot = directory / "operator.png"
    port = allocated_port()
    base = f"http://127.0.0.1:{port}"
    command = [str(args.binary), "--demo", "--data-dir", str(data_directory), "--port", str(port),
               "--language", case.language, "--view", case.view,
               "--window-size", f"{case.size[0]}x{case.size[1]}", "--ui-scale", "1",
               "--screenshot", str(screenshot), "--exit-after-capture"]
    if case.size[0]==1908:command.append("--empty-workspace")
    if case.menu:
        command.extend(["--ui-menu", case.menu])
    if case.configuration and args.configuration:
        command.extend(["--configuration", str(args.configuration)])
        if args.stage_layout:
            command.extend(["--stage-layout", args.stage_layout])
    if case.automation_tab:
        command.extend(["--automation-tab", case.automation_tab])
    if case.view == "automation" and args.automation_catalog:
        state_directory.mkdir(parents=True)
        (state_directory / "automation.json").write_bytes(args.automation_catalog.read_bytes())
    environment = os.environ.copy()
    if os.name == "posix" and environment.get("DISPLAY"):
        environment.pop("WAYLAND_DISPLAY", None)
        environment["WINIT_UNIX_BACKEND"] = "x11"
    health = None
    started = time.monotonic()
    result: dict[str, Any] = {"name": case.name, "language": case.language, "view": case.view,
        "menu": case.menu, "requested_size": case.size, "port": port, "command": command,
        "automation_tab": case.automation_tab, "automation_fixture": bool(case.view == "automation" and args.automation_catalog),
        "configuration_import": bool(case.configuration and args.configuration), "status": "running"}
    with (directory / "operator.log").open("w") as log:
        operator = subprocess.Popen(command, env=environment, stdout=log, stderr=subprocess.STDOUT,
                                    start_new_session=os.name == "posix")
        try:
            while time.monotonic() - started < args.timeout:
                try:
                    health = owned_runtime_health(base, operator, state_directory)
                    break
                except (OSError, ValueError):
                    if operator.poll() is not None:
                        raise RuntimeError("Operator exited before the independent runtime was verified")
                    time.sleep(0.1)
            if health is None:
                raise RuntimeError("Timed out waiting for the capture runtime")
            write_json(directory / "health-before-operator-exit.json", health)
            code = operator.wait(timeout=max(1.0, args.timeout - (time.monotonic() - started)))
            if code != 0:
                raise RuntimeError(f"Operator exited with code {code}")
            with Image.open(screenshot) as source:
                actual_size = source.size
            result.update(actual_size=actual_size, screenshot=str(screenshot.relative_to(output)),
                          screenshot_sha256=sha256(screenshot))
            if actual_size != case.size:
                raise RuntimeError(f"Screenshot is {actual_size}, expected {case.size}")
            after = owned_runtime_health(base, operator, state_directory)
            if health["pid"] != after["pid"] or health["instance_id"] != after["instance_id"]:
                raise RuntimeError("The runtime changed identity after operator exit")
            state = request(base, "/state")
            catalog = request(base, "/workspace")
            write_json(directory / "health-after-operator-exit.json", after)
            write_json(directory / "state-after-operator-exit.json", state)
            write_json(directory / "catalog-after-operator-exit.json", catalog)
            result.update(status="passed", exit_code=code, actual_size=actual_size,
                screenshot=str(screenshot.relative_to(output)), screenshot_sha256=sha256(screenshot),
                runtime_survives_operator_exit=True, runtime_identity=after,
                presentation_count=len(catalog.get("presentations", [])),
                stage_layout_count=len(catalog.get("stage_layouts", [])), state_revision=state.get("revision"))
        except Exception as error:
            result.update(status="failed", error=f"{type(error).__name__}: {error}")
        finally:
            stop_operator(operator)
            try:
                stop_capture_runtime(base, health, operator, state_directory, result)
            except Exception as error:
                result["cleanup_error"] = f"{type(error).__name__}: {error}"
                result["status"] = "failed"
                cleanup_unconfirmed_group(operator, state_directory, result)
            if health is None:
                cleanup_unconfirmed_group(operator, state_directory, result)
            result["elapsed_seconds"] = round(time.monotonic() - started, 3)
            write_json(directory / "evidence.json", result)
    return result


def contact_sheets(output: Path, results: list[dict], per_sheet: int = 6) -> list[str]:
    captures = [entry for entry in results if entry.get("screenshot")]
    paths = []
    width, height, caption = 640, 356, 44
    for start in range(0, len(captures), per_sheet):
        entries = captures[start:start + per_sheet]
        rows = (len(entries) + 1) // 2
        canvas = Image.new("RGB", (2 * width, rows * (height + caption)), "#202022")
        draw = ImageDraw.Draw(canvas)
        for index, entry in enumerate(entries):
            x, y = (index % 2) * width, (index // 2) * (height + caption)
            draw.text((x + 10, y + 6), entry["name"], font=font(15), fill="#f0f0f0")
            draw.text((x + 10, y + 26), f"{entry['language'].upper()} · {entry['actual_size'][0]}×{entry['actual_size'][1]}",
                      font=font(12), fill="#b4b4b4")
            with Image.open(output / entry["screenshot"]) as source:
                image = source.convert("RGB")
                image.thumbnail((width, height), Image.Resampling.LANCZOS)
                canvas.paste(image, (x + (width-image.width)//2, y + caption))
        path = output / f"contact-sheet-{start // per_sheet + 1}.png"
        canvas.save(path)
        paths.append(path.name)
    return paths


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--configuration", type=Path)
    parser.add_argument("--stage-layout", help="Select a named Stage layout for configured Stage cases")
    parser.add_argument("--automation-catalog", type=Path, help="Optional local QA catalog copied only to isolated automation cases")
    parser.add_argument("--case", action="append", help="Capture only a named case; repeat for a subset")
    parser.add_argument("--timeout", type=float, default=90.0)
    parser.add_argument("--list", action="store_true", help="List case names without launching the app")
    args = parser.parse_args()
    if args.list:
        print("\n".join(case.name for case in CASES))
        return
    selected = [case for case in CASES if args.case is None or case.name in args.case]
    if args.case and len(selected) != len(set(args.case)):
        parser.error("One or more --case names are unknown")
    args.binary = (args.bin_dir / ("presenter.exe" if os.name == "nt" else "presenter")).resolve(strict=True)
    runtime = args.binary.with_name("presenter-runtime.exe" if os.name == "nt" else "presenter-runtime")
    runtime.resolve(strict=True)
    help_text = subprocess.run([str(args.binary), "--help"], check=True, capture_output=True, text=True).stdout
    if "--ui-menu" not in help_text:
        parser.error("This operator binary predates the interface inspection CLI; build it first")
    if args.configuration:
        args.configuration = args.configuration.resolve(strict=True)
    if args.automation_catalog:
        args.automation_catalog = args.automation_catalog.resolve(strict=True)
        json.loads(args.automation_catalog.read_text(encoding="utf-8"))
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    metadata = {"schema": 1, "kind": "native-egui-interface-state-capture", "date": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "binary": str(args.binary), "binary_sha256": sha256(args.binary), "runtime_sha256": sha256(runtime),
        "visual_acceptance": "pending human inspection", "cases": []}
    write_json(output / "metadata.json", metadata)
    for case in selected:
        if sha256(args.binary) != metadata["binary_sha256"] or sha256(runtime) != metadata["runtime_sha256"]:
            raise RuntimeError("Native binaries changed during the suite; use a new output for a coherent build")
        result = capture(case, args, output)
        metadata["cases"].append(result)
        write_json(output / "metadata.json", metadata)
        print(f"{result['status']}: {case.name} ({result['elapsed_seconds']} s)", flush=True)
    metadata["contact_sheets"] = contact_sheets(output, metadata["cases"])
    metadata["passed"] = sum(entry["status"] == "passed" for entry in metadata["cases"])
    metadata["failed"] = sum(entry["status"] != "passed" for entry in metadata["cases"])
    write_json(output / "metadata.json", metadata)
    if metadata["failed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
