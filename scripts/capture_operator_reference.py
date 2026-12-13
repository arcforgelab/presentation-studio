#!/usr/bin/env python3
"""Capture the native Rust operator and compare it with a supplied image.

Requires Pillow and an available desktop session. The supplied fixture and image
remain external QA inputs; this script does not add their pixels to the product.
Each run uses a new demo workspace, loopback port and process group. Only that
run's verified runtime is shut down after its operator-exit checks.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import time
import urllib.request

from PIL import Image, ImageDraw, ImageFont


def size_argument(value: str) -> tuple[int, int]:
    try:
        width, height = map(int, value.lower().split("x"))
    except (TypeError, ValueError) as error:
        raise argparse.ArgumentTypeError("size must be WIDTHxHEIGHT") from error
    if not 1280 <= width <= 7680 or not 688 <= height <= 4320:
        raise argparse.ArgumentTypeError("native operator size must be at least 1280x688")
    return width, height


def box_argument(value: str) -> tuple[int, int, int, int]:
    try:
        box = tuple(map(int, value.split(",")))
        if len(box) != 4 or min(box) < 0 or box[0] >= box[2] or box[1] >= box[3]:
            raise ValueError
        return box
    except (TypeError, ValueError) as error:
        raise argparse.ArgumentTypeError("body box must be LEFT,TOP,RIGHT,BOTTOM") from error


def write_json(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def request(base: str, path: str, method: str = "GET") -> dict:
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(urllib.request.Request(base + path, method=method), timeout=3) as response:
        payload = response.read()
        return json.loads(payload) if payload else {}


def verify_owner(health: dict, process: subprocess.Popen, state_directory: Path) -> None:
    if health.get("service") != "presenter-runtime" or not health.get("instance_id"):
        raise RuntimeError("The allocated port is not a named presenter runtime")
    pid = health.get("pid")
    if not isinstance(pid, int) or pid == process.pid:
        raise RuntimeError("The independent runtime did not report a distinct PID")
    if os.name == "posix" and os.getpgid(pid) != process.pid:
        raise RuntimeError("The runtime does not belong to this capture process group")
    command_file = Path(f"/proc/{pid}/cmdline")
    if command_file.is_file():
        command = command_file.read_bytes().decode().split("\0")
        if str(state_directory) not in command:
            raise RuntimeError("The runtime does not own this capture's isolated state directory")


def font(size: int) -> ImageFont.ImageFont:
    try:
        return ImageFont.truetype("DejaVuSans.ttf", size)
    except OSError:
        return ImageFont.load_default(size=size)


def comparison(reference: Image.Image, actual: Image.Image, path: Path, language: str) -> None:
    heading = 28
    canvas = Image.new("RGB", (reference.width + actual.width, max(reference.height, actual.height) + heading), "#dddde0")
    draw = ImageDraw.Draw(canvas)
    draw.text((8, 6), "USER REFERENCE (EN)", font=font(12), fill="#333333")
    draw.text((reference.width + 8, 6), f"NATIVE RUST / EGUI ({language.upper()})", font=font(12), fill="#333333")
    canvas.paste(reference, (0, heading))
    canvas.paste(actual, (reference.width, heading))
    canvas.save(path)


def regions(size: tuple[int, int]) -> dict[str, tuple[int, int, int, int]]:
    width, height = size
    library = 172
    right = width - 510
    media_top = height - 275
    return {
        "toolbar": (0, 0, width, 46),
        "library": (0, 46, library, media_top),
        "grid": (library, 46, right, media_top),
        "preview": (right, 46, width, media_top),
        "media": (0, media_top, right, height),
    }


def capture(args: argparse.Namespace, output: Path, language: str, size: tuple[int, int], reference: Image.Image) -> dict:
    name = f"{language}-{size[0]}x{size[1]}"
    directory = output / name
    directory.mkdir()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    screenshot = directory / "operator.png"
    state_directory = directory / "workspace" / "demo" / "show-state"
    command = [
        str(args.binary), "--demo", "--workspace-file", str(args.fixture_workspace),
        "--data-dir", str(directory / "workspace"), "--port", str(port),
        "--language", language, "--view", "show", "--playlist", args.playlist,
        "--window-size", f"{size[0]}x{size[1]}", "--ui-scale", "1",
        "--screenshot", str(screenshot), "--exit-after-capture",
    ]
    environment = os.environ.copy()
    if os.name == "posix" and environment.get("DISPLAY"):
        environment.pop("WAYLAND_DISPLAY", None)
        environment["WINIT_UNIX_BACKEND"] = "x11"
    health = None
    started = time.monotonic()
    result = {"name": name, "language": language, "requested_size": size, "command": command, "port": port}
    with (directory / "operator.log").open("w") as log:
        process = subprocess.Popen(command, env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=os.name == "posix")
        try:
            while health is None and time.monotonic() - started < args.timeout:
                try:
                    candidate = request(base, "/health")
                    verify_owner(candidate, process, state_directory)
                    health = candidate
                except (OSError, ValueError):
                    if process.poll() is not None:
                        raise RuntimeError(f"Operator exited before runtime startup; inspect {directory / 'operator.log'}")
                    time.sleep(0.1)
            if health is None:
                raise RuntimeError("Timed out waiting for the isolated runtime")
            write_json(directory / "health-before-operator-exit.json", health)
            code = process.wait(timeout=max(1., args.timeout - (time.monotonic() - started)))
            if code != 0:
                raise RuntimeError(f"Native operator exited {code}; inspect {directory / 'operator.log'}")
            with Image.open(screenshot) as source:
                actual = source.convert("RGB")
            if actual.size != size:
                raise RuntimeError(f"Native screenshot size {actual.size} differs from requested {size}")
            after = request(base, "/health")
            verify_owner(after, process, state_directory)
            if after["instance_id"] != health["instance_id"] or after["pid"] != health["pid"]:
                raise RuntimeError("Runtime identity changed when the operator closed")
            state = request(base, "/state")
            catalog = request(base, "/workspace")
            expected_ids = [presentation["id"] for presentation in args.fixture["presentations"]]
            if [presentation["id"] for presentation in catalog["presentations"]] != expected_ids:
                raise RuntimeError("Runtime catalog differs from the supplied fixture")
            expected_outputs = {item["id"]: item for item in args.fixture.get("outputs", [])}
            actual_outputs = {item["id"]: item for item in state["outputs"]}
            output_fields = ("name", "role", "width", "height", "enabled", "target")
            if expected_outputs.keys() != actual_outputs.keys() or any(
                any(actual_outputs[output_id][field] != output[field] for field in output_fields)
                for output_id, output in expected_outputs.items()
            ):
                raise RuntimeError("Fresh runtime outputs differ from the supplied fixture")
            write_json(directory / "health-after-operator-exit.json", after)
            write_json(directory / "state-after-operator-exit.json", state)
            write_json(directory / "catalog-after-operator-exit.json", catalog)
            comparison(reference, actual, directory / "comparison.png", language)
            reference_regions = regions(reference.size)
            actual_regions = regions(size)
            for region, box in actual_regions.items():
                comparison(reference.crop(reference_regions[region]), actual.crop(box), directory / f"comparison-{region}.png", language)
            saved_layout = directory / "workspace" / "demo" / "operator-layout.json"
            result.update({
                "status": "passed", "exit_code": code, "actual_size": actual.size,
                "screenshot": str(screenshot.relative_to(output)), "screenshot_sha256": sha256(screenshot),
                "runtime_survives_operator_exit": True, "runtime_identity": after,
                "runtime_catalog_matches_fixture": True, "state_revision": state["revision"],
                "runtime_outputs_match_fixture": True,
                "reference_regions": reference_regions, "actual_regions": actual_regions,
                "layout": json.loads(saved_layout.read_text()) if saved_layout.is_file() else None,
                "elapsed_seconds": round(time.monotonic() - started, 3),
            })
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)
            if health is None and os.name == "posix":
                # Even startup failures stay confined to the session created by Popen.
                try:
                    os.killpg(process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            if health is not None:
                current = request(base, "/health")
                verify_owner(current, process, state_directory)
                if current["instance_id"] != health["instance_id"] or current["pid"] != health["pid"]:
                    raise RuntimeError("Refusing to shut down a runtime with changed identity")
                request(base, "/shutdown", "POST")
                result["own_runtime_shutdown_requested"] = True
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    try:
                        request(base, "/health")
                    except OSError:
                        result["own_runtime_stopped"] = True
                        break
                    time.sleep(0.1)
                if not result.get("own_runtime_stopped"):
                    raise RuntimeError("The capture runtime did not stop after /shutdown")
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture-workspace", type=Path, required=True)
    parser.add_argument("--reference-image", type=Path, required=True)
    parser.add_argument("--body-box", type=box_argument, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--size", type=size_argument, default=(1728, 951))
    parser.add_argument("--small-size", type=size_argument)
    parser.add_argument("--reference-scale", type=float, default=2.)
    parser.add_argument("--playlist", default="Sample Playlist")
    parser.add_argument("--languages", choices=["en", "ru"], nargs="+", default=["en", "ru"])
    parser.add_argument("--timeout", type=float, default=90.)
    args = parser.parse_args()
    args.fixture_workspace = args.fixture_workspace.resolve(strict=True)
    args.reference_image = args.reference_image.resolve(strict=True)
    args.fixture = json.loads(args.fixture_workspace.read_text(encoding="utf-8"))
    args.binary = (args.bin_dir / ("presenter.exe" if os.name == "nt" else "presenter")).resolve(strict=True)
    runtime = args.binary.with_name("presenter-runtime.exe" if os.name == "nt" else "presenter-runtime")
    if not runtime.is_file():
        parser.error(f"Matching runtime is missing: {runtime}")
    if not 0 < args.reference_scale <= 8 or args.timeout <= 0:
        parser.error("reference scale and timeout must be positive")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    with Image.open(args.reference_image) as source:
        if args.body_box[2] > source.width or args.body_box[3] > source.height:
            parser.error("body box extends beyond reference image")
        crop = source.crop(args.body_box).convert("RGB")
        reference = crop.resize((round(crop.width / args.reference_scale), round(crop.height / args.reference_scale)), Image.Resampling.LANCZOS)
    reference.save(output / "reference-body.png")
    metadata = {
        "fixture": {"path": str(args.fixture_workspace), "sha256": sha256(args.fixture_workspace)},
        "reference": {"path": str(args.reference_image), "sha256": sha256(args.reference_image), "body_box": args.body_box, "scale": args.reference_scale, "logical_size": reference.size},
        "binaries": {str(path): sha256(path) for path in [args.binary, runtime]},
        "comparison_note": "The English reference is kept at its logical size. Small-window and Russian captures test adaptation/readability; they are not same-language pixel parity claims. Proprietary fixture artwork is QA input only.",
        "cases": [],
    }
    write_json(output / "metadata.json", metadata)
    sizes = [args.size] + ([args.small_size] if args.small_size and args.small_size != args.size else [])
    for size in sizes:
        for language in args.languages:
            try:
                result = capture(args, output, language, size, reference)
            except Exception as error:
                metadata["cases"].append({"language": language, "requested_size": size, "status": "failed", "error": str(error)})
                write_json(output / "metadata.json", metadata)
                raise
            metadata["cases"].append(result)
            write_json(output / "metadata.json", metadata)
            print(json.dumps({key: result[key] for key in ("name", "status", "runtime_survives_operator_exit", "own_runtime_stopped")}), flush=True)


if __name__ == "__main__":
    main()
