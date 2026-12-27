#!/usr/bin/env python3
"""Exercise real decoder controls with generated clips, an ephemeral port and silent sinks."""
import argparse
import os
from pathlib import Path
import tempfile
import time
import urllib.error
import uuid

from verify_media_process import Runtime, command, slide


def wait_for(read, predicate, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = read()
        if predicate(value):
            return value
        time.sleep(.01)
    raise AssertionError(f"Timed out waiting for transport, last value {value}")


def asset(path, name, looping=False):
    return dict(id=name, name=name, path=str(path), looping=looping, muted=False,
                kind="audio" if path.suffix == ".wav" else "video")


def control(runtime, endpoint, name, action, **args):
    assert runtime.http(endpoint, dict(media_id=name, action=action, **args), "PUT")[0] == 202


def check_playback(runtime, clip):
    name = clip["id"]
    endpoint = "/audio/transport" if clip["kind"] == "audio" else "/media/transport"

    def read():
        status = runtime.json(endpoint)
        assert not status["error"], status
        return status

    def send(action, **args):
        control(runtime, endpoint, name, action, **args)

    runtime.apply(dict(type="set_media", media=clip))
    # Check the first ready status. Waiting for duration separately hides the
    # race where GStreamer was still opening the file and rejected the seek.
    ready = wait_for(read, lambda s: s["media_id"] == name and s["available"])
    assert ready["has_audio"] and ready["duration_seconds"], ready
    send("seek", seconds=1.5)
    wait_for(read, lambda s: 1.45 <= s["position_seconds"] < 2.5)
    send("pause")
    paused = wait_for(read, lambda s: not s["playing"])
    assert not paused["ended"] and not paused["audio_peak_db"], paused
    send("seek_relative", seconds=-30)
    wait_for(read, lambda s: not s["playing"] and s["position_seconds"] < .01)
    send("go_to_end", seconds_before=.3)
    wait_for(read, lambda s: abs(s["duration_seconds"] - s["position_seconds"] - .3) < .05)
    send("play")
    ended = wait_for(read, lambda s: s["ended"])
    assert not ended["playing"] and not ended["audio_rms_db"], ended
    send("play")
    restart = wait_for(read, lambda s: s["playing"])
    assert not restart["ended"] and restart["position_seconds"] < 1, restart
    wait_for(read, lambda s: .1 < s["position_seconds"] < 1.5)
    send("pause")
    wait_for(read, lambda s: not s["playing"])


def check_preload(runtime, path):
    upcoming = dict(slide("next-slide", "Next"), media=asset(path, "next", looping=True))
    runtime.apply(dict(type="take", presentation_name="Test", slide=slide("now", "Now"), next=upcoming))
    wait_for(lambda: runtime.json("/media/prepared"), lambda s: s.get("media_id") == "next")
    assert runtime.json("/media/transport")["media_id"] == "video"
    runtime.apply(dict(type="take", presentation_name="Test", slide=upcoming, next=None))
    endpoint = "/media/transport"
    wait_for(lambda: runtime.json(endpoint), lambda s: s["media_id"] == "next" and s["playing"])
    try:
        control(runtime, endpoint, "video", "pause")
    except urllib.error.HTTPError as error:
        assert error.code == 409, error
    else:
        raise AssertionError("A stale pause was accepted for the replacement clip")
    control(runtime, endpoint, "next", "go_to_end", seconds_before=.4)
    wait_for(lambda: runtime.json(endpoint), lambda s: s["position_seconds"] > 3)
    loop = wait_for(lambda: runtime.json(endpoint), lambda s: .1 < s["position_seconds"] < 1.5)
    assert loop["playing"] and not loop["ended"] and not loop["error"], loop


def check_bad_file(runtime, directory):
    path = directory / "broken.mp4"
    path.write_bytes(b"not a media stream")
    runtime.apply(dict(type="set_media", media=asset(path, "broken")))

    def failed(status):
        if status["media_id"] != "broken":
            return False
        assert not status["available"] and not status["playing"], status
        return status["error"]

    wait_for(lambda: runtime.json("/media/transport"), failed)


def main():
    root = Path(__file__).resolve().parents[3]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=root / "target/debug")
    parser.add_argument("--plugins", type=Path, default=root / ".local/runtime/gstreamer-1.0")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ekkya-transport-") as tmp:
        directory = Path(tmp)
        audio, video = directory / "tone.wav", directory / "test.mp4"
        command("ffmpeg", "-v", "error", "-f", "lavfi", "-i",
                "sine=frequency=400:sample_rate=48000", "-t", "4", str(audio))
        command("ffmpeg", "-v", "error", "-f", "lavfi", "-i",
                "testsrc2=size=320x240:rate=24", "-i", str(audio), "-t", "4",
                "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", str(video))
        env = dict(os.environ, EKKYA_TEST_SILENT="1", GST_PLUGIN_PATH_1_0=str(args.plugins.resolve()),
                   GST_REGISTRY_1_0=str(directory / "registry.bin"))
        runtime = Runtime(root, directory, directory / "state", "transport-" + uuid.uuid4().hex,
                          env, args.bin_dir.resolve(), args.plugins.resolve())
        try:
            check_playback(runtime, asset(audio, "audio"))
            check_playback(runtime, asset(video, "video"))
            check_preload(runtime, video)
            check_bad_file(runtime, directory)
            runtime.apply(dict(type="clear", layer=None))
            for endpoint in ("/media/transport", "/audio/transport"):
                wait_for(lambda: runtime.json(endpoint), lambda s: s["media_id"] is None)
            runtime.stop()
        finally:
            runtime.cleanup()
    print("Passed: WAV, H.264/AAC, immediate seek, pause, replay, preload, loop, stale controls, failure, clear")


if __name__ == "__main__":
    main()
