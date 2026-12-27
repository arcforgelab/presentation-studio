#!/usr/bin/env python3
"""Linux acceptance test for the inspector, PCM recorder and a private headless runtime."""
import argparse
import json
import math
import os
from pathlib import Path
import select
import struct
import subprocess
import sys
import tempfile
import time
import uuid
import wave

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "crates/presenter-runtime/scripts"))
from verify_media_transport import Runtime, asset, wait_for

HZ = 48000
CLIP = dict(in_ms=0, out_ms=None, rate_percent=100)


def tone(channel, frame):
    return round(4096 / (channel + 1) * math.sin(2 * math.pi * (400 + 300 * channel) * frame / HZ))


def fixture(folder, count):
    path = folder / f"source-{count}.wav"
    with wave.open(str(path), "wb") as out:
        out.setparams((count, 2, HZ, 0, "NONE", "not compressed"))
        block = b"".join(struct.pack("<h", tone(ch, n)) for n in range(HZ // 10) for ch in range(count))
        out.writeframes(block * 40)
    return path


def channels():
    return [dict(outputs=1 << ch, gain_db=0, muted=False, solo=False) for ch in range(8)]


class Decoder:
    def __init__(self, folder, bins, env, path, *args):
        tag = folder / uuid.uuid4().hex
        self.proc = subprocess.Popen(
            [bins / "presenter-media-worker", "--file", path, "--mmap", tag,
             "--parented", "--silent-output", *args],
            env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.proc.kill()
        self.proc.wait(timeout=5)
        self.proc.stdin.close()
        self.proc.stdout.close()

    def send(self, **action):
        self.proc.stdin.write(json.dumps(action).encode() + b"\n")

    def wait(self, predicate):
        until = time.monotonic() + 15
        status = None
        while time.monotonic() < until:
            if not select.select([self.proc.stdout], [], [], max(0, until - time.monotonic()))[0]:
                break
            line = self.proc.stdout.readline()
            assert line, ("worker exited", status)
            status = json.loads(line)
            assert not status["error"], status
            if predicate(status):
                return status
        raise AssertionError(("timeout", status))


def near(actual, expected):
    return len(actual) == len(expected) and all(abs(a-b) < .25 for a, b in zip(actual, expected))


def inspector(folder, bins, env, count):
    source = fixture(folder, count)
    with Decoder(folder, bins, env, source, "--inspector", "--paused", "--loop") as worker:
        ready = worker.wait(lambda s: s["available"])
        assert ready["source_channels"] == count and not ready["source_peak_db"], ready
        worker.send(action="play")

        def check(target):
            status = worker.wait(lambda s: near(s["audio_peak_db"], target)
                                 and len(s["source_peak_db"]) == count)
            assert near(status["source_peak_db"][:2], [-18.06, -24.08][:count]), status
            assert status["seek_count"] == 0, status

        rows = channels()
        if count == 1:
            check([-18.06, -18.06])
            rows[0]["gain_db"] = 6
            worker.send(clip=dict(CLIP, audio=dict(channels=rows)))
            check([-12.06, -12.06])
            worker.send(clip=dict(CLIP, audio=dict(channels=rows, manual_mapping=True)))
            check([-12.06, -120])
        else:
            if count == 2:
                check([-18.06, -24.08])
            rows[0].update(gain_db=6, outputs=2)
            rows[1].update(gain_db=-6, outputs=1)
            worker.send(clip=dict(CLIP, audio=dict(channels=rows)))
            check([-30.08, -12.06])
            rows[0]["solo"] = True
            worker.send(clip=dict(CLIP, audio=dict(channels=rows)))
            check([-120, -12.06])
            rows[0]["muted"] = True
            worker.send(clip=dict(CLIP, audio=dict(channels=rows)))
            check([-120, -120])
        worker.send(action="pause")
        paused = worker.wait(lambda s: not s["playing"])
        assert not paused["source_peak_db"] and not paused["audio_peak_db"], paused
        worker.send(action="seek", seconds=1.5)
        moved = worker.wait(lambda s: s["seek_count"] > 0)
        assert not moved["source_peak_db"] and not moved["audio_peak_db"], moved
        print(f"Inspector passed for {count} source channels, live routing and meter reset")
    if count == 8:
        # Exercise the high bit of the assignment mask and fan-out from a
        # single source to two distinct internal channels.
        rows = channels()
        for row in rows:
            row["outputs"] = 0
        rows[7].update(outputs=0x81, gain_db=6)
        mix = dict(channels=8, matrix=[[i == j for i in range(8)] for j in range(8)],
                   mute=[False] * 8, solo=[False] * 8)
        clip = dict(CLIP, audio=dict(channels=rows))
        with Decoder(folder, bins, env, source, "--inspector", "--loop",
                     "--clip", json.dumps(clip), "--audio-mix", json.dumps(mix)) as worker:
            data = worker.wait(lambda s: s["source_peak_db"] and s["audio_peak_db"])
            assert near(data["audio_peak_db"], [-30.12] + [-120] * 6 + [-30.12]), data
            print("8x8 routing passed, input 8 feeds outputs 1 and 8 at +6 dB")


def pcm(folder, bins, env, source, edited):
    # The entire 400 ms clip fits in the recorder's 500 ms stereo f32 ring.
    path = folder / f"audio-{edited}.pcm"
    path.write_bytes(bytes(64 + HZ * 8 // 2))
    clip = dict(CLIP, in_ms=400, out_ms=800)
    if edited:
        rows = channels()
        rows[0].update(outputs=2, gain_db=-6)
        rows[1].update(outputs=1, gain_db=6)
        clip["audio"] = dict(ramp_in_ms=100, ramp_out_ms=200, channels=rows)
    with Decoder(folder, bins, env, source, "--pcm", path, "--clip", json.dumps(clip)) as worker:
        worker.wait(lambda s: s["ended"])
    data = path.read_bytes()
    size = int.from_bytes(data[:8], "little")
    assert size == 19200 * 8, size
    error = 0.
    for n, (left, right) in enumerate(struct.iter_unpack("<ff", data[64:64 + size])):
        l = tone(0, n % (HZ // 10)) / 32768
        r = tone(1, n % (HZ // 10)) / 32768
        if edited:
            gain = min(1., n / 4800, (19200 - n) / 9600)
            l, r = r * 10 ** .3 * gain, l * 10 ** -.3 * gain
        error = max(error, abs(left - l), abs(right - r))
    print(f"PCM edited={edited} 19200 stereo frames, peak absolute error {error:.9f}")
    assert error < .00001, error


def continuous_pcm(folder, bins, env, source):
    # A short leaky queue can discard unplayed samples even if both sinks run
    # on time. The ring wraps, but its monotonic byte cursor counts every frame.
    path = folder / "continuous.pcm"
    path.write_bytes(bytes(64 + HZ * 8 // 2))
    with Decoder(folder, bins, env, source, "--pcm", path) as worker:
        worker.wait(lambda s: s["ended"])
    frames = int.from_bytes(path.read_bytes()[:8], "little") // 8
    assert frames == 4 * HZ, frames
    print(f"Continuous PCM passed, {frames} stereo frames without drops")


def runtime_check(folder, bins, env, source):
    plugins = Path(env.get("PRESENTER_GST_PLUGIN_PATH", ROOT / ".local/runtime/gstreamer-1.0"))
    runtime = Runtime(ROOT, folder, folder / "state", "audio-" + uuid.uuid4().hex, env, bins, plugins)
    try:
        workspace = runtime.json("/workspace")
        # The swapped file inputs feed a swapped device matrix, which cancels
        # the swap but preserves the distinct gain on each source.
        workspace.setdefault("settings", {})["main_audio"] = dict(
            matrix=[[False, True], [True, False]], gain_db=-3.)
        runtime.http("/workspace", workspace, "PUT")
        rows = channels()
        rows[0].update(outputs=2, gain_db=6)
        rows[1].update(outputs=1, gain_db=-6)
        clip = dict(CLIP, audio=dict(channels=rows, ramp_in_ms=800, ramp_out_ms=1200))
        item = dict(asset(source, "routed"), presentation=clip)
        runtime.apply(dict(type="set_media", media=item))

        def read():
            status = runtime.json("/audio/transport")
            assert not status["error"], status
            return status

        def sample(start, end):
            status = wait_for(read, lambda s: s["audio_peak_db"] and start <= s["position_seconds"] <= end)
            return status["audio_peak_db"]

        intro = sample(.1, .45)
        steady = sample(1.2, 2.4)
        outro = sample(3.55, 3.9)
        assert near(steady, [-15.06, -33.08]), steady
        assert intro[0] < steady[0] - 3 and outro[0] < steady[0] - 3, (intro, steady, outro)
        print("Runtime passed, peak dBFS", [[round(v, 2) for v in pair] for pair in [intro, steady, outro]])
        runtime.stop()
    finally:
        runtime.cleanup()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/debug")
    bins = parser.parse_args().bin_dir.resolve()
    with tempfile.TemporaryDirectory(prefix="studio-clip-audio-") as tmp:
        folder = Path(tmp)
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CACHE_HOME=tmp,
                   XDG_RUNTIME_DIR=tmp, EKKYA_TEST_SILENT="1", GST_REGISTRY_1_0=str(folder / "registry.bin"))
        if "PRESENTER_GST_PLUGIN_PATH" in env or (ROOT / ".local/runtime/gstreamer-1.0").is_dir():
            env["GST_PLUGIN_PATH_1_0"] = env.get("PRESENTER_GST_PLUGIN_PATH", str(ROOT / ".local/runtime/gstreamer-1.0"))
        for count in [1, 2, 4, 8]:
            inspector(folder, bins, env, count)
        stereo = folder / "source-2.wav"
        pcm(folder, bins, env, stereo, False)
        pcm(folder, bins, env, stereo, True)
        continuous_pcm(folder, bins, env, stereo)
        runtime_check(folder, bins, env, stereo)


if __name__ == "__main__":
    main()
