#!/usr/bin/env bash
# Exercise the inspector and a private headless runtime. No output windows,
# existing application profile, external services or audio device are needed.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
mkdir -m 700 "$root"/{home,run,tmp}
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export HOME="$root/home" XDG_RUNTIME_DIR="$root/run" TMPDIR="$root/tmp"
export XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_CONFIG_HOME="$HOME/.config"
export GST_REGISTRY_1_0="$root/registry.bin" EKKYA_TEST_SILENT=1
export EKKYA_MONITOR_FIXTURES="$root"
export EKKYA_MONITOR_WORKER="${CARGO_TARGET_DIR:-$PWD/target}/debug/presenter-media-worker"
if [[ -z "${PRESENTER_GST_PLUGIN_PATH:-}" && -d .local/runtime/gstreamer-1.0 ]]; then
    export PRESENTER_GST_PLUGIN_PATH="$PWD/.local/runtime/gstreamer-1.0"
fi
ffmpeg -v error -f lavfi -i testsrc2=size=1920x1080:rate=15 \
    -f lavfi -i sine=frequency=440:sample_rate=48000 -t 4 -c:v libx264 -threads 3 \
    -preset ultrafast -c:a aac "$root/clip.mp4"
ffmpeg -v error -f lavfi -i sine=frequency=660:sample_rate=48000 -t 3 "$root/clip.wav"
nice -n 12 cargo build --offline --locked -j 1 -p presenter-media --bin presenter-media-worker
nice -n 12 cargo test --offline --locked -j 1 -p presenter --bin presenter media_monitor::tests -- --include-ignored
if compgen -G "$TMPDIR/ekkya-monitor-*" >/dev/null; then
    echo "Preview worker mapping left behind" >&2
    exit 1
fi
nice -n 12 cargo build --offline --locked -j 1 -p presenter-runtime --bin presenter-runtime
nice -n 12 python3 -B scripts/verify_clip_audio.py --bin-dir "$(dirname -- "$EKKYA_MONITOR_WORKER")"
PYTHONPATH=crates/presenter-runtime/scripts python3 -B - <<'PY'
import os
from pathlib import Path
import time
import uuid
from verify_media_transport import Runtime, asset, check_playback, wait_for

fixtures = Path(os.environ["EKKYA_MONITOR_FIXTURES"])
runtime = Runtime(Path.cwd(), fixtures, fixtures / "state", "monitor-" + uuid.uuid4().hex,
                  os.environ.copy(), Path(os.environ["EKKYA_MONITOR_WORKER"]).resolve().parent,
                  Path(os.environ["PRESENTER_GST_PLUGIN_PATH"]) if os.getenv("PRESENTER_GST_PLUGIN_PATH") else None)
try:
    for name, endpoint in [("clip.wav", "/audio/transport"), ("clip.mp4", "/media/transport")]:
        source = asset(fixtures / name, name)
        source["presentation"] = dict(in_ms=500, out_ms=2500, rate_percent=50)
        check_playback(runtime, source)
        slow = runtime.json(endpoint)
        assert slow["duration_seconds"] == 4, slow

        # A two-second source interval at double speed lasts a second.
        source.update(id=name + "-fast", presentation=dict(in_ms=500, out_ms=2500, rate_percent=200))
        runtime.apply(dict(type="set_media", media=source))
        read = lambda: runtime.json(endpoint)
        first = wait_for(read, lambda s: s["media_id"] == source["id"] and s["playing"])
        started = time.monotonic()
        assert first["duration_seconds"] == 1, first
        end = wait_for(read, lambda s: s["ended"])
        elapsed = time.monotonic() - started + first["position_seconds"]
        assert .7 <= elapsed < 1.8 and end["position_seconds"] == 1, (elapsed, end)
        print(name, "50% and 200% trimmed playback, seek and replay passed, measured", round(elapsed, 3), "s")

    source.update(id="loop", looping=True)
    runtime.apply(dict(type="set_media", media=source))
    wait_for(read, lambda s: s["media_id"] == "loop" and s["position_seconds"] > .6)
    loop = wait_for(read, lambda s: s["position_seconds"] < .3)
    assert loop["playing"] and not loop["ended"] and not loop["error"], loop
    runtime.apply(dict(type="clear", layer=None))
    workspace = runtime.json("/workspace")
    settings = workspace.setdefault("settings", {})
    settings.setdefault("main_audio", {})["gain_db"] = -3.
    settings.setdefault("inspector_audio", {})["gain_db"] = -18.
    runtime.http("/workspace", workspace, "PUT")
    for name, endpoint in [("clip.wav", "/audio/transport"), ("clip.mp4", "/media/transport")]:
        quiet = dict(asset(fixtures / name, "quiet", looping=True), presentation=dict(gain_db=-6))
        loud = dict(asset(fixtures / name, "loud", looping=True), presentation=dict(gain_db=6))
        for item in [quiet, loud, quiet]:
            runtime.apply(dict(type="set_media", media=item))
            playing = wait_for(lambda: runtime.json(endpoint), lambda s:
                s["media_id"] == item["id"] and s["playing"] and s["audio_peak_db"]
                and s["position_seconds"] >= .25)
            # Both synthetic sources start with a -18.06 dBFS sine wave.
            peak = max(playing["audio_peak_db"])
            expected = -18.06 - 3. + item["presentation"]["gain_db"]
            assert abs(peak - expected) < 1., (name, item, playing)
            print(name, item["id"], "with main output at -3 dB:", round(peak, 2), "dBFS")
        runtime.apply(dict(type="clear", layer=None))
    runtime.stop()
    print("Trimmed loop passed")
finally:
    runtime.cleanup()
PY
