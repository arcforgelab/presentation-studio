#!/usr/bin/env python3
"""Check bin sequencing with isolated synthetic assets and actual decoder EOS."""
import argparse
import json
import os
from pathlib import Path
import tempfile
import time
import uuid

from verify_media_process import Runtime, command, slide
from verify_media_transport import control, wait_for


def cue(path, name, **presentation):
    kind = {".png": "image", ".wav": "audio", ".mp4": "video"}[path.suffix]
    return dict(id=name, name=name, path=str(path), kind=kind,
                presentation=presentation, muted=False, looping=False)


def run(runtime, directory):
    still = directory / "still.png"
    command("ffmpeg", "-v", "error", "-f", "lavfi", "-i", "color=red:s=64x64",
            "-frames:v", "1", str(still))
    wav, clip = directory / "sine.wav", directory / "clip.mp4"
    command("ffmpeg", "-v", "error", "-f", "lavfi", "-i",
            "sine=frequency=440:sample_rate=48000", "-t", "1.2", str(wav))
    command("ffmpeg", "-v", "error", "-f", "lavfi", "-i",
            "testsrc2=size=160x96:rate=24", "-i", str(wav), "-t", "1.2",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", str(clip))
    first = cue(still, "first", duration_ms=220, delay_ms=180, next="next")
    second = cue(still, "second")
    third = cue(still, "third", duration_ms=150, next="first")
    song = cue(wav, "song", next="next")
    last_song = cue(wav, "last-song")
    video = cue(clip, "video", next="next")
    workspace = runtime.json("/workspace")
    workspace["media"] = [first, song, second, video, last_song, third]
    playlist = dict(id="ordered", name="Ordered", kind="media", asset_ids=[
        "second", "song", "third", "video", "first"])
    workspace["media_collections"] = [playlist]

    def save():
        assert runtime.http("/workspace", workspace, "PUT")[0] == 204

    def play(asset, collection=None):
        return runtime.apply(dict(type="play_bin_media", media=asset, collection=collection))

    def active(channel="media"):
        return (runtime.json("/state").get(channel) or {}).get("id")

    def expect(name, channel="media"):
        wait_for(lambda: active(channel), lambda value: value == name, timeout=12)

    def status():
        return runtime.json("/media/transport")

    def ready():
        return wait_for(status, lambda s: s["media_id"] == "video" and s["playing"] and
                        s["position_seconds"] > .05 and not s["ended"])

    # A click can precede workspace synchronisation.
    assert play(second)["media"]["id"] == "second"
    save()
    play(song)
    start = time.monotonic()
    assert play(first)["media"]["id"] == "second"
    expect("first")
    launched = time.monotonic()
    assert launched - start >= .17
    expect("second")
    elapsed = time.monotonic() - launched
    assert elapsed >= .19
    expect("last-song", "audio")
    assert active() == "second"
    print(f"Delay {launched - start:.3f}s, image {elapsed:.3f}s, independent WAV EOS passed")

    play(third, "ordered")
    expect("second")
    play(dict(third, presentation=dict(duration_ms=0, next="first")), "ordered")
    time.sleep(.25)
    assert active() == "third"
    play(first)
    runtime.apply(dict(type="clear", layer="media"))
    time.sleep(.25)
    assert active() is None and active("audio") == "last-song"
    play(first)
    runtime.apply(dict(type="set_media", media=third))
    time.sleep(.5)
    assert active() == "third"
    play(first)
    workspace["media"].remove(first)
    playlist["asset_ids"].remove("first")
    save()
    workspace["media"].insert(0, first)
    playlist["asset_ids"].append("first")
    save()
    time.sleep(.25)
    assert active() == "third"
    print("First, zero duration, clear, manual replacement and catalogue deletion passed")

    play(video, "ordered")
    ready()
    control(runtime, "/media/transport", "video", "pause")
    pause = wait_for(status, lambda s: not s["playing"])
    time.sleep(1.35)
    assert active() == "video" and not status()["ended"]
    control(runtime, "/media/transport", "video", "play")
    wait_for(status, lambda s: s["position_seconds"] > pause["position_seconds"] + .35)
    before = runtime.children()
    runtime.apply(dict(type="take", presentation_name="Test", slide=slide("text", "Text"), next=None))
    assert runtime.children() == before
    wait_for(status, lambda s: s["ended"])
    # A new click during the delayed next cue supersedes both that queue
    # and the old decoder's ended telemetry, even with the same media ID.
    play(video, "ordered")
    ready()
    time.sleep(.25)
    assert active() == "video"
    expect("first")
    time.sleep(.4)
    assert active() == "first"  # last in playlist, Next does not wrap
    print("Paused video, adjacent text cue, explicit replay and delayed playlist EOS passed")

    held = dict(video, presentation={})
    play(held)
    ready()
    wait_for(status, lambda s: s["ended"])
    assert active() == "video" and runtime.preview()[2] == (160, 96)
    for end in ("clear", "black", "fade_black", "fade_clear"):
        print("Checking", end)
        play(dict(video, presentation=dict(end=end, transition_ms=800)))
        ready()
        control(runtime, "/media/transport", "video", "go_to_end", seconds_before=.2)
        if end != "clear":
            view = wait_for(lambda: (runtime.json("/state")["media"] or {}).get("presentation", {}),
                            lambda p: p.get("scale") == "stretch")
            assert view["transition_ms"] == (0 if end == "black" else 800)
            assert runtime.preview()[2] == (2, 2)
        wait_for(status, lambda s: s["media_id"] is None)
        if end in ("clear", "fade_clear"):
            expect(None)
        else:
            assert active() == "video"
            # A subsequent operator commit must never persist the old decoder.
            runtime.apply(dict(type="set_message", text="checkpoint"))
            save()
            assert json.loads((directory / "state/show-state.json").read_text())[0]["media"] is None
    print("Hold, clear, black, fade-black, fade-clear and terminal persistence passed")


def main():
    root = Path(__file__).resolve().parents[3]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=root / "target/debug")
    parser.add_argument("--plugins", type=Path, default=root / ".local/runtime/gstreamer-1.0")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ekkya-sequence-") as tmp:
        directory = Path(tmp)
        env = dict(os.environ, EKKYA_TEST_SILENT="1", GST_PLUGIN_PATH_1_0=str(args.plugins.resolve()),
                   GST_REGISTRY_1_0=str(directory / "registry.bin"))
        runtime = Runtime(root, directory, directory / "state", "sequence-" + uuid.uuid4().hex,
                          env, args.bin_dir.resolve(), args.plugins.resolve())
        try:
            run(runtime, directory)
            runtime.stop()
        except Exception:
            for endpoint in ("/audio/transport", "/media/transport"):
                print(endpoint, runtime.json(endpoint))
            print(runtime.json("/state")["last_error"])
            print(runtime.log_path.read_text())
            raise
        finally:
            runtime.cleanup()


if __name__ == "__main__":
    main()
