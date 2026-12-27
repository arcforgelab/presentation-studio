#!/usr/bin/env python3
"""Real local H.264/AAC decoder, independent runtime and restart acceptance."""
import argparse
import hashlib
import json
import os
import pathlib
import re
import signal
import struct
import subprocess
import time
import traceback
import urllib.error
import urllib.request
import uuid
import zlib
from datetime import datetime
from zoneinfo import ZoneInfo


def sha256(path):
    with open(path, "rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def command(*args, env=None):
    return subprocess.run(args, check=True, capture_output=True, text=True, env=env, timeout=30)


def fixture(root):
    path = root / ".local/fixtures/acceptance-h264-aac.mp4"
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        command("ffmpeg", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=1280x720:rate=30", "-f", "lavfi", "-i", "sine=frequency=400:sample_rate=48000", "-t", "1.2", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "+faststart", str(path))
    info = json.loads(command("ffprobe", "-v", "error", "-show_streams", "-show_format", "-of", "json", str(path)).stdout)
    video = next(stream for stream in info["streams"] if stream["codec_type"] == "video")
    audio = next(stream for stream in info["streams"] if stream["codec_type"] == "audio")
    assert (video["codec_name"], video["width"], video["height"], audio["codec_name"]) == ("h264", 1280, 720, "aac"), info
    return path, {"path": str(path), "sha256": sha256(path), "bytes": path.stat().st_size, "video_codec": video["codec_name"], "audio_codec": audio["codec_name"], "width": video["width"], "height": video["height"], "frame_rate": video["avg_frame_rate"], "video_frames": int(video["nb_frames"]), "duration_seconds": float(info["format"]["duration"])}


def png_size(data):
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "Not a PNG"
    offset, dimensions, ended = 8, None, False
    while offset < len(data):
        length = struct.unpack(">I", data[offset:offset + 4])[0]
        kind = data[offset + 4:offset + 8]
        payload = data[offset + 8:offset + 8 + length]
        checksum = struct.unpack(">I", data[offset + 8 + length:offset + 12 + length])[0]
        assert zlib.crc32(kind + payload) & 0xFFFFFFFF == checksum, "PNG CRC failed"
        if kind == b"IHDR":
            dimensions = struct.unpack(">II", payload[:8])
        offset += length + 12
        if kind == b"IEND":
            ended = True
            break
    assert ended and offset == len(data), "Incomplete PNG"
    return dimensions


class Runtime:
    def __init__(self, root, directory, state, instance, env, bin_dir=None, plugins=None):
        self.log_path = directory / ("runtime-restart.log" if (directory / "runtime.log").exists() else "runtime.log")
        self.log = self.log_path.open("w")
        self.process = subprocess.Popen([str((bin_dir or root / "target/debug") / "presenter-runtime"), "--headless", "--port", "0", "--instance-id", instance, "--state-dir", str(state), "--gst-plugin-path", str(plugins or root / ".local/runtime/gstreamer-1.0")], stdin=subprocess.DEVNULL, stdout=self.log, stderr=self.log, env=env)
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        self.url = None
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if self.process.poll() is not None:
                raise RuntimeError(f"Runtime exited: {self.log_path.read_text()}")
            match = re.search(r"listening on (http://127\.0\.0\.1:\d+)", self.log_path.read_text())
            if match:
                self.url = match[1]
                break
            time.sleep(.025)
        if not self.url:
            self.cleanup()
            raise RuntimeError("Runtime did not announce its listener")
        try:
            health = self.json("/health")
            assert (health["service"], health["instance_id"]) == ("presenter-runtime", instance), health
            assert isinstance(health["protocol_version"], int) and health["protocol_version"] >= 2, health
            self.protocol_version = health["protocol_version"]
        except BaseException:
            self.cleanup()
            raise

    def http(self, path, body=None, method=None):
        data = None if body is None else json.dumps(body).encode()
        if method == "POST" and data is None:
            data = b""
        request = urllib.request.Request(self.url + path, data, method=method, headers={"Content-Type": "application/json"})
        with self.opener.open(request, timeout=5) as response:
            return response.status, dict(response.headers), response.read()

    def json(self, path):
        return json.loads(self.http(path)[2])

    def apply(self, value):
        result = json.loads(self.http("/command", {"protocol_version": self.protocol_version, "request_id": str(uuid.uuid4()), "command": value})[2])
        assert result["accepted"], result
        return result["state"]

    def preview(self, timeout=10, minimum_sequence=0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                _, headers, png = self.http("/preview/frame")
                sequence = int(next(value for key, value in headers.items() if key.lower() == "x-frame-sequence"))
                if sequence >= minimum_sequence:
                    width, height = png_size(png)
                    assert width <= 640 and height <= 360
                    return png, sequence, (width, height)
            except urllib.error.HTTPError as error:
                if error.code not in (404, 503):
                    raise
            time.sleep(.2)
        raise RuntimeError(f"No preview reached sequence {minimum_sequence}: {self.json('/state')}")

    def children(self):
        result = subprocess.run(["pgrep", "-P", str(self.process.pid)], capture_output=True, text=True)
        assert result.returncode in (0, 1), result.stderr
        return [int(value) for value in result.stdout.split()]

    def stop(self):
        assert self.http("/shutdown", method="POST")[0] == 204
        assert self.process.wait(timeout=10) == 0
        self.log.close()

    def cleanup(self):
        if self.process.poll() is None:
            # These are only this test's recorded runtime and its direct decoder children.
            for child in self.children():
                try:
                    os.kill(child, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            self.process.terminate()
            self.process.wait(timeout=10)
        self.log.close()


def slide(identifier, text):
    return {"id": identifier, "name": text, "group": "QA", "width": 1920, "height": 1080, "background": [0, 0, 0, 0], "objects": [{"id": identifier + "-text", "name": "Text", "rect": {"x": 160, "y": 300, "width": 1600, "height": 480}, "rotation": 0, "visible": True, "content": {"kind": "text", "text": {"text": text, "font_family": "DejaVu Sans", "font_size": 76, "color": [255, 255, 255, 255], "bold": False, "italic": False, "align": "center", "line_height": 1.2, "spans": []}}}], "notes": "Synthetic process acceptance fixture", "transition_ms": 0, "media": None}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[3])
    parser.add_argument("--prepare-only", action="store_true")
    args = parser.parse_args()
    root = args.root.resolve()
    media_path, media_info = fixture(root)
    if args.prepare_only:
        print(json.dumps(media_info, ensure_ascii=False, indent=2))
        return
    now = datetime.now(ZoneInfo("Asia/Yakutsk"))
    directory = root / "artifacts/qa/media" / (now.strftime("%Y-%m-%d_%H-%M-%S") + "_" + uuid.uuid4().hex[:6])
    directory.mkdir(parents=True)
    evidence = {"status": "running", "checked_at": now.isoformat(), "profile": "Linux headless, one 1280x720 30 fps H.264/AAC background, muted audio sink", "fixture": media_info, "binaries": {}, "checks": {}, "limitations": ["Text switching is checked through runtime and ProPresenter status APIs; the media PNG does not contain composited slide text.", "This run does not verify audible output, physical screen pixels, 4K load, or 50–100 ms output latency."], "artifact_directory": str(directory)}
    runtimes = []
    env = os.environ.copy()
    env["GST_PLUGIN_PATH_1_0"] = str(root / ".local/runtime/gstreamer-1.0")
    env["GST_REGISTRY_1_0"] = str(root / ".local/runtime/registry.bin")
    try:
        for name in ("presenter-runtime", "presenter-media-worker"):
            path = root / "target/debug" / name
            evidence["binaries"][name] = {"path": str(path), "sha256": sha256(path), "bytes": path.stat().st_size}
        for decoder in ("avdec_h264", "avdec_aac", "qtdemux"):
            result = command("gst-inspect-1.0", decoder, env=env)
            (directory / (decoder + ".log")).write_text(result.stdout + result.stderr)
        # Check AAC decoding independently as well; the runtime is intentionally muted.
        result = command("gst-launch-1.0", "-q", "playbin", "uri=" + media_path.as_uri(), "flags=audio", "audio-sink=fakesink sync=false", env=env)
        (directory / "aac-decode.log").write_text(result.stdout + result.stderr)
        evidence["checks"]["aac_audio_decode_to_muted_sink"] = True
        instance = "qa-media-" + uuid.uuid4().hex
        runtime = Runtime(root, directory, directory / "state", instance, env)
        runtimes.append(runtime)
        evidence["initial_health"] = runtime.json("/health")
        runtime.apply({"type": "take", "presentation_name": "Synthetic acceptance", "slide": slide("qa-one", "Проверка вывода — кадр 1"), "next": slide("qa-two", "Текст переключён — видео продолжается")})
        runtime.apply({"type": "set_timer", "timer": {"id": "qa-timer", "name": "QA", "duration_seconds": 60, "remaining_seconds": 60, "running": True}})
        runtime.apply({"type": "set_media", "media": {"id": "qa-video", "name": "H264 AAC acceptance", "path": str(media_path), "kind": "video", "looping": True, "muted": True}})
        png, first_sequence, size = runtime.preview()
        (directory / "first-frame.png").write_bytes(png)
        children = runtime.children()
        assert len(children) == 1, children
        worker_pid = children[0]
        # A sequence beyond the entire file's frame count proves another decode loop.
        png, loop_sequence, _ = runtime.preview(minimum_sequence=media_info["video_frames"] + 5)
        assert runtime.children() == [worker_pid]
        assert runtime.json("/state")["last_error"] is None
        evidence["checks"]["real_video_decode_and_loop"] = {"first_sequence": first_sequence, "sequence_beyond_file_frame_count": loop_sequence, "file_frames": media_info["video_frames"], "preview_size": list(size), "worker_pid": worker_pid}
        runtime.apply({"type": "take", "presentation_name": "Synthetic acceptance", "slide": slide("qa-two", "Текст переключён — видео продолжается"), "next": None})
        live = runtime.json("/state")
        status = runtime.json("/v1/status/slide")
        assert live["current"]["id"] == "qa-two" and live["media"]["id"] == "qa-video"
        assert status["current"]["text"] == "Текст переключён — видео продолжается"
        assert runtime.children() == [worker_pid]
        runtime.preview(minimum_sequence=loop_sequence + 3)
        evidence["checks"]["text_switch_preserves_decoding_worker"] = True
        os.kill(worker_pid, signal.SIGKILL)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            failure = runtime.json("/state")["last_error"]
            if failure and "decoder exited" in failure:
                break
            time.sleep(.05)
        assert failure and "decoder exited" in failure, failure
        png, held_sequence, _ = runtime.preview()
        (directory / "held-after-worker-kill.png").write_bytes(png)
        time.sleep(.3)
        again, again_sequence, _ = runtime.preview()
        assert png == again and held_sequence == again_sequence
        assert runtime.json("/health")["pid"] == runtime.process.pid
        assert runtime.json("/state")["current"]["id"] == "qa-two"
        assert runtime.children() == []
        evidence["checks"]["decoder_kill_retains_last_complete_frame"] = {"sha256": hashlib.sha256(png).hexdigest(), "sequence": held_sequence, "reported_error": failure, "runtime_alive": True, "slide_preserved": True, "worker_reaped": True}
        runtime.stop()
        restarted = Runtime(root, directory, directory / "state", instance, env)
        runtimes.append(restarted)
        restored = restarted.json("/state")
        assert restored["current"]["id"] == "qa-two" and restored["media"]["id"] == "qa-video"
        assert restored["timers"][0]["running"] is False
        restarted.preview()
        assert len(restarted.children()) == 1
        evidence["checks"]["persistence_and_restart"] = {"slide_restored": True, "media_restored_and_decoded_again": True, "timer_restored_paused": True}
        restarted.stop()
        for name, binary in evidence["binaries"].items():
            assert sha256(binary["path"]) == binary["sha256"], f"Binary changed during verification: {name}"
        evidence["checks"]["explicit_shutdown_clean"] = True
        evidence["status"] = "passed"
    except Exception as error:
        evidence["status"] = "failed"
        evidence["error"] = str(error)
        (directory / "failure.log").write_text(traceback.format_exc())
    finally:
        for runtime in runtimes:
            runtime.cleanup()
        payload = json.dumps(evidence, ensure_ascii=False, indent=2) + "\n"
        (directory / "evidence.json").write_text(payload)
        (directory.parent / "evidence.json").write_text(payload)
    print(json.dumps({"status": evidence["status"], "fixture": str(media_path), "evidence": str(directory / "evidence.json")}, ensure_ascii=False, indent=2))
    if evidence["status"] != "passed":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
