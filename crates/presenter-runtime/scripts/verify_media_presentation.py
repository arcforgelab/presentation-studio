#!/usr/bin/env python3
"""GPU media acceptance on two isolated native windows and an offline H.264 file.

Run with python scripts/verify_virtual_displays.py python \
    crates/presenter-runtime/scripts/verify_media_presentation.py --output NEW_DIR
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
import urllib.request
import uuid

from PIL import Image


def eventually(fn, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = fn()
        if result:
            return result
        time.sleep(0.05)
    raise TimeoutError(fn.__name__)


def near(actual, expected, tolerance=3):
    assert max(abs(a - b) for a, b in zip(actual, expected)) <= tolerance, (actual, expected)


def verify_end_modes(root, call, act, media, readbacks, recorded):
    # A visible blue base distinguishes Clear from an opaque black rectangle.
    base, black = (24, 56, 120), (0, 0, 0)
    def actuate():
        return act(type="set_screen_color", color=[*base, 255])

    def windows():
        return call("/displays")["windows"]

    monitors = eventually(lambda: call("/displays")["monitors"])
    assert len(monitors) == 2 and all(m["name"].startswith("Virtual-") for m in monitors)
    assert all(m["width"] * 9 == m["height"] * 16 for m in monitors), monitors
    outputs = [dict(id=key, name=key, role="audience", width=width, height=360, enabled=True,
                    target=dict(kind="system", monitor=monitors[i]["id"], fullscreen=True),
                    layers={}) for i, (key, width) in enumerate([("wide", 640), ("square", 360)])]
    act(type="set_outputs", outputs=outputs)
    eventually(lambda: all(windows().get(o["id"], {}).get("monitor") == o["target"]["monitor"]
                           for o in outputs))
    actuate()
    # Trim off two unwanted colours. Double playback speed turns the middle
    # four seconds into two one-second patches at the output.
    graph = ";".join(f"color={color}:s=640x360:r=30:d={d}[s{i}]"
                     for i, (color, d) in enumerate([("red", 1), ("lime", 2),
                                                     ("blue", 2), ("yellow", 1)]))
    graph += ";[s0][s1][s2][s3]concat=n=4:v=1:a=0"
    subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", graph, "-c:v", "libx264",
                    "-threads", "2", "-pix_fmt", "yuv420p", root / "timing.mp4"], check=True)
    fps = 20
    spec = dict(source="wide", directory=str(root), width=640, height=360, fps=fps,
                kbps=5000, codec="h264", target="disk")
    samples = {}
    def index():
        return call("/capture")["frames"]

    def inspect(top, bottom, tolerance=3):
        revision = actuate()
        views = readbacks(revision)
        for im in views:
            near(im.getpixel((im.width // 2, im.height // 3)), top, tolerance)
            near(im.getpixel((im.width // 2, 2 * im.height // 3)), bottom, tolerance)
        # The square canvas has black bars outside its logical screen.
        edges = [im.getpixel((im.width // 12, im.height // 3)) for im in views]
        near(min(edges, key=sum), black, tolerance)
        near(max(edges, key=sum), top, tolerance)
        return revision

    def play(asset):
        before = windows()
        start = index()
        act(type="play_bin_media", media=dict(asset, looping=False), collection=None)
        def painted():
            after = windows()
            return all(after[k]["media_frames"] > before[k]["media_frames"] for k in before)
        eventually(painted)
        return start

    call("/capture/start", {"spec": spec}, "PUT")
    recorded(8)
    # Warm the recorder's image pipeline before measuring short transitions.
    play(media("green.png", scale="stretch"))
    recorded(index() + 6)
    act(type="clear", layer="media")
    inspect(base, base)
    recorded(index() + 5)
    settings = dict(scale="stretch", crop=dict(left=240, source_width=960, source_height=720),
                    rotation="r90", flip_y=True, effects=dict(invert=True, saturation=-25,
                                                             contrast=-20, brightness=5))
    def expected(rgb):
        y = sum(x * k for x, k in zip(rgb, (.2126, .7152, .0722)))
        return tuple(round(255 - ((.75 * x + .25 * y - 127.5) * .8 + 127.5 + 12.75))
                     for x in rgb)
    top, bottom = expected((0, 255, 0)), expected((255, 0, 0))
    for end in ("black", "clear", "fade_black", "fade_clear"):
        start = play(media("patches.png", end=end, duration_ms=1600,
                           transition_ms=800, **settings))
        front = inspect(top, bottom)
        initial = windows()
        eventually(lambda: call("/state")["revision"] > front)
        if end == "fade_clear":
            eventually(lambda: call("/state")["media"] is None)
        final = base if end.endswith("clear") else black
        back = inspect(final, final)
        changes = [windows()[k]["frames"] - initial[k]["frames"] for k in initial]
        if end.startswith("fade"):
            assert min(changes) >= 4, (end, changes)
        recorded(index() + 6)
        samples[end] = dict(start=start, stop=index(), front=front, back=back,
                            window_frames=changes, target=final)
        act(type="clear", layer="media")
        inspect(base, base)
        recorded(index() + 5)

    start = play(media("timing.mp4", in_ms=1000, out_ms=5000, rate_percent=200,
                       end="clear", transition_ms=0, scale="stretch"))
    def elapsed(t):
        def ready():
            state = call("/media/transport")
            return state if state["available"] and state["position_seconds"] >= t else None
        return eventually(ready)
    transport = elapsed(.10)
    assert abs(transport["duration_seconds"] - 2.) < .05, transport
    green, blue = (0, 255, 0), (0, 0, 255)
    first = inspect(green, green, 35)
    elapsed(1.10)
    second = inspect(blue, blue, 35)
    eventually(lambda: call("/state")["media"] is None)
    inspect(base, base)
    recorded(index() + 6)
    call("/capture/stop", {})
    eventually(lambda: not call("/capture")["running"])
    status = call("/capture")
    assert not status["error"], status
    # Read the central two patches from every encoded frame without caching
    # an entire raw 640x360 movie in memory.
    def pixels(y):
        raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", status["path"], "-an",
                                       "-vf", f"crop=16:16:312:{y-8},scale=1:1",
                                       "-fps_mode", "passthrough", "-pix_fmt", "rgb24",
                                       "-f", "rawvideo", "-"])
        assert len(raw) == 3 * status["frames"]
        return list(zip(raw[::3], raw[1::3], raw[2::3]))
    upper, lower = pixels(120), pixels(240)
    def distance(a, b):
        return max(abs(x-y) for x, y in zip(a, b))
    for mode, s in samples.items():
        target = s["target"]
        count = 0
        for series, colour in [(upper, top), (lower, bottom)]:
            patch = series[s["start"]:s["stop"]]
            active = [n for n, px in enumerate(patch) if distance(px, colour) <= 12]
            assert len(active) >= fps, (mode, active, patch)
            near(patch[-1], target, 12)
            mixed = patch[active[-1]+1:]
            fading = [px for px in mixed if distance(px, target) > 12]
            count = len(fading)
            assert (6 <= count <= 20) if mode.startswith("fade") else count == 0, (mode, patch)
            channel = max(range(3), key=lambda i: abs(colour[i] - target[i]))
            for px in fading:
                factor = ((px[channel] - target[channel])
                          / (colour[channel] - target[channel]))
                near(px, [round(a * factor + b * (1 - factor))
                          for a, b in zip(colour, target)], 22)
        s["mixed"] = count
    segment = upper[start:]
    counts = [sum(distance(px, color) < 35 for px in segment) for color in (green, blue)]
    assert all(12 <= n <= 28 for n in counts), (counts, segment)
    assert all(min(distance(px, c) for c in (base, green, blue)) < 35 for px in segment), segment
    order = [distance(px, blue) < distance(px, green)
             for px in segment if distance(px, base) >= 35]
    assert order == sorted(order), segment
    result = dict(windows=windows(), driver=os.getenv("VK_DRIVER_FILES"), recording=status["path"],
                  frames=status["frames"], photos=samples, video_frames=counts,
                  video_revisions=[first, second], duration=transport["duration_seconds"])
    (root / "verified.json").write_text(json.dumps(result, indent=2) + "\n")
    print(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--plugins", type=Path, default=Path(".local/runtime/gstreamer-1.0"))
    parser.add_argument("--sequences", action="store_true",
                        help="Test four photo ends and trimmed video on two full-screen virtual outputs")
    args = parser.parse_args()
    if os.getenv("WAYLAND_DISPLAY") != "wayland-studio-test" or os.getenv("DISPLAY"):
        parser.error("Use the private Wayland session from scripts/verify_virtual_displays.py")
    root = args.output.resolve()
    root.mkdir(parents=True, exist_ok=False)
    frames = root / "captures"
    source = Image.new("RGB", (480, 360), "black")
    source.paste("red", (120, 0, 300, 360))
    source.paste("lime", (300, 0, 480, 360))
    source.save(root / "patches.png")
    Image.new("RGB", (100, 100), "lime").save(root / "green.png")
    subprocess.run(["ffmpeg", "-v", "error", "-loop", "1", "-i", root / "patches.png",
                    "-t", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-threads", "2",
                    root / "patches.mp4"], check=True)
    instance = str(uuid.uuid4())
    env = dict(os.environ, EKKYA_TEST_SILENT="1", GST_REGISTRY_1_0=str(root / "registry.bin"),
               GST_PLUGIN_PATH_1_0=str(args.plugins.resolve()))
    log = root / "runtime.log"
    with log.open("w") as stderr:
        process = subprocess.Popen([
            args.bin_dir / "presenter-runtime", "--port", "0", "--instance-id", instance,
            "--state-dir", root / "state", "--capture-dir", frames,
            "--gst-plugin-path", args.plugins.resolve(),
        ], env=env, stdout=subprocess.DEVNULL, stderr=stderr)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def alive():
        if process.poll() is not None:
            raise RuntimeError(log.read_text()[-1800:])
        return re.search(r"listening on (http://127\.0\.0\.1:\d+)", log.read_text())

    def call(path, body=None, method=None):
        alive()
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(url + path, data, {"Content-Type": "application/json"}, method=method)
        with opener.open(req, timeout=5) as response:
            result = response.read()
            return json.loads(result) if result else None

    def act(**command):
        result = call("/command", dict(command=command, protocol_version=health["protocol_version"],
                                       request_id=str(uuid.uuid4())))
        assert result["accepted"], result
        return result["state"]["revision"]

    def media(name, **presentation):
        return dict(id=str(uuid.uuid4()), name=name, path=str(root / name),
                    kind="video" if name.endswith(".mp4") else "image",
                    looping=True, muted=True, presentation=presentation)

    def take(asset, announcement=False):
        field = "announcement_frames" if announcement else "media_frames"
        before = call("/displays")["windows"]
        if announcement:
            overlay = dict(id="overlay", name="Overlay", group="QA", width=640, height=360,
                           background=[0] * 4, notes="", objects=[], transition_ms=0, media=asset)
            act(type="set_overlay", layer="announcements", slides=[overlay])
        else:
            act(type="set_media", media=asset)

        def published():
            windows = call("/displays")["windows"]
            return all(windows[k][field] > before[k][field] for k in before)

        eventually(published)

    def readbacks(revision=None):
        # A fresh revision after publication avoids taking a screenshot of
        # the previously held frame while the decoder starts.
        if revision is None:
            revision = act(type="set_screen_color", color=[0, 0, 0, 255])

        def images():
            alive()
            results = {}
            for path in frames.glob(f"output-*-{revision}.png"):
                try:
                    with Image.open(path) as im:
                        results[path.name if args.sequences else im.size] = im.convert("RGB")
                except OSError:
                    return None  # PNG is still being written.
            if len(results) == 2:
                if args.sequences:
                    return list(results.values())
                return results[(640, 360)], results[(360, 360)]

        return eventually(images)

    def recorded(count):
        def check():
            status = call("/capture")
            assert not status["error"], status
            return status["frames"] >= count
        eventually(check)

    owned = False
    try:
        url = eventually(alive)[1]
        health = call("/health")
        assert health["pid"] == process.pid and health["instance_id"] == instance
        owned = True
        if args.sequences:
            return verify_end_modes(root, call, act, media, readbacks, recorded)
        outputs = [dict(id=key, name=key, role="audience", width=width, height=360,
                        enabled=True, target=dict(kind="system", monitor=None, fullscreen=False),
                        layers={}) for key, width in [("wide", 640), ("square", 360)]]
        act(type="set_outputs", outputs=outputs)
        eventually(lambda: len(call("/displays")["windows"]) == 2)
        act(type="set_media_transition", milliseconds=0)
        crop = dict(left=240, source_width=960, source_height=720)
        settings = dict(crop=crop, rotation="r90", flip_y=True, effects=dict(invert=True))
        magenta, cyan, green = (255, 0, 255), (0, 255, 255), (0, 255, 0)
        take(media("patches.png", scale="blur", **settings))
        wide, square = readbacks()
        for im in (wide, square):
            near(im.getpixel((im.width // 2, 178)), magenta)
            near(im.getpixel((im.width // 2, 181)), cyan)
        edge = wide.getpixel((610, 178))
        assert 15 < edge[1] < 125 and edge[0] > 130 and edge[2] > 245, edge
        take(media("patches.png", scale="fit", align="right", **settings))
        wide, square = readbacks()
        near(wide.getpixel((100, 90)), (0, 0, 0))
        near(square.getpixel((100, 90)), magenta)
        near(wide.getpixel((500, 270)), cyan)
        marker = dict(id="marker", name="Marker", visible=True, rotation=0,
                      rect=dict(x=540, y=10, width=85, height=45),
                      content=dict(kind="shape", shape="rectangle", fill=[255] * 4,
                                   stroke=[0] * 4, stroke_width=0))
        slide = dict(id="fixed", name="Fixed", group="QA", width=640, height=360,
                     background=[0] * 4, objects=[marker], notes="", transition_ms=0)
        act(type="take", presentation_name="QA", slide=slide, next=None)
        spec = dict(source="wide", directory=str(root), width=640, height=360,
                    fps=20, kbps=5000, codec="h264", target="disk")
        call("/capture/start", {"spec": spec}, "PUT")
        recorded(8)
        take(media("green.png", scale="stretch", transition_ms=800, foreground=True))
        recorded(call("/capture")["frames"] + 24)
        assert call("/state")["media_transition_ms"] == 0
        take(media("patches.png", crop=crop, rotation="r90", align="left",
                   effects=dict(saturation=-100), transition_ms=0), announcement=True)
        recorded(call("/capture")["frames"] + 8)
        wide, square = readbacks()
        near(wide.getpixel((100, 90)), (54,) * 3)
        near(square.getpixel((100, 270)), (182,) * 3)
        near(wide.getpixel((500, 90)), green)
        call("/capture/stop", {})
        eventually(lambda: not call("/capture")["running"])
        status = call("/capture")
        assert not status["error"], status
        raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", status["path"], "-an",
                                       "-fps_mode", "passthrough", "-pix_fmt", "rgb24",
                                       "-f", "rawvideo", "-"])
        stride = 640 * 360 * 3
        assert len(raw) == stride * status["frames"]

        def sample(n, x, y):
            off = n * stride + (y * 640 + x) * 3
            return tuple(raw[off:off + 3])

        near(sample(0, 580, 30), (255,) * 3, 12)
        near(sample(-1, 580, 30), green, 12)
        near(sample(0, 500, 90), magenta, 12)
        near(sample(0, 500, 270), cyan, 12)
        near(sample(-1, 100, 90), (54,) * 3, 12)
        near(sample(-1, 100, 270), (182,) * 3, 12)
        near(sample(-1, 500, 90), green, 12)
        mixed = 0
        for n in range(status["frames"]):
            r, g, b = sample(n, 500, 90)
            if 30 < g < 225:
                near((r, g, b), (255 - g, g, 255 - g), 15)
                # A white slide marker lies between the outgoing background
                # and incoming foreground. Other areas remain transparent.
                near(sample(n, 580, 30), (255 - g, 255, 255 - g), 15)
                near(sample(n, 100, 90), (0, g, 0), 15)
                near(sample(n, 500, 270), (0, 255, 255 - g), 15)
                mixed += 1
        assert 6 <= mixed <= 18, mixed
        act(type="clear", layer="announcements")
        take(media("patches.mp4", scale="fill", transition_ms=300, **settings))
        wide, square = readbacks()
        for im in (wide, square):
            near(im.getpixel((100, 90)), magenta, 35)
            near(im.getpixel((100, 270)), cyan, 35)
        near(wide.getpixel((580, 30)), (255,) * 3)
        result = dict(backend=env.get("WGPU_BACKEND", "auto"), driver=env.get("VK_DRIVER_FILES"),
                      windows=call("/displays")["windows"], blur=edge,
                      recording=status["path"], frames=status["frames"], mixed=mixed)
        (root / "verified.json").write_text(json.dumps(result, indent=2) + "\n")
        print(result)
    finally:
        try:
            if owned and process.poll() is None:
                call("/shutdown", {})
                process.wait(timeout=10)
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=5)


if __name__ == "__main__":
    main()
