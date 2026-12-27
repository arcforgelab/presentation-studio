#!/usr/bin/env python3
"""Verify timer completion without a UI, atomic macro changes and restart in a fresh show."""
from __future__ import annotations
import argparse
import copy
import json
from pathlib import Path
import socket
import subprocess
import time
import urllib.error
import urllib.request
import uuid

from verify_output_windows import eventually


def verify(binary, out):
    out.mkdir(parents=True)
    state_dir = out / "state"
    token = str(uuid.uuid4())
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    result = {}

    def call(path, data=None, method=None):
        body = None if data is None else json.dumps(data).encode()
        request = urllib.request.Request(base + path, body, {
            "Content-Type": "application/json", "X-Ekkya-Instance": token
        }, method=method)
        with opener.open(request, timeout=4) as response:
            return json.loads(response.read() or b"{}")

    def own():
        if proc.poll() is not None:
            raise RuntimeError("test show exited")
        info = call("/health")
        assert info["service"] == "presenter-runtime"
        assert info["instance_id"] == token and info["pid"] == proc.pid
        return info

    def apply(command):
        reply = call("/command", dict(
            protocol_version=own()["protocol_version"], request_id=str(uuid.uuid4()), command=command
        ))
        assert reply["accepted"], reply
        return reply["state"]

    def timer(key, seconds, **timing):
        return dict(id=key, name=key, duration_seconds=seconds, remaining_seconds=seconds,
                    running=False, timing=timing)

    def cue(t, action):
        return dict(type="control_timer", timer=t, action=action)

    def rows(state):
        return {t["id"]: t for t in state["timers"]}

    def finished(state):
        records = rows(state)
        return (not state["message"] and not records["end"]["running"]
                and records["end"]["remaining_seconds"] == 0
                and records["end"]["timing"]["phase"] == "finished"
                and records["up"]["remaining_seconds"] == 5
                and records["up"]["timing"]["phase"] == "finished"
                and records["overtime"]["remaining_seconds"] < 0)

    for cycle in range(2):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        base = f"http://127.0.0.1:{port}"
        with (out / f"show-{cycle}.log").open("w") as log:
            proc = subprocess.Popen([
                str(binary), "--instance-id", token, "--state-dir", str(state_dir),
                "--headless", "--port", str(port)
            ], stdin=subprocess.DEVNULL, stdout=log, stderr=log)
            try:
                eventually(own, "new isolated show")
                if cycle:
                    restored = call("/state")
                    assert finished(restored)
                    assert not any(t["running"] for t in restored["timers"])
                    assert restored["stage_message"] == "stage only"
                    assert rows(restored)["long"]["remaining_seconds"] < 58.5
                    result["restored_after_shutdown"] = True
                    break
                apply(dict(type="set_stage_message", text="stage only"))
                t = timer("long", 60)
                apply(cue(t, "start"))
                # Prepare a macro while the original timer is already running.
                before = call("/automation")
                configured = timer("long", 120)
                after = copy.deepcopy(before)
                after["macros"] = [dict(id="stop", name="Stop",
                                        commands=[cue(configured, "pause_configured")])]
                call("/automation/edit", dict(before=before, after=after), "PUT")
                unchanged = rows(call("/state"))["long"]
                assert unchanged["duration_seconds"] == 60 and unchanged["running"]
                try:
                    call("/automation/edit", dict(before=before, after=before), "PUT")
                except urllib.error.HTTPError as exc:
                    assert exc.code == 400
                else:
                    raise AssertionError("a stale edit was accepted")
                result["stale_action_rejected"] = True
                call("/automation/macros/stop/trigger", {})
                stopped = rows(call("/state"))["long"]
                assert stopped["remaining_seconds"] == 120 and not stopped["running"]
                assert stopped["duration_seconds"] == 120
                result["configured_stop"] = True
                apply(cue(t, "start_configured"))
                apply(cue(timer("up", 4, elapsed=True, end_seconds=5), "start"))
                apply(cue(timer("overtime", .55, allow_overrun=True), "start"))
                end = timer("end", 1.5)
                apply(cue(end, "reset_configured"))
                msg = dict(id="notice", name="Notice", body="Starts in {timer:end}",
                           until_timer=True, timers=[end])
                live = apply(dict(type="present_message", preset=msg, theme=None))
                assert live["message"] == "Starts in 00:00:02"
                # Observe the disk checkpoint before the first subsequent HTTP
                # request. An operator poll must not be required for expiration.
                def saved():
                    state = json.loads((state_dir / "show-state.json").read_text())[0]
                    return finished(state)

                eventually(saved, "timer and message checkpoint with no operator", 7)
                current = call("/state")
                assert finished(current)
                assert current["stage_message"] == "stage only"
                assert 50 < rows(current)["long"]["remaining_seconds"] < 58.6
                assert not call("/displays")["windows"]
                result.update(unattended_end=True, independent_timers=4,
                              message_cleared=True, stage_message_preserved=True)
                overtime = rows(current)["overtime"]
                paused = rows(apply(cue(overtime, "pause")))["overtime"]
                time.sleep(.18)
                assert rows(call("/state"))["overtime"] == paused
                result["negative_pause_stable"] = True
            finally:
                if proc.poll() is None:
                    try:
                        own()
                        call("/shutdown", {})
                        proc.wait(timeout=8)
                    finally:
                        if proc.poll() is None:
                            proc.terminate()
                            proc.wait(timeout=5)
                assert proc.returncode == 0
    result["passed"] = True
    (out / "evidence.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    verify(args.binary.absolute(), args.output.absolute())
