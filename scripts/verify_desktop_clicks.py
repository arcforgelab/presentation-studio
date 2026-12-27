#!/usr/bin/env python3
"""Drive the real Russian operator with XTest events in a private Xvfb only."""
import argparse
from ctypes import CDLL, c_char_p, c_int, c_ulong, c_void_p
import json
import os
from pathlib import Path
import re
import subprocess
import time
import urllib.request
import uuid
from contextlib import contextmanager

from PIL import ImageChops, ImageGrab
from capture_interface_states import allocated_port, owned_runtime_health, stop_operator, stop_capture_runtime
from capture_operator_reference import request
from verify_output_windows import eventually


def windows():
    tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
    entries = re.finditer(r'^\s*(0x[\da-f]+) "(Ekkya Studio.*?)".*?\s(\d+)x(\d+)[+-]\d+[+-]\d+\s+([+-]\d+)([+-]\d+)', tree, re.M)
    return {m[2]: (int(m[1], 16), *map(int, m.groups()[2:])) for m in entries}


def connect():
    # Decline XTest unless a private xvfb-run instance created the server.
    name = os.environ.get("DISPLAY", "")
    auth = Path(os.environ.get("XAUTHORITY", ""))
    if not (re.fullmatch(r":\d+", name) and "xvfb-run." in auth.parent.name and auth.is_file()):
        raise SystemExit("Run using xvfb-run with a private Xauthority")
    pid = int(Path("/tmp/.X" + name[1:] + "-lock").read_text().strip())
    if Path(f"/proc/{pid}/exe").resolve().name != "Xvfb":
        raise SystemExit("Only a private Xvfb server is supported")
    x = CDLL("libX11.so.6")
    xt = CDLL("libXtst.so.6")
    x.XOpenDisplay.argtypes = [c_char_p]
    x.XOpenDisplay.restype = c_void_p
    ptr = c_void_p(x.XOpenDisplay(name.encode()))
    if not ptr.value:
        raise SystemExit("Xvfb connection failed")
    x.XStringToKeysym.restype = c_ulong
    x.XKeysymToKeycode.argtypes = [c_void_p, c_ulong]
    return x, xt, ptr


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--record-tutorials", action="store_true",
                        help="Record the two local lessons on the isolated Russian demo desktop")
    parser.add_argument("--record-timers", action="store_true",
                        help="Record and verify a timer demonstration in a private Xvfb only")
    parser.add_argument("--capture-ui",action="store_true",help="Record via toolbar and check preset storage on isolated desktop")
    parser.add_argument("--interaction",action="store_true",help="Apply a preset, use quick search and change the audience look")
    parser.add_argument("--short-drags",action="store_true",help="Repeat short downward and upward playlist drags")
    parser.add_argument("--audio-ui",action="store_true",help="Exercise playlist tree, context menu and inline editing")
    parser.add_argument("--messages",action="store_true",help="Test timer token, live update and timed message dismissal")
    parser.add_argument("--colors", action="store_true", help="Check macro palette and symbol")
    parser.add_argument("--nested", action="store_true", help="Change timer action mode and test overlay auto-clear")
    parser.add_argument("--controls",action="store_true",help="Check audio, stage, overlay and macro collections on an isolated show")
    parser.add_argument("--timers",action="store_true",help="Run, edit, pause, reset, and finish all timer modes in a private demo")
    parser.add_argument("--resize", action="store_true", help="Drag and resize frameless tools using a private Openbox session")
    parser.add_argument("--midi-timers", action="store_true",
                        help="Connect a new ALSA test port to the isolated editor and drive timer 3")
    parser.add_argument("--midi",action="store_true",help="Exercise MIDI device creation and note map without opening hardware ports")
    parser.add_argument("--options",action="store_true",help="Exercise settings changes, sidebar search, labels and group mappings")
    parser.add_argument("--matrix",action="store_true",help="Verify per-device interactions on a private show")
    parser.add_argument("--preferences",action="store_true",help="Check screen configuration entry and all thirteen settings pages")
    parser.add_argument("--configure",action="store_true",help="Check fixed screen configuration button")
    parser.add_argument("--small",action="store_true",help="Check preferences on the short operator desktop")
    parser.add_argument("--tools",action="store_true",help="Check native popovers and companion windows")
    parser.add_argument("--builds",action="store_true",help="Create and exercise an object entrance and exit on a real output")
    parser.add_argument("--editor",action="store_true",help="Check the reflow and slide editors, hot keys, and active slide isolation")
    parser.add_argument("--vectors",action="store_true",help="Create, cancel, duplicate and undo editable shapes in the slide editor")
    parser.add_argument("--stage-preview",action="store_true",help="Insert a logical audience monitor into a stage layout and verify four live frames")
    parser.add_argument("--clip-inspector",action="store_true",help="Import an H.264/AAC test clip, route audio, trim and trigger a timer at a marker")
    parser.add_argument("--panels",action="store_true",help="Exercise both toolbar groups, capture settings and window switches")
    parser.add_argument("--bible",action="store_true",help="Install and check the offline translation in an empty temporary database")
    parser.add_argument("--toolbar", action="store_true",help="Exercise the desktop toolbar in a clean demonstration library")
    args = parser.parse_args()
    if args.small and (args.vectors or args.clip_inspector or args.stage_preview):
        parser.error("The vector, inspector and stage preview checks have their own window sizes")
    if args.small and not (args.timers or args.configure or args.preferences):
        args.preferences = True
    if args.short_drags:
        args.audio_ui = True
    if args.record_timers:
        if args.small:
            parser.error("Timer recording needs the full demo window")
        args.timers = True
    x, xt, display = connect()
    out = args.output.absolute()
    out.mkdir(parents=True, exist_ok=False)
    # Never open the host browser or connect an account from a QA run.
    stub = out / "xdg-open"
    stub.write_text("""#!/usr/bin/env bash
set -eu
case "$1" in
   https://*) printf '%s\\n' "$1" >> "$STUDIO_TEST_DIR/urls.txt" ;;
   *.mp4) test -s "$1" && basename "$1" >> "$STUDIO_TEST_DIR/lessons.txt" ;;
   *.html) cp -- "$1" "$STUDIO_TEST_DIR/handout.html" ;;
esac
""")
    stub.chmod(0o700)
    port = allocated_port()
    url = f"http://127.0.0.1:{port}"
    state = out / "user/demo/show-state"
    env = dict(os.environ, XDG_DATA_HOME=str(out / "local"), XDG_CONFIG_HOME=str(out / "config"),
               STUDIO_TEST_DIR=str(out), PATH=str(out)+os.pathsep+os.environ["PATH"],
               XDG_CACHE_HOME=str(out / "cache"), XDG_RUNTIME_DIR=str(out / "session"),
               WINIT_UNIX_BACKEND="x11", EKKYA_TEST_SILENT="1")
    Path(env["XDG_RUNTIME_DIR"]).mkdir(mode=0o700)
    if args.capture_ui:
        home=out/"home"
        home.mkdir()
        destination=home/"Videos"
        for sub in ("Documents","Desktop","Videos"):
            (home/sub).mkdir()
        env["HOME"]=str(home)
        config=Path(env["XDG_CONFIG_HOME"])
        config.mkdir(parents=True,exist_ok=True)
        (config/"user-dirs.dirs").write_text('XDG_DOCUMENTS_DIR="$HOME/Documents"\nXDG_DESKTOP_DIR="$HOME/Desktop"\nXDG_VIDEOS_DIR="$HOME/Videos"\n')
    wm=None
    if args.resize:
        import shutil
        wm_root=Path(shutil.which("openbox")).parent.parent
        wm_env=dict(env,LD_LIBRARY_PATH=str(wm_root/"lib"),XDG_DATA_DIRS=str(wm_root/"share")+":/usr/share",HOME=str(out))
        with (out/'wm.log').open('w') as f:
            wm=subprocess.Popen(['openbox','--sm-disable'],env=wm_env,stdout=f,stderr=f)
        time.sleep(.4)
        assert wm.poll() is None
    dims=(1280,720) if args.small else (1906,1028)
    if args.stage_preview:
        dims = (1152, 650)
    media_args = []
    if args.clip_inspector:
        fixture = out / "clip.mp4"
        subprocess.run([
            "ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=20",
            "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "4",
            "-c:v", "libx264", "-threads", "2", "-preset", "ultrafast", "-c:a", "aac", fixture,
        ], check=True, timeout=30)
        media_args = ["--import", fixture]
    with (out / "operator.log").open("w") as log:
        proc = subprocess.Popen([args.binary.absolute(), "--demo", "--no-splash", "--data-dir",
                                 out / "user", "--port", str(port), "--language", "ru",
                                 "--view", "stage" if args.stage_preview else "show",
                                 "--window-size", "%dx%d"%dims, "--ui-scale", "1", *media_args],
                                env=env, stdout=log, stderr=log, start_new_session=True)
    result, health = {}, None

    def flush(delay=.12):
        x.XSync(display, 0)
        time.sleep(delay)

    def focus(win):
        def viewable():
            status = subprocess.check_output(["xwininfo", "-id", str(win[0]), "-stats"], text=True)
            return "IsViewable" in status
        eventually(viewable, "mapped X11 window", 8)
        x.XRaiseWindow(display, c_ulong(win[0]))
        x.XSetInputFocus(display, c_ulong(win[0]), 2, 0)
        flush()

    def key(*keys):
        codes = [x.XKeysymToKeycode(display, x.XStringToKeysym(k.encode())) for k in keys]
        assert all(codes)
        for c in codes:
            xt.XTestFakeKeyEvent(display, c, 1, 0)
        flush(.06)
        for c in reversed(codes):
            xt.XTestFakeKeyEvent(display, c, 0, 0)
        flush(.37)

    def move(a, b, delay=.16):
        nonlocal xy
        if recording and xy:
            start=xy
            for i in range(1,11):
                f=i/10
                t=f*f*(3-2*f)
                px,py=round(start[0]+(a-start[0])*t), round(start[1]+(b-start[1])*t)
                xt.XTestFakeMotionEvent(display, 0, px+editor[3], py+editor[4], 0)
                flush(.022)
        xt.XTestFakeMotionEvent(display, 0, a + editor[3], b + editor[4], 0)
        flush(delay)
        xy=(a,b)

    xy,recording=None,False

    @contextmanager
    def lesson(name):
        """Capture only this Xvfb geometry, with no microphones or host screen."""
        nonlocal recording
        _,w,h,a,b=editor
        assert (args.record_tutorials or args.record_timers) and (w,h)==(1906,1028) and (a,b)==(7,26)
        if args.record_timers:
            # Keep only the six tabs, the timer rows and their own settings.
            a, b, w, h = a+1532, b+514, 374, 514
        source=out/(name+".mkv")
        captions=[]
        with (out/(name+'.log')).open("wb") as log:
            recorder=subprocess.Popen(["ffmpeg","-nostats","-loglevel","error","-f","x11grab",
                "-video_size",f"{w}x{h}","-framerate","20","-i",f"{os.environ['DISPLAY']}+{a},{b}",
                "-an","-c:v","libx264","-threads","3","-preset","ultrafast","-crf","13",
                "-pix_fmt","yuv420p",source],stdin=subprocess.PIPE,stderr=log)
            recording=True
            start=time.monotonic()
            try:
                def caption(text):
                    captions.append((round(time.monotonic()-start,2),text))
                yield caption
            finally:
                recording=False
                recorder.communicate(input=b'q',timeout=10)
                assert recorder.returncode==0
        if args.record_timers:
            from render_timer_lesson import render
            render(source, captions, out/(name+".mp4"))
            return
        filters=["scale=1440:776:flags=lanczos","pad=1440:866:0:0:color=0x161523",
                 "drawbox=x=42:y=804:w=5:h=34:c=0x9480ff:t=fill"]
        for (t,txt),end in zip(captions,[x[0] for x in captions[1:]]+[999.]):
            filters.append("drawtext=font='DejaVu Sans':text='"+txt+
                f"':fontsize=25:fontcolor=white:x=68:y=821-text_h/2:enable='gte(t,{t})*lt(t,{end})'")
        (out/(name+".json")).write_text(json.dumps(captions,ensure_ascii=False,indent=2))
        subprocess.run(["ffmpeg","-nostats","-loglevel","error","-i",source,"-vf",",".join(filters),
              "-an","-c:v","libx264","-preset","medium","-threads","4","-crf","17","-pix_fmt","yuv420p",
              "-map_metadata","-1","-movflags","+faststart",out/(name+".mp4")],check=True)

    def click(a,b,button=1,double=False):
        move(a,b)
        for _ in range(1+int(double)):
            xt.XTestFakeButtonEvent(display, button, 1, 0)
            flush(.054)
            xt.XTestFakeButtonEvent(display, button, 0, 0)
            if double:flush(.054)
        flush(.35)
    def drag(a,b,c,d):
        move(a,b)
        xt.XTestFakeButtonEvent(display,1,1,0)
        try:
            flush(.32 if args.resize else .15)
            if args.audio_ui:
                # First cross the drag threshold within the source row. Check
                # that the folder itself reports a live drop target before
                # releasing. Under load the private compositor may coalesce
                # input events until a new frame has actually been drawn.
                move(a + 28, b, .19)
                move(c + 10, d, .1)
                move(c, d, .12)
                def over_folder():
                    frame = grab("p46a-drop-target", editor)
                    strip = frame.crop((1600, 579, 1780, 584)).convert("RGB")
                    return sum(n for n, (r,g,b) in strip.getcolors(900) if b-r>95 and b-g>58)>130
                eventually(over_folder, "audio drop-target highlight", 4)
            else:
                for i in range(1,9):
                    move(round(a+(c-a)*i/8),round(b+(d-b)*i/8),.035)
                move(c,d,.2)
        finally:
            xt.XTestFakeButtonEvent(display,1,0,0)
            flush(.31)

    def grab(label, win):
        _, w, h, a, b = win
        image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(a, b, a+w, b+h))
        image.save(out / (label+".png"))
        return image

    def mirrors():
        return request(url, "/displays")["windows"]

    def painted(count):
        def valid():
            ws = mirrors()
            if len(ws) == count and all(w["frames"] > 0 and not w["error"] for w in ws.values()):
                return {"windows": ws}
        return eventually(valid, f"{count} separate windows", 7)["windows"]

    def tab(label, index):
        def active():
            image = grab(label, editor)
            pixels = [image.getpixel((1541+i*63, 521)) for i in range(6)]
            return [i for i, (r, g, b) in enumerate(pixels) if b>r+50] == [index]
        eventually(active, label, 3)

    try:
        health = eventually(lambda: owned_runtime_health(url, proc, state), "private show")
        editor = eventually(lambda: windows().get("Ekkya Studio"), "operator window", 8)
        assert editor[1:3] == dims, editor
        focus(editor)
        time.sleep(.85)
        def verify_tool(name,tag):
            title="Ekkya Studio · "+name
            win=eventually(lambda:windows().get(title),name,8)
            result.setdefault("windows",{})[name]=list(win[1:3])
            focus(win)
            flush(.65)
            grab(tag,win)
            key("Escape")
            eventually(lambda:title not in windows(),"close "+name,6)
            focus(editor)
            assert not mirrors()
        def tool(name):
            return eventually(lambda:windows().get("Ekkya Studio · "+name),name,7)

        def inside(name,a,b,button=1,double=False):
            win=tool(name)
            focus(win)
            # XInput may coalesce a single warp to the exact position last
            # used in this window while it was covered by another viewport.
            x0,y0=win[3]-editor[3]+a,win[4]-editor[4]+b
            move(x0-4,y0-3,.06)
            click(x0,y0,button,double)

        def close_tool(name):
            focus(tool(name))
            key("Escape")
            eventually(lambda:"Ekkya Studio · "+name not in windows(),"close "+name,6)
            focus(editor)

        if args.stage_preview:
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

            def command(op, **args):
                peer = owned_runtime_health(url, proc, state)
                assert (peer["pid"], peer["instance_id"]) == (health["pid"], health["instance_id"])
                payload = json.dumps(dict(protocol_version=peer["protocol_version"],
                                          request_id=uuid.uuid4().hex, command=dict(type=op, **args))).encode()
                req = urllib.request.Request(url + "/command", payload, {"Content-Type":"application/json"})
                with opener.open(req, timeout=5) as response:
                    reply = json.load(response)
                assert reply["accepted"], reply.get("error")

            def announcement(rgb, index):
                text = dict(text=f"Объявления\nКадр {index}", font_family="DejaVu Sans",
                            font_size=175, color=[255]*4, bold=True, italic=False,
                            align="center", line_height=1.15, fit="down")
                title = dict(id="title", name="Test", rect=dict(x=30,y=30,width=1860,height=1020),
                             rotation=0., visible=True, content=dict(kind="text", text=text))
                command("set_overlay", layer="announcements", slides=[
                    dict(id="synthetic", name="Test", group="", width=1920, height=1080,
                         background=[*rgb,255], objects=[title], notes="", transition_ms=0)
                ])

            def pixel(tag, expected):
                def probe():
                    _, w, h, a, b = editor
                    frame = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(a,b,a+w,b+h))
                    sample = frame.getpixel((396,326))[:3]
                    if all(abs(x-y) <= 2 for x,y in zip(sample, expected)):
                        frame.save(out/(tag+".png"))
                        return sample
                    return None
                return eventually(probe, tag, 8)

            outputs = eventually(lambda: request(url, "/state")["outputs"], "demo outputs", 8)
            hall = next(o for o in outputs if o["role"] == "audience")
            hall.update(name="Контрольный зал", enabled=True, target=dict(kind="placeholder"))
            hall["layers"].update(slide=False, announcements=True)
            if "routing" in hall:
                hall["routing"]["disabled"] = False
            command("set_outputs", outputs=outputs)
            command("set_screen_color", color=[40,140,71,255])
            announcement((41,88,186), 1)
            flush(1.2)
            click(352,135)
            grab("01-sources", editor)
            click(434,167)
            result["inserted"] = pixel("02-live", (41,88,186))
            announcement((189,58,34), 2)
            result["changed"] = pixel("03-updated", (189,58,34))
            hall["layers"]["announcements"] = False
            command("set_outputs", outputs=outputs)
            result["filtered"] = pixel("04-filtered", (40,140,71))
            hall["enabled"] = False
            command("set_outputs", outputs=outputs)
            result["offline"] = pixel("05-offline", (0,0,0))
            assert not mirrors()
            return

        if args.vectors:
            def objects():
                return request(url, "/workspace")["presentations"][0]["slides"][0]["objects"]

            def count(n):
                eventually(lambda: len(objects()) == n, f"{n} objects saved", 12)

            original = objects()
            assert len(original) == 2
            key("Control_L", "e")
            flush(.8)
            click(725, 134)
            grab("01-menu", editor)
            click(743, 316)
            count(3)
            star = objects()[-1]
            assert star["content"]["shape"] == {"star": {"depth": 42, "points": 5}}
            grab("02-star", editor)
            click(807, 134)
            for px, py in [(470, 615), (660, 660), (502, 875), (470, 615)]:
                click(px, py)
            count(4)
            shape = objects()[-1]
            path = shape["content"]["shape"]["custom"]
            assert path["closed"] and len(path["points"]) == 3
            assert objects()[:2] == original
            grab("03-outline", editor)
            key("Control_L", "z")
            count(3)
            key("Control_L", "y")
            count(4)
            assert objects()[-1] == shape
            click(807, 134)
            click(717, 320)
            click(861, 402)
            key("Escape")
            count(4)
            # Holding Control at pointer-down copies the object. A plain
            # Control-click selects without creating copies.
            code = x.XKeysymToKeycode(display, x.XStringToKeysym(b"Control_L"))
            xt.XTestFakeKeyEvent(display, code, 1, 0)
            try:
                flush()
                drag(525, 695, 834, 666)
            finally:
                xt.XTestFakeKeyEvent(display, code, 0, 0)
                flush()
            count(5)
            clone = objects()[-1]
            assert clone["content"] == shape["content"] and clone["id"] != shape["id"]
            assert clone["rect"]["x"] > shape["rect"]["x"] + 200 and objects()[-2] == shape
            key("Control_L", "z")
            count(4)
            click(807, 134)
            drag(384, 302, 1064, 396)
            count(5)
            freehand = objects()[-1]["content"]["shape"]["custom"]
            assert not freehand["closed"] and len(freehand["points"]) > 2
            grab("04-freehand", editor)
            assert not request(url, "/state").get("current") and not mirrors()
            key("Control_L", "s")
            flush(.65)
            click(321, 212)
            eventually(lambda: (request(url, "/state").get("current") or {}).get("objects") == objects(),
                       "the show received the edited objects", 6)
            grab("05-show", editor)
            result.update(vectors=True, drag_copy=True, path_undo=True, freehand=True)
            return

        if args.clip_inspector:
            title = "Инспектор медиа"
            def clip():
                return next((a for a in request(url, "/workspace")["media"]
                             if a["kind"] == "video" and a["name"].startswith("clip")), None)

            def current():
                return request(url, "/state")

            def transport():
                return request(url, "/media/transport")

            def options():
                return clip().get("presentation", {})

            def timer():
                return current()["timers"][0]

            source = eventually(clip, "imported clip", 15)
            before = timer()
            assert not before["running"] and current()["media"] is None
            click(580, 992, 3)
            grab("01-clip-menu", editor)
            click(660, 663)
            pane = tool(title)
            assert pane[1:3] == (1066, 443), pane
            focus(pane)
            flush(1.5)
            grab("02-info", pane)
            inside(title, 854, 16)
            inside(title, 933, 132)
            grab("03-auto-routing", pane)
            inside(title, 1031, 217)
            eventually(lambda: options().get("audio", {}).get("manual_mapping"), "mono to left only", 10)
            assert options()["audio"]["channels"][0]["outputs"] == 1
            grab("04-left-only", pane)
            key("Escape")
            inside(title, 950, 165)
            eventually(lambda: options()["audio"]["channels"][0]["gain_db"] < 0, "per-channel gain", 10)
            inside(title, 778, 17)
            inside(title, 941, 247)
            grab("05-retrigger", pane)
            inside(title, 882, 314)
            eventually(lambda: options().get("retrigger") == "never", "save Never retrigger", 10)
            inside(title, 399, 385)
            flush(.6)
            inside(title, 879, 16)
            inside(title, 1040, 61)
            marker = eventually(lambda: (clip().get("markers") or [None])[0], "add marker", 10)
            at = marker["source_ms"]
            assert 1850 < at < 2650, at
            inside(title, 831, 132)
            for char in "cue":
                key(char)
            inside(title, 829, 158)
            inside(title, 899, 184)
            move(pane[3]-editor[3]+893, pane[4]-editor[4]+240, .8)
            grab("06-actions", pane)
            inside(title, 789, 239)
            eventually(lambda: clip()["markers"][0].get("actions") == [{"kind":"timer","id":before["id"]}],
                       "timer attached to marker", 10)
            grab("07-marker", pane)
            inside(title, 777, 16)
            inside(title, 1000, 333)
            eventually(lambda: abs(options().get("in_ms", 0)-at) <= 1, "trim at playhead", 10)
            grab("08-trim", pane)
            inside(title, 365, 415)
            flush(.5)
            grab("09-preview", pane)
            assert timer() == before and current()["media"] is None and not mirrors()
            close_tool(title)
            click(580, 992)
            eventually(lambda: timer()["running"], "live marker started its timer", 9)
            status = eventually(lambda: (s if (s := transport()).get("available") else None),
                                "live playback", 9)
            assert status["media_id"] == source["id"]
            assert abs(status["duration_seconds"] - (4-at/1000)) < .08, status
            click(1684, 451)
            eventually(lambda: not transport()["playing"], "pause", 5)
            click(1813, 451)
            grab("10-jump-menu", editor)
            click(1620, 477)
            eventually(lambda: transport()["position_seconds"] < .1, "seek to trimmed marker", 5)
            assert not transport()["playing"] and timer()["running"]
            key("F3")
            eventually(lambda: current()["media"] is None, "clear only media", 5)
            assert timer()["running"] and not mirrors()
            result.update(inspector=True, independent_monitor=True, clip_in_ms=at,
                          clip_seconds=status["duration_seconds"], channel_route=True, marker_timer=True)
            return

        if args.controls or args.messages or args.audio_ui or args.nested or args.colors:
            def panel(name):
                flush(.27)
                full=grab(name,editor)
                full.crop((1532,514,1906,1028)).save(out/("panel-"+name+".png"))
            def tap(x,y,label=None,button=1):
                click(x,y,button)
                if label:panel(label)
            def macros():
                return request(url,"/automation")
            def typed(text):
                key("Control_L","a")
                for k in text:key(k)
                key("Return")
            def active(n):
                eventually(lambda:len(macros()["macros"])==n,f"{n} saved macros")
            if args.audio_ui:
                panel("p41-audio")
                tap(1871,547,"p42-audio-plus")
                tap(1795,597,"p43-audio-folder")
                typed("folder")
                tap(1871,547)
                tap(1814,573,"p44-audio-new")
                typed("entry")
                panel("p45-audio-named")
                tap(1629,611,"p46-audio-menu",3)
                key("Escape")
                if args.short_drags:
                    def short_drag(a,b,c,d):
                        move(a,b)
                        xt.XTestFakeButtonEvent(display,1,1,0)
                        try:
                            flush(.08)
                            move((a+c)//2,(b+d)//2,.12)
                            move(c,d,.20)
                        finally:
                            xt.XTestFakeButtonEvent(display,1,0,0)
                            flush(.33)
                    def nested():
                        groups=json.loads((out/"user/demo/workspace.json").read_text())["media_collections"]
                        audio=[row for row in groups if row["kind"]=="audio"]
                        folder=next(row for row in audio if row["name"]=="folder" and row.get("folder"))
                        assert all(row.get("parent_id") is None for row in audio if row["name"]!="entry")
                        return next(row for row in audio if row["name"]=="entry").get("parent_id")==folder["id"]
                    def sync(expect):
                        key("Control_L","Shift_L","s")
                        eventually(lambda: nested() == expect, "short drag saved", 5)
                    for step in range(5):
                        # Moving onto a playlist inserts before it. Moving into
                        # the folder puts 'entry' back under the same parent.
                        if step == 0:
                            short_drag(1621,611,1615,592)
                        else:
                            short_drag(1621,568,1615,611)
                        panel(f"short-{step:02}-in")
                        sync(True)
                        short_drag(1621,611,1615,568)
                        panel(f"short-{step:02}-out")
                        sync(False)
                    result["short_drags"]=10
                    return
                drag(1621,611,1615,592)
                panel("p47-moved")
                tap(1892,546,"p48-collapse")
                tap(1611,571,"p49-selector")
                key("Escape")
                tap(1890,546)
                panel("p50-expand")
                def audio_items():
                    return [item for item in json.loads((out/"user/demo/workspace.json").read_text())["media_collections"] if item["kind"]=="audio"]
                def check_tree():
                    groups=audio_items()
                    folder=next((row for row in groups if row["name"]=="folder" and row.get("folder")),None)
                    return folder and any(row["name"]=="entry" and row["parent_id"]==folder["id"] for row in groups)
                eventually(check_tree,"audio playlist reparented",10)
                tap(1621,611)
                key("Control_L","d")
                panel("p51-duplicate")
                eventually(lambda:len(audio_items())==4,"duplicate an audio playlist",8)
                key("Delete")
                eventually(lambda:len(audio_items())==3,"remove only the new copy",8)
                tap(1814,1014,"p52-fade")
                eventually(lambda:json.loads((out/"user/demo/workspace.json").read_text())["settings"]["main_audio"].get("fade_ms",0)>0,"audio fade saved",8)
                assert not mirrors()
                result.update(audio_folders=True, audio_duplicates=True, audio_fade=True, drop_target=True)
                return
            if args.messages:
                tap(1748,523,"p31-messages")
                tap(1718,781,"p32-added")
                typed("alert")
                tap(1616,699)
                for keyname in "wait":key(keyname)
                tap(1887,755,"p33-tokens")
                move(1741,866,.7)
                panel("p34-submenu")
                tap(1450,867,"p35-timer")
                tap(1749,840,"p36-expiration")
                tap(1694,886)
                tap(1683,948)
                key("Control_L","a");key("0");key("Shift_L","semicolon");key("0");key("4");key("Return")
                panel("p37-bound")
                assert request(url,"/state")["timers"][0]["duration_seconds"]==300
                tap(1856,1015,"p38-live")
                def live():
                    return request(url,"/state")
                eventually(lambda:live()["message"].startswith("wait 00:00:0"),"live timer text",3)
                assert live()["timers"][0]["running"]
                first=live()["message"]
                tap(1689,523,"p39-timer")
                eventually(lambda:live()["message"]!=first and live()["message"].startswith("wait"),"live countdown changes",3)
                eventually(lambda:live()["message"]=="","auto-dismiss on expiry",7)
                assert live()["timers"][0]["timing"]["phase"]=="finished"
                tap(1750,523,"p40-dismissed")
                assert not live()["stage_message"] and not mirrors()
                result.update(message_token=True,auto_clear=True)
                return
            tap(1625,521,"p01-stage")
            tap(1890,548,"p02-add-stage")
            key("Escape")
            tap(1850,592,"p03-layout")
            key("Escape")
            tap(1657,956)
            typed("stage")
            tap(1851,1009,"p04-sent")
            eventually(lambda:request(url,"/state")["stage_message"].strip()=="stage","stage message")
            tap(1850,1007)
            eventually(lambda:not request(url,"/state")["stage_message"],"hide stage message")
            tap(1874,523,"p05-macros")
            tap(1634,558,"p06-collection")
            tap(1690,597,"p07-created")
            typed("new")
            panel("p08-renamed")
            eventually(lambda:any(c["name"]=="new" for c in macros().get("collections",{}).get("groups",[])),"rename collection")
            key("Escape")
            tap(1719,792,"p09-newmacro")
            active(1)
            typed("demo")
            panel("p10-rename")
            eventually(lambda:macros()["macros"][0]["name"]=="demo","macro renamed")
            if args.colors:
                tap(1672,610,"c1-context",3)
                move(1493,693,.64)
                panel("c2-color")
                mid=macros()["macros"][0]["id"]
                def style():
                    return macros()["collections"].get("attributes",{}).get(mid,{})
                tap(1617,700,"c2a-changed")
                eventually(lambda:style().get("color")==[255,0,0],"pick red macro color")
                if not style().get("icon"):
                    tap(1672,610,"c3-context",3)
                    move(1535,719,.64)
                    panel("c4-icon")
                    move(1678,723,.2)
                    tap(1733,726,"c5-timer")
                    eventually(lambda:style().get("icon")==1,"timer glyph")
                assert not style()["startup"]
                assert not request(url,"/state")["overlays"].get("props")
                result.update(macro_style=True)
                return
            tap(1672,610,"p11-context",3)
            move(1530,775,.65)
            panel("p11a-action")
            move(1680,771,.21)
            move(1768,545,.6)
            panel("p11b-timers")
            tap(1605,546,"p11c-time-config")
            eventually(lambda:macros()["macros"][0]["commands"],"timer action attached")
            assert not any(t["running"] for t in request(url,"/state")["timers"])
            key("Escape")
            if args.nested:
                def cmd():
                    return macros()["macros"][0]["commands"][0]
                def live():
                    return request(url,"/state")
                third = live()["timers"][2]
                tap(1599,613,"deep01-inspector")
                tap(1492,569,"deep02-mode")
                tap(1336,614,"deep03-pause")
                eventually(lambda:cmd()["action"]=="pause_configured","configure and stop timer")
                key("Escape")
                tap(1599,613,"deep04-reopen")
                tap(1494,537,"deep05-source")
                tap(1332,604,"deep05a-third")
                eventually(lambda: cmd()["timer"]["id"] == third["id"], "reference third timer")
                assert cmd()["timer"]["duration_seconds"] == 900
                tap(1320,653)
                typed("2")
                eventually(lambda: cmd()["timer"]["duration_seconds"]==120,"configure a separate two minute value")
                assert live()["timers"][2]==third
                key("Escape")
                assert not any(t["running"] for t in live()["timers"])
                tap(1689,523)
                tab("deep05a-timers", 2)
                tap(1890,696)
                eventually(lambda: live()["timers"][2]["running"], "start third timer")
                tap(1874,523)
                tap(1587,609,"deep05b-configured")
                def configured():
                    t=live()["timers"][2]
                    return not t["running"] and t["remaining_seconds"]==120 and t["duration_seconds"]==120
                eventually(configured, "configured stop changes duration and resets to new time")
                tap(1599,613)
                tap(1355,595,"deep05c-uncheck")
                eventually(lambda:cmd()["action"]=="pause","plain pause keeps timer configuration")
                tap(1465,617,"deep05d-mode")
                tap(1293,685,"deep05e-reset")
                eventually(lambda: cmd()["action"] == "reset", "reset without overwriting timer configuration")
                key("Escape")
                tap(1689,523)
                tab("deep05e-timers", 2)
                tap(1890,696)
                eventually(lambda: live()["timers"][2]["running"], "start third timer a second time")
                tap(1874,523)
                tap(1587,609,"deep05f-run")
                eventually(configured, "macro resets just the third timer")
                tap(1576,554,"deep06-collections")
                tap(1599,652,"deep07-actions",3)
                tap(1675,688,"deep08-dupe")
                eventually(lambda: len(macros()["collections"]["groups"]) == 3, "context duplicate collection")
                active(1)
                groups=macros()["collections"]["groups"]
                assert groups[1]["name"] == groups[2]["name"] and groups[1]["id"]!=groups[2]["id"]
                tap(1612,681,"deep09-newcopy",3)
                tap(1640,695,"deep10-rename")
                typed("copy")
                eventually(lambda:any(g["name"]=="copy" for g in macros()["collections"]["groups"]),
                           "rename duplicate from context menu")
                panel("deep11-renamed")
                tap(1601,683,"deep12-remove",3)
                tap(1640,741,"deep13-removed")
                eventually(lambda: len(macros()["collections"]["groups"]) == 2, "delete duplicate collection")
                active(1)
                assert macros()["collections"]["selected"] == groups[0]["id"]
                tap(1593,655)
                tap(1664,608,"deep14-actionmenu",3)
                move(1520,821,.6)
                panel("deep15-commands")
                move(1359,821,.25)
                tap(1225,822,"deep16-changed")
                eventually(lambda: cmd()["timer"]["id"] == live()["timers"][0]["id"], "retarget macro")
                assert cmd()["action"]=="reset" and cmd()["timer"]["duration_seconds"]==300
                key("Escape")
                tap(1664,608,"deep17-remove",3)
                tap(1537,844,"deep18-empty")
                eventually(lambda:not macros()["macros"][0]["commands"],"remove action, preserve macro")
                assert len(macros()["macros"])==1 and len(live()["timers"])==3
                assert not mirrors()
                result.update(macro_retarget=True,remove_action=True)
                result.update(macro_inspector=True, timer_selection=True, nested_reset=True, configured_stop=True,
                              collection_context=True)
                return
            tap(1583,610,"p11d-trigger")
            eventually(lambda:request(url,"/state")["timers"][0]["running"],"timer triggered by macro")
            tap(1689,523)
            tap(1861,587)
            eventually(lambda:not request(url,"/state")["timers"][0]["running"],"reset timer")
            tap(1874,524)
            key("Control_L","d")
            panel("p12-copy")
            active(2)
            key("Delete")
            active(1)
            tap(1869,1011,"p13-grid")
            tap(1894,1011,"p14-list")
            tap(1587,555,"p15-collections")
            tap(1594,626,"p16-other-collection")
            tap(1814,525,"p17-overlays")
            tap(1719,794,"p18-new-overlay")
            typed("prop")
            panel("p19-overlay")
            tap(1584,627,"p20-started")
            eventually(lambda:request(url,"/state")["overlays"].get("props"),"overlay appears")
            tap(1584,627)
            eventually(lambda:not request(url,"/state")["overlays"].get("props"),"overlay clears")
            tap(1584,627,"p21-prop-menu",3)
            move(1718,735,.63)
            panel("p22-auto-clear")
            move(1581,737,.2)
            tap(1512,764,"p23-saved")
            def auto_clear_configured():
                settings = json.loads((out/"user/demo/workspace.json").read_text())["settings"]
                attrs = settings.get("prop_collections",{}).get("attributes",{})
                return any(prop.get("clear_seconds")==5 for prop in attrs.values())
            eventually(auto_clear_configured,"saved 5s auto-clear",6)
            tap(1582,619,"p24-live")
            eventually(lambda: request(url,"/state")["overlays"].get("props"),"auto-clear overlay visible")
            tap(1690,523)
            eventually(lambda: not request(url,"/state")["overlays"].get("props"),"auto-clear off tab",8)
            tap(1814,524,"p25-cleared")
            result.update(overlay_timeout=True, controls=True,macro_collections=True,macro_timer=True,overlay_toggle=True,stage_message=True)
            return
        if args.timers:
            import datetime
            def live_timers():
                return request(url,"/state")["timers"]
            def first():
                return live_timers()[0]
            def now(fn,note,wait=6):
                return eventually(lambda:fn(first()),note,wait)
            def capture(label):
                flush(.3)
                image=grab(label,editor)
                if not args.small:
                    image.crop((1532,514,1906,1028)).save(out/("panel-"+label+".png"))
            def enter(px,py,v):
                click(px,py)
                key("Control_L","a")
                seq=[]
                for ch in v:
                    if ch==":":
                        seq.append(("Shift_L","semicolon"))
                    else:
                        seq.append((ch,))
                for group in seq:
                    codes=[x.XKeysymToKeycode(display,x.XStringToKeysym(k.encode())) for k in group]
                    for code in codes:xt.XTestFakeKeyEvent(display,code,1,0)
                    for code in reversed(codes):xt.XTestFakeKeyEvent(display,code,0,0)
                    flush(.05)
                key("Return")
            original=request(url,"/state")
            if args.record_timers:
                key("Control_L","Shift_L","c")
                move(1768,924)
                flush(.8)
                with lesson("timers") as tell:
                    tell(("Панель таймеров", "Нажмите Ctrl + Shift + C.\nРаскройте строку слева\nот названия таймера.", "Длительность"))
                    flush(1.4)
                    click(1547,585)
                    flush(1.3)
                    tell(("Минуты и секунды", "Число 5 задаёт пять минут.\nДля пяти секунд введите\n0:05 и нажмите Enter.", "Длительность"))
                    enter(1680,662,"0:05")
                    now(lambda t:t["duration_seconds"]==5, "lesson duration")
                    move(1781,769)
                    flush(1.45)
                    tell(("Запуск и пауза", "Треугольник запускает отсчёт.\nКвадрат ставит его на паузу.\nОстаток сохраняется.", "Управление"))
                    click(1890,585)
                    now(lambda t:t["running"], "lesson start")
                    flush(1.16)
                    click(1890,585)
                    now(lambda t:not t["running"] and 0<t["remaining_seconds"]<5, "lesson pause")
                    frozen=first()["remaining_seconds"]
                    move(1655,767)
                    flush(1.5)
                    assert first()["remaining_seconds"]==frozen
                    tell(("Остановка на нуле", "Продолжите отсчёт. На нуле\nстрока станет синей, останется\nкнопка сброса.", "Окончание"))
                    click(1890,585)
                    move(1740,825)
                    now(lambda t:t.get("timing",{}).get("phase")=="finished", "lesson done")
                    flush(2.1)
                    tell(("Отсчёт в минус", "Сбросьте таймер, разрешите\nпродолжение отсчёта и снова\nнажмите запуск.", "Окончание"))
                    click(1890,585)
                    click(1650,687)
                    now(lambda t:t.get("timing",{}).get("allow_overrun"),"lesson overrun")
                    click(1890,585)
                    move(1782,811)
                    flush(1.75)
                    tell(("Перерасход", "После нуля появится минус,\nа строка станет красной.\nСброс вернёт исходное время.", "Окончание"))
                    now(lambda t:t["remaining_seconds"]<-.2,"lesson below zero",8)
                    flush(1.8)
                    click(1861,585)
                    now(lambda t:not t["running"] and t["remaining_seconds"]==5,"lesson reset")
                    flush(.8)
                    tell(("Секундомер", "Выберите «Прошедшее время».\nМожно задать начало и конец\nили считать без ограничения.", "Другие режимы"))
                    click(1650,687)
                    click(1829,633)
                    flush(.85)
                    click(1710,699)
                    now(lambda t:t["timing"].get("elapsed"),"lesson elapsed")
                    enter(1674,662,"0:02")
                    enter(1674,689,"0:06")
                    now(lambda t:t["remaining_seconds"]==2 and t["timing"].get("end_seconds")==6,"lesson range")
                    tell(("От двух до шести", "Счёт идёт вверх. Без\nпродолжения таймер сам\nостановится на 00:00:06.", "Другие режимы"))
                    click(1890,585)
                    move(1794,816)
                    now(lambda t:t["timing"].get("phase")=="finished","lesson upper limit",7)
                    flush(1.4)
                    tell(("До времени", "Укажите местное время и AM\nили PM. Если цель уже прошла,\nотсчёт пойдёт до завтра.", "Другие режимы"))
                    click(1890,585)
                    click(1784,633)
                    flush(.6)
                    click(1721,676)
                    now(lambda t:t.get("local_minute")==0,"lesson clock")
                    enter(1673,662,"10:00:00")
                    now(lambda t:t.get("local_minute")==600,"lesson time entered")
                    move(1790,844)
                    flush(2.2)
                assert not mirrors() and request(url,"/state")["current"]==original["current"]
                result.update(lesson=True, timer_modes=3, pause=True, reset=True, overrun=True)
                return
            key("Control_L","Shift_L","c")
            capture("t01-collapsed")
            assert len(live_timers())==3
            if args.small:
                click(922, 585)
                capture("t02-expanded")
                enter(1055, 662, "0:02")
                now(lambda t: t["duration_seconds"] == 2, "short window seconds")
                click(1264, 585)
                now(lambda t: t["running"], "short window start", 2)
                now(lambda t: t.get("timing", {}).get("phase") == "finished", "short window end")
                capture("t03-done")
                click(1264, 585)
                now(lambda t: t["remaining_seconds"] == 2 and not t["running"], "short window reset")
                click(1267, 547)
                eventually(lambda: len(live_timers()) == 4, "adding a timer in a short panel")
                flush(.7)
                capture("t04-auto-scroll")
                result.update(compact_controls=True, timer_end=True)
                return
            click(1547,585)
            capture("t02-expanded")
            enter(1680,662,"4")
            now(lambda t:t["duration_seconds"]==240,"bare number is minutes")
            enter(1680,662,"5")
            now(lambda t:t["duration_seconds"]==300,"5 means 5 minutes")
            enter(1680,662,"1:25")
            capture("t03-duration")
            now(lambda t:t["duration_seconds"]==85 and t["remaining_seconds"]==85,"minute:second notation")
            click(1890,585)
            now(lambda t:t["running"],"start")
            click(1890,585)
            now(lambda t:not t["running"],"pause")
            paused=first()["remaining_seconds"]
            assert 81 < paused < 85
            enter(1680,662,"0:03")
            now(lambda t:t["duration_seconds"]==3,"configure while paused")
            assert first()["remaining_seconds"]==paused
            click(1861,585)
            now(lambda t:t["remaining_seconds"]==3 and not t["running"],"reset to updated duration")
            click(1890,585)
            capture("t04-running")
            now(lambda t:t.get("timing",{}).get("phase")=="finished" and t["remaining_seconds"]==0,"exact zero")
            capture("t05-done")
            click(1890,585)
            now(lambda t:not t["running"] and t["remaining_seconds"]==3,"only reset after finish")
            click(1650,687)
            now(lambda t:t.get("timing",{}).get("allow_overrun"),"enable overrun")
            click(1890,585)
            now(lambda t:t["running"] and t["remaining_seconds"]<-.2,"negative countdown",8)
            capture("t06-negative")
            click(1890,585)
            now(lambda t:not t["running"] and t["remaining_seconds"]<0,"pause after end")
            click(1861,585)
            click(1831,633)
            capture("t07-types")
            click(1712,699)
            now(lambda t:t.get("timing",{}).get("elapsed"),"elapsed mode")
            capture("t08-elapsed")
            enter(1674,662,"0:02")
            enter(1674,689,"0:06")
            now(lambda t:t.get("timing",{}).get("end_seconds")==6 and t["remaining_seconds"]==2,"elapsed bounds")
            click(1890,585)
            now(lambda t:t["running"] and t["remaining_seconds"]>6.1,"positive elapsed overrun",9)
            capture("t09-elapsed-overrun")
            click(1861,585)
            click(1650,716)
            now(lambda t:not t.get("timing",{}).get("allow_overrun"),"disable elapsed overrun")
            click(1890,585)
            now(lambda t:t.get("timing",{}).get("phase")=="finished" and t["remaining_seconds"]==6,"finish at end",9)
            capture("t10-limit")
            click(1890,585)
            click(1784,633)
            click(1721,676)
            now(lambda t:t.get("local_minute")==0,"local time mode")
            capture("t11-clock")
            target=datetime.datetime.now()+datetime.timedelta(seconds=13)
            if target.hour>=12:
                click(1791,662)
                click(1760,704)
            enter(1673,662,target.strftime("%I:%M:%S"))
            now(lambda t:t.get("local_minute")==target.hour*60+target.minute and t.get("timing",{}).get("local_second",0)==target.second,"clock input")
            capture("t12-clock-target")
            click(1890,585)
            now(lambda t:t["running"] and 0<t["remaining_seconds"]<13,"clock started")
            click(1890,585)
            now(lambda t:not t["running"],"pause clock")
            frozen=first()["remaining_seconds"]
            click(1547,585)
            click(1890,585)
            now(lambda t:t["running"] and t["remaining_seconds"]<frozen-.4,"recalculate target")
            key("Control_L","m")
            now(lambda t:t.get("timing",{}).get("phase")=="finished","clock end on other tab",16)
            assert first()["remaining_seconds"]==0
            key("Control_L","Shift_L","c")
            capture("t13-clock-finished")
            click(1890,585)
            click(1890,585)
            now(lambda t:t["running"] and t["remaining_seconds"]>86385,"next day")
            click(1861,585)
            click(1891,547)
            capture("t14-new")
            assert len(live_timers())==4 and live_timers()[-1]["duration_seconds"]==0
            enter(1691,744,"qa22timer")
            assert live_timers()[3]["name"]=="qa22timer"
            click(1631,764,3)
            capture("t15-context")
            click(1668,778)
            eventually(lambda:len(live_timers())==3,"delete only new timer",4)
            assert live_timers()[1:]==original["timers"][1:]
            assert not mirrors() and request(url,"/state")["current"]==original["current"]
            result.update(timer_modes=3, paused_edit=True, overrun=True, reset=True, timer_controls=True)
            return
        if args.resize:
            name="Настройки"
            screens="Конфигурация экрана"
            key("Control_L","comma")
            def gesture(title,x,y,dx,dy,tag,resize=False):
                w=tool(title)
                focus(w)
                x0=w[3]-editor[3]+x
                y0=w[4]-editor[4]+y
                move(x0-2,y0-2,.08)
                drag(x0,y0,x0+dx,y0+dy)
                new=tool(title)
                print(tag,w,new,flush=True)
                grab(tag,new)
                assert new[0]==w[0]
                if resize:
                    assert new[1:3]!=w[1:3], (w,new)
                else:
                    assert w[1:3]==new[1:3] and w[3:]!=new[3:], (w,new)
                # A compositor can consume button-up. Multiple later mouse
                # movements must not make the window follow the pointer.
                for a,b in ((50,180),(370,150),(260,20),(400,32),(410,380)):
                    move(new[3]-editor[3]+a, new[4]-editor[4]+b,.13)
                    assert tool(title)==new,("pointer stuck",w,new,tool(title))
                result[tag]=list(new[1:])
                return new
            before=tool(name)
            focus(before)
            flush(.5)
            grab("r0",before)
            inside(name,70,193)
            w=gesture(name,364,25,67,23,"r1-move")
            w=gesture(name,w[1]-3,w[2]-3,155,-181,"r2-bottom-right",True)
            assert w[1]>before[1]+100 and w[2]<before[2]-120
            w=gesture(name,3,3,-48,-33,"r3-top-left",True)
            w=gesture(name,2,w[2]//2,37,0,"r4-left",True)
            w=gesture(name,w[1]//2,w[2]-3,0,-37,"r5-bottom",True)
            w=gesture(name,322,22,-51,15,"r6-repeat-move")
            inside(name,w[1]-119,w[2]-32)
            s=tool(screens)
            s=gesture(screens,323,20,51,-27,"r7-config-move")
            s=gesture(screens,s[1]-2,s[2]-2,208,79,"r8-config-resize",True)
            assert s[1]>970 and s[2]>710
            close_tool(screens)
            inside(name,w[1]-119,w[2]-32)
            again=tool(screens)
            assert again[1:3]==s[1:3],(again,s)
            close_tool(screens)
            close_tool(name)
            key("Control_L","comma")
            again=tool(name)
            assert again[1:3]==w[1:3],(again,w)
            inside(name,51,120)
            inside(name,70,193)
            inside(name,w[1]-119,w[2]-32)
            close_tool(screens)
            inside(name,w[1]-25,19)
            eventually(lambda:"Ekkya Studio · "+name not in windows(),"caption close",5)
            assert not mirrors()
            result["resize"]=True
            return
        if args.midi_timers:
            name = "Настройки"
            probe = out / "midi-source"
            subprocess.run(["cc", "-O2", "-Wall", str(Path(__file__).parent / "fixtures/test_midi_source.c"),
                            "-lasound", "-o", str(probe)], check=True)
            with subprocess.Popen([str(probe), str(proc.pid)], text=True,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as source:
                try:
                    port_name = source.stdout.readline().strip()
                    assert port_name.startswith(f"!Ekkya-QA-{source.pid}:Fixture ")
                    key("Control_L", "comma")
                    w = tool(name)
                    focus(w)
                    flush(.55)
                    inside(name, 64, 305)
                    flush(.6)
                    inside(name, 460, 276)
                    flush(.55)
                    inside(name, 277, 506)
                    flush(.75)
                    grab("dev1", w)
                    # Only connect after checking the exact virtual source and no target.
                    inside(name, 669, 254)
                    flush(.5)
                    grab("dev2", w)
                    def selected():
                        cfg = json.loads((out/"user/demo/workspace.json").read_text())
                        devices = cfg["settings"].get("midi", [])
                        return devices and devices[0]["source"] == port_name and not devices[0]["target"]
                    eventually(selected, "test MIDI source selected", 5)
                    inside(name, 236, 26)
                    flush(.5)
                    grab("dev3", w)
                    inside(name, 620, 96)
                    grab("dev4", w)
                    close_tool(name)
                    focus(editor)
                    key("Control_L", "Shift_L", "c")
                    def timers():
                        return request(url, "/state")["timers"]
                    def send(note, value):
                        source.stdin.write(f"{note} {value}\n")
                        source.stdin.flush()
                        reply = source.stdout.readline().strip()
                        assert reply == "ok", (reply, note, value)
                    initial = timers()
                    assert len(initial) == 3 and not any(t["running"] for t in initial)
                    send(25, 0)
                    send(25, 105)
                    flush(.35)
                    assert timers() == initial
                    send(25, 3)
                    eventually(lambda: timers()[2]["running"] and timers()[2]["remaining_seconds"] < 899.8,
                               "third timer started on Note On")
                    grab("dev5", editor)
                    assert timers()[:2] == initial[:2]
                    send(26, 3)
                    eventually(lambda: not timers()[2]["running"], "pause")
                    paused = timers()
                    flush(.6)
                    assert timers() == paused
                    send(27, 3)
                    eventually(lambda: timers() == initial, "reset third timer")
                    key("Control_L", "comma")
                    focus(tool(name))
                    flush(.48)
                    inside(name, 64, 305)
                    inside(name, 620, 96)
                    grab("dev6", tool(name))
                    source.stdin.write("25 3\n")
                    source.stdin.flush()
                    assert source.stdout.readline().strip() == "not connected"
                    assert timers() == initial
                    result.update(midi_start=True, midi_pause=True, midi_reset=True,
                                  midi_disconnect=True, zero_velocity_ignored=True, independent_timers=True)
                finally:
                    source.stdin.close()
                    source.wait(timeout=5)
            return
        if args.midi:
            name="Настройки"
            key("Control_L","comma")
            w=tool(name)
            focus(w)
            flush(.55)
            inside(name,64,305)
            grab("m1",w)
            inside(name,460,276)
            grab("m2",w)
            inside(name,277,506)
            grab("m3",w)
            key("Escape")
            if "Ekkya Studio · "+name not in windows():
                focus(editor)
                key("Control_L","comma")
                w=tool(name)
            focus(w)
            flush(.5)
            inside(name,610,w[2]-32)
            m="MIDI-карта"
            mw=tool(m)
            focus(mw);flush(.45)
            assert mw[1:3]==(736,605)
            grab("m4",mw)
            inside(m,57,53)
            inside(m,114,60)
            grab("m5",mw)
            def notes():
                return json.loads((out/"user/demo/workspace.json").read_text())["settings"].get("midi_notes",[])
            eventually(lambda:notes()==list(range(1,33)),"fill note offsets",8)
            close_tool(m)
            focus(w)
            inside(name,610,w[2]-32)
            focus(tool(m));flush(.45)
            grab("m6",tool(m))
            close_tool(m)
            close_tool(name)
            result["midi_map"]=notes()
            return
        if args.preferences or args.configure or args.matrix or args.options:
            name="Настройки"
            screens="Конфигурация экрана"
            key("Control_L","comma")
            window=tool(name)
            focus(window)
            assert window[1]==726,window
            height=window[2]
            def save_panel(tag):
                focus(tool(name))
                flush(.5)
                return grab(tag,tool(name))
            save_panel("s1-general")
            inside(name,70,193)
            configure=(606,height-32)
            button_rect=(531,height-43,681,height-21)
            def configured():
                im=save_panel("s2-screens")
                return im if min(im.getpixel((542,height-31)))>=90 else None
            before=eventually(configured,"configure screens button painted",9)
            inside(name,441,321,5)
            after=save_panel("s3-scroll")
            assert before.crop(button_rect).tobytes()==after.crop(button_rect).tobytes()
            inside(name,*configure)
            conf=tool(screens)
            focus(conf)
            assert conf[1]==842,conf
            flush(.75)
            grab("s4-configure",conf)
            result.update(preferences_size=list(window[1:3]),screen_window=list(conf[1:3]),button=list(button_rect))
            if args.matrix:
                def touch(x,y,tag=None,right=False):
                    inside(screens,x,y,3 if right else 1)
                    if tag:
                        flush(.68)
                        grab(tag,tool(screens))
                def applied(fn,label):
                    return eventually(lambda:fn(request(url,"/state")["outputs"]), label,5)
                def house(fn,label):
                    return applied(lambda outputs:fn(outputs[0]),label)
                touch(65,378,"m01-stage")
                touch(59,90,"m02-audience")
                touch(580,375,"m03-corners")
                touch(296,411,"m04-enabled")
                house(lambda cfg:cfg["calibration"]["pin"],"pin enabled")
                touch(464,469,"m05-pin")
                touch(411,455)
                key("Control_L","a")
                key("3");key("0");key("Return")
                grab("m05-pin-edited",tool(screens))
                touch(525,316)
                house(lambda o:o["calibration"]["offsets"][0][0]==30,"first corner entry")
                touch(529,526,"m06-reset")
                house(lambda o:o["calibration"]["offsets"]==[[0,0]]*4,"corner reset")
                touch(696,376,"m07-alpha")
                touch(693,425,"m08-alpha-choices")
                touch(558,477,"m09-alpha-enabled")
                house(lambda o:o["calibration"]["alpha"]!="none","key enabled")
                touch(401,375)
                touch(790,428,"m10-target")
                touch(616,518,"m11-quadrants")
                house(lambda o:o.get("routing",{}).get("region")=="quadrants","quadrant")
                touch(785,485,"m12-bottom-right")
                house(lambda o:o["calibration"]["target"]==[960,540,960,540],"alignment")
                touch(336,92,"m13-modes")
                touch(298,175,"m14-grouped")
                house(lambda o:o["calibration"]["mode"]=="grouped","grouped")
                touch(678,184,"m15-extra")
                touch(310,92,"m15-mode")
                touch(305,203,"m16-edge")
                house(lambda o:o["calibration"]["mode"]=="edge_blend","edge blending")
                touch(543,204,"m17-seam")
                touch(459,483,"m18-curve")
                house(lambda o:o["routing"]["edges"][0]["left"]["curve"]=="cubic"
                    and o["routing"]["edges"][0]["right"]["curve"]=="linear","independent curves")
                touch(561,435)
                key("Control_L","a")
                for k in ("1","0","0","Return"): key(k)
                touch(463,315,"m18-width")
                house(lambda o:o["routing"]["edges"][0]["width"]==100,"seam width")
                close_tool(screens)
                save_panel("m18-return")
                inside(name,*configure)
                flush(.45)
                focus(tool(screens))
                flush(.78)
                grab("m18-reopen",tool(screens))
                house(lambda o:o["routing"]["edges"][0]["width"]==100,"reopened seam width")
                touch(219,50,"m19-outputs")
                key("Escape")
                assert not mirrors()
                result["matrix"]=True
            close_tool(screens)
            save_panel("s5-return")
            if args.configure:
                inside(name,*configure)
                screen2=tool(screens)
                focus(screen2)
                flush(.75)
                grab("s6-reopen",screen2)
                close_tool(screens)
            if args.options:
                def item(x,y,tag=None,double=False):
                    inside(name,x,y,1,double)
                    if tag:
                        save_panel(tag)
                def changed(fn,description):
                    file=out/"user/demo/workspace.json"
                    return eventually(lambda:file.exists() and fn(json.loads(file.read_text())["settings"]),description,9)
                item(71,120,"u1-general")
                item(670,197,"u2-church-off")
                changed(lambda s:not s["church_tools"],"disable church features")
                item(70,404,"u3-off-services")
                item(71,120)
                item(667,197)
                changed(lambda s:s["church_tools"],"restore church features")
                item(72,24)
                for k in "midi":key(k)
                save_panel("u4-search")
                item(85,84,"u5-devices")
                item(185,22)
                item(63,480,"u6-labels")
                def plus(tag):
                    img=save_panel(tag)
                    # Locate the actual plus stroke in the left part of table footer.
                    x0=231
                    for y in range(img.height-6, max(100,img.height-142), -1):
                        for x in range(x0+6,x0+30):
                            if all(min(img.getpixel((x+dx,y)))>89 for dx in range(-4,5)):
                                if all(min(img.getpixel((x,y+dy)))>80 for dy in range(-4,5)):
                                    return x,y
                    raise RuntimeError("Missing + in table footer")
                item(*plus("u6-labels-table"),"u7-new-label")
                for k in "testlabel":key(k)
                key("Return")
                save_panel("u8-label")
                changed(lambda s:any(l["name"]=="testlabel" for l in s["labels"]),"saved label")
                item(666,183,"u9-palette")
                item(528,215,"u9-advanced")
                key("Escape")
                focus(tool(name))
                item(70,450,"u10-groups")
                item(*plus("u10-table"),"u11-new")
                for k in "testgroup":key(k)
                key("Return")
                changed(lambda s:any(l["name"]=="testgroup" for l in s["groups"]),"saved group")
                item(579,height-31)
                key_window="Назначения клавиш"
                focus(tool(key_window))
                flush(.55)
                grab("u12-keymap",tool(key_window))
                inside(key_window,736,79)
                for k in "testgroup": key(k)
                grab("u13-filtered",tool(key_window))
                inside(key_window,709,161,1,True)
                key("j")
                flush(.8)
                grab("u14-bound",tool(key_window))
                changed(lambda s:any(l["name"]=="testgroup" and l["key"].upper()=="J" for l in s["groups"]),"saved J")
                close_tool(key_window)
                item(61,377,"u15-import")
                item(661,282,"u16-duration")
                key("Escape")
                result["settings_changed"]=True
            if args.preferences:
                for i,(y,page) in enumerate([(66,"account"),(120,"general"),(148,"updates"),
                                    (193,"screens"),(221,"audio"),(249,"network"),(277,"inputs"),
                                    (305,"devices"),(349,"media"),(377,"import"),(405,"integrations"),
                                    (450,"groups"),(478,"labels")]):
                    inside(name,70,y)
                    save_panel(f"t{i+1:02}-{page}")
                result["settings_pages"]=13
            close_tool(name)
            assert not mirrors() and request(url,"/state")["current"] is None
            result["configure"]=True
            return
        if args.capture_ui:
            capture="Настройки захвата"
            def record_screen(label):
                flush(.5)
                grab(label,tool(capture))
            click(1489,48);click(1510,122)
            focus(tool(capture))
            record_screen("c1-disk")
            inside(capture,473,97)
            record_screen("c2-source")
            inside(capture,272,201)
            record_screen("c3-stage")
            inside(capture,474,123)
            record_screen("c4-target")
            inside(capture,240,175)
            record_screen("c5-rtmp")
            assert tool(capture)[2]>=376, "RTMP form did not expand"
            inside(capture,473,124)
            inside(capture,257,149)
            record_screen("c6-disk")
            assert tool(capture)[2] <=310
            inside(capture,478,63)
            record_screen("c7-presets")
            inside(capture,304,108)
            record_screen("c8-save")
            for k in "example":key(k)
            key("Return")
            record_screen("c9-ready")
            assert not request(url,"/capture")["running"]
            close_tool(capture)
            layout=out/"user/demo/operator-layout.json"
            def preset():
                if layout.exists():
                    cfg=json.loads(layout.read_text())["recording"]
                    return next((s for n,s in cfg["items"] if n=="example"), None)
            profile=eventually(preset, "saved recording preset",8)
            assert Path(profile["directory"])==destination and profile["target"]=="disk",profile
            stage=next(s for s in request(url,"/state")["outputs"] if s["role"]=="stage")
            assert profile["source"]==stage["id"],profile
            assert "address" not in profile and "key" not in profile
            click(1490,48);click(1516,101)
            eventually(lambda:request(url,"/capture")["running"],"toolbar capture start",10)
            eventually(lambda:request(url,"/capture")["frames"]>=45,"capture frames",10)
            click(1490,48)
            grab("c10-stop",editor)
            click(1510,101)
            def stopped():
                c=request(url,"/capture")
                return c if not c["running"] and not c["finishing"] else None
            finished=eventually(stopped,"recording finalized",15)
            path=Path(finished["path"])
            assert path.parent==destination and not finished.get("error"),finished
            streams=json.loads(subprocess.check_output(["ffprobe","-v","error","-show_streams","-of","json",path]))["streams"]
            video=next(s for s in streams if s["codec_type"]=="video")
            assert (video["codec_name"],video["width"],video["height"])==("h264",1280,720)
            assert any(s["codec_type"]=="audio" and s["codec_name"]=="aac" for s in streams)
            assert not mirrors()
            result.update(capture_ui=True,stage=True,preset="example",frames=finished["frames"],size=[video["width"],video["height"]])
            return
        if args.interaction:
            settings=out/"user/demo/workspace.json"
            def workspace():
                return json.loads(settings.read_text()) if settings.exists() else {}
            click(35,48)
            name="Поиск"
            focus(tool(name))
            for k in "10":key(k)
            key("Down")
            grab("i1-search",tool(name))
            key("Control_L","Return")
            key("Return")
            eventually(lambda:"Ekkya Studio · "+name not in windows(),"choose presentation",6)
            focus(editor)
            grab("i2-selected",editor)
            key("Control_L","Shift_L","s")
            def added():
                data=workspace()
                if data.get("playlists"):
                    ids=data["playlists"][0]["presentation_ids"]
                    if len(ids)==6:
                        return ids
            ids=eventually(added,"playlist membership",8)
            assert ids[-1]==ids[1],ids
            click(104,49)
            click(161,165)
            grab("i3-apply-text",editor)
            key("Escape")
            click(1406,48);click(1460,122)
            name="Виды зала"
            focus(tool(name))
            inside(name,140,75)
            grab("i4-add-look",tool(name))
            for k in "test":key(k)
            key("Return")
            grab("i5-edit-look",tool(name))
            inside(name,450,54)
            grab("i6-activate",tool(name))
            close_tool(name)
            key("Control_L","Shift_L","s")
            def changed_look():
                prefs=workspace().get("settings",{})
                return next((l for l in prefs.get("looks",[]) if l["name"]=="test" and l["id"]==prefs["active_look"]),None)
            eventually(changed_look,"new look active",6)
            click(1404,47)
            grab("i7-looks",editor)
            key("Escape")
            assert not mirrors() and request(url,"/state")["current"] is None
            result.update(search=True,added_to_playlist=True,look=True)
            return
        if args.tools:
            click(36,48);verify_tool("Поиск","t1-search")
            click(1406,48);click(1468,122);verify_tool("Виды зала","t2-looks")
            click(1488,48);click(1499,121);verify_tool("Настройки захвата","t3-capture")
            key("Control_L","Alt_L","c");verify_tool("Календарь","t4-calendar")
            key("Control_L","Shift_L","t");verify_tool("Таймкод","t5-timecode")
            click(343,183,3);click(448,196);verify_tool("Быстрое редактирование","t6-quick")
            assert request(url,"/state")["current"] is None
            result["tools"]=True
            return
        if args.builds:
            def capture(label):
                flush(.55)
                grab(label,editor)
            click(369,49)
            click(536,484)
            click(1854,104)
            capture("b1-build")
            click(1777,154)
            capture("b2-picker")
            click(1529,228)
            capture("b3-transition")
            click(1749,389)
            capture("b4-ordered")
            click(289,49)
            capture("b5-show")
            click(340,193)
            capture("b6-slide")
            first = request(url, "/state")
            slide_id = first["current"]["id"]
            assert first["builds"]["step"] == 0
            result["steps"]=[0]
            for direction,step in [("Right",1),("Left",0),("Right",1)]:
                key(direction)
                def match_step():
                    s=request(url,"/state")
                    return s["current"]["id"] == slide_id and s["builds"]["step"] == step
                eventually(match_step, f"{direction} build step {step}", 5)
                result["steps"].append(step)
                capture(f"b{len(result['steps'])+5}-step{step}")
            key("Right")
            eventually(lambda: request(url,"/state")["current"]["id"] != slide_id, "next slide",5)
            capture("b10-next")
            result["builds"]=True
            return
        if args.editor:
            click(362,220)
            frozen=eventually(lambda:request(url,"/state").get("current"),"frozen first slide",4)
            def shot(name):
                flush(.4)
                grab(name,editor)
                assert request(url,"/state")["current"]==frozen,name
            key("Control_L","n")
            for k in "trial":key(k)
            key("Return")
            shot("e1-create")
            click(368,48)
            shot("e2-placeholder")
            click(883,556,1,True)
            for k in ["t","e","s","t","Return","s","p","l","i","t"]:key(k)
            shot("e3-inline")
            click(329,220)
            click(887,552)
            shot("e4-shape-tab")
            click(1764,100)
            shot("e5-text-tab")
            click(1856,100)
            shot("e6-build-tab")
            click(885,552,3)
            shot("e7-object-menu")
            key("Escape")
            click(293,11)
            shot("e8-editor-menu")
            key("Escape")
            click(450,48)
            shot("e9-flow")
            click(550,169)
            key("Control_L","Home")
            key("Down")
            key("Home")
            click(414,780)
            shot("e10-split")
            click(290,48)
            shot("e11-show")
            click(317,630,3)
            shot("e12-context")
            key("Escape")
            key("Control_L","Shift_L","s")
            eventually(lambda: (out/"user/demo/workspace.json").exists(), "autosave")
            presentations=json.loads((out/"user/demo/workspace.json").read_text())["presentations"]
            p=next(p for p in presentations if p["name"]=="trial")
            assert [[obj["content"]["text"]["text"] for obj in s["objects"]] for s in p["slides"]]==[["test"],["split"]],p
            assert p["slides"][0]["objects"][0]["rect"]=={"x":240,"y":135,"width":1440,"height":810}
            result["editor"]=True
            return
        if args.panels:
            def view(name):
                flush(.55)
                image=grab(name,editor)
                assert request(url,"/state")["current"] is None,name
                assert not request(url,"/capture")["running"],name
                return image
            click(35,45)
            verify_tool("Поиск","p1-search")
            click(103,46)
            view("p2-text")
            click(164,46)
            view("p3-themes")
            click(205,144)
            view("p4-layout")
            click(312,152)
            view("p5-apply")
            click(1406,47)
            view("p6-looks")
            click(1472,124)
            verify_tool("Виды зала","p7-looks-edit")
            click(1490,47)
            view("p8-live")
            click(1522,121)
            verify_tool("Настройки захвата","p9-capture")
            click(1878,48)
            parent=view("p10-status")
            click(1836,161)
            workspaces=view("p11-workspaces")
            def diff(a,b,box):
                delta = ImageChops.difference(a.crop(box),b.crop(box)).convert("L")
                return delta.width * delta.height - delta.histogram()[0]
            assert diff(parent, workspaces, (1610,184,1870,228))>4000, "workspace popup disappeared"
            key("Escape")
            click(1878,48)
            click(1875,117)
            controls=view("p11-controls")
            assert diff(parent,controls,(1590,188,1870,274))>9000, "show controls disappeared"
            key("Escape")
            click(1319,48)
            view("p12-no-media")
            click(1228,48)
            view("p13-catalog")
            for name,xpos in [("audience",1589),("stage",1684)]:
                focus(editor);click(xpos,48)
                try:
                    shown=painted(1)
                    result[name]=list(shown)
                    focus(editor)
                    click(xpos,48)
                    painted(0)
                except Exception:
                    print(windows());raise
            result["panels"]=True
            return
        if args.bible:
            import sqlite3
            def checkpoint(name, expected=None):
                flush(.4)
                grab(name,editor)
                assert request(url,"/state")["current"] == expected, name
            click(515,46)
            checkpoint("b0-library")
            click(761,457)
            db=out/"user/demo/bibles/bibles.sqlite3"
            def installed():
                if not db.exists():
                    return False
                with sqlite3.connect("file:"+str(db)+"?mode=ro",uri=True) as conn:
                    return conn.execute("select count(*) from verses where translation_id='russyn'").fetchone()[0]==31169
            eventually(installed,"RST installation",35)
            move(805,120)
            checkpoint("b1-genesis")
            click(1386,325)
            click(722,545)
            click(1130,702)
            move(820,120)
            checkpoint("b2-john")
            click(479,174)
            click(376,948)
            def current():
                s=request(url,"/state")["current"]
                return s if s and s["name"]=="От Иоанна 3:16" else None
            live=eventually(current,"Show the prepared verse",5)
            click(1203,212)
            click(711,881)
            click(1290,975)
            checkpoint("b3-psalm118",live)
            click(620,104)
            click(620,158)
            checkpoint("b4-favourite",live)
            click(407,922)
            move(810,123)
            checkpoint("b5-format",live)
            click(1298,228)
            click(1223,417)
            drag(1023,680,1000,695)
            checkpoint("b6-reference",live)
            click(62,976)
            click(93,101)
            key("Control_L","a")
            for k in ["j","o","h","n","space","3"]:key(k)
            key("Shift_L","semicolon")
            for k in ["1","6","Return"]:key(k)
            checkpoint("b7-keyboard",live)
            click(769,1017)
            click(715,1017)
            checkpoint("b8-extended",live)
            click(71,1018)
            checkpoint("b9-save-menu",live)
            click(100,950)
            key("Escape")
            key("Control_L","s")
            checkpoint("b10-saved",live)
            workspace=out/"user/demo/workspace.json"
            def saved():
                if not workspace.exists():return False
                docs=json.loads(workspace.read_text())["presentations"]
                return next((p for p in docs if p["name"]=="От Иоанна 3:15-17" and p["slides"]),None)
            doc=eventually(saved,"saved Bible presentation",12)
            result["bible"]={"current":live["name"],"saved":doc["name"],"slides":len(doc["slides"])}
            return
        if args.toolbar:
            reference=request(url,"/state")["current"]
            def check(name):
                flush(.25)
                grab(name,editor)
                assert request(url,"/state")["current"] == reference,name
                assert not mirrors(),name
            move(881,389)
            check("00-show")
            for name,xpos in [("01-text",103),("02-theme",165),("03-more",595),("04-looks",1407),
                              ("05-capture",1489),("06-status",1877),("07-search",35)]:
                click(xpos,47)
                if name=="07-search":
                    verify_tool("Поиск", name)
                else:
                    check(name)
                    key("Escape")
                click(920,70)
            click(371,47)
            check("08-edit")
            click(451,47)
            check("09-reflow")
            click(516,47)
            check("10-bible")
            click(289,47)
            check("11-return")
            for n,kind in enumerate(("stage","theme","credits","overlay","mask")):
                click(595,47)
                click(620,100+n*22)
                check(f"{12+n}-{kind}")
                click(289,47)
                check(f"{17+n}-return")
            result["toolbar"]=True
            return
        if args.record_tutorials:
            move(884,440)
            flush(7.)
            with lesson("slides") as tell:
                tell("01     Показ слайдов     /     Откройте плейлист и выберите первый слайд.")
                flush(1.35)
                click(351,248)
                flush(1.4)
                tell("Оранжевая рамка отмечает слайд в эфире. Справа виден результат для зала.")
                move(1680,213)
                flush(2.2)
                tell("Нажмите стрелку вправо для следующего слайда. Стрелка влево вернёт предыдущий.")
                move(675,245)
                key("Right")
                flush(1.7)
                key("Left")
                flush(1.6)
                tell("Кнопка «Т» показывает только текст. В зале оформление остаётся прежним.")
                click(1348,781)
                flush(2.3)
                tell("Соседняя кнопка включает таблицу с миниатюрами, названиями и текстом.")
                click(1373,781)
                flush(2.2)
                tell("Верните сетку. Клавиша F2 убирает текст слайда, фон остаётся.")
                click(1322,781)
                flush(.6)
                key("F2")
                flush(1.8)
                tell("F3 убирает фон. Щелчок по слайду снова выводит его в зал.")
                key("F3")
                flush(1.4)
                click(351,248)
                flush(2.)
            assert request(url,"/state")["current"]
            with lesson("outputs") as tell:
                tell("02     Зал и сцена     /     Откройте меню «Окно» и наведите на «Новый вывод в окне».")
                flush(1.2)
                click(371,13)
                move(520,102,.95)
                tell("Выберите Screen в группе «Зрительный зал».")
                move(548,102,.04)
                move(584,102,.03)
                click(618,125)
                painted(1)
                house=windows()["Ekkya Studio · Screen"]
                x.XMoveWindow(display,c_ulong(house[0]),460,250)
                focus(house)
                tell("Это отдельное окно зала. В нём видны фон и оформление слайда.")
                move(1007,638)
                flush(2.5)
                tell("Вернитесь к оператору. В том же меню откройте «Экран сцены».")
                focus(editor)
                click(371,13)
                move(521,102,.65)
                move(548,102,.04)
                move(584,102,.03)
                click(620,168)
                painted(2)
                stage=windows()["Ekkya Studio · Экран сцены"]
                x.XMoveWindow(display,c_ulong(stage[0]),460,250)
                focus(stage)
                tell("На сцене видны текущий и следующий текст. Внизу таймер, часы и остаток видео.")
                move(1109,732)
                flush(2.8)
                tell("Esc закрывает только активное окно. Окно зала остаётся открытым.")
                key("Escape")
                painted(1)
                focus(house)
                flush(2.1)
                key("Escape")
                painted(0)
                focus(editor)
                tell("Ctrl + Shift + C открывает таймеры. Запустите первый таймер.")
                key("Control_L","Shift_L","c")
                move(1889,598,.68)
                click(1892,598)
                flush(2.)
                tell("Повторный щелчок ставит отсчёт на паузу. Соседняя кнопка сбрасывает время.")
                click(1892,598)
                flush(.8)
                click(1870,598)
                flush(2.)
            result["lessons"]=2
            return
        grab("01-editor", editor)
        assert not mirrors()
        click(360, 240)
        live = eventually(lambda: request(url, "/state").get("current"), "slide on air", 6)
        result["slide"] = bool(live)
        flush(.55)
        grab("02-live", editor)

        def new_output(label, y, count):
            focus(editor)
            click(381, 15)
            move(527, 107, .52)
            grab(label+"-menu", editor)
            move(552, 107, .06)
            move(594, 107, .06)
            click(618, y)
            return painted(count)

        first = new_output("03-audience", 130, 1)
        second = new_output("04-stage", 172, 2)
        assert set(first) < set(second)
        result["native_windows"] = len(second)
        visible = windows()
        print(visible, flush=True)
        others = [w for name, w in visible.items() if name != "Ekkya Studio"]
        assert len(others) == 2
        assert all(w[1] == 1000 and w[2] in (562,563) for w in others)
        captures = []
        for i, win in enumerate(others):
            focus(win)
            flush(.48)
            stage = visible["Ekkya Studio · Экран сцены"] == win
            frame = grab("stage" if stage else "audience", win)
            assert max(high for low, high in frame.getextrema()) > 200
            if stage:
                assert frame.getpixel((910, 425)) == (0, 0, 0)
                assert frame.crop((30, 471, 285, 540)).getextrema()[0][1] > 140
            else:
                assert frame.getpixel((853, 221))[2] > 90
            captures.append(frame)
        assert captures[0].tobytes() != captures[1].tobytes()
        for i, win in enumerate(others):
            focus(win)
            key("Escape")
            painted(1-i)
        result["closed_independently"] = True
        focus(editor)
        assert request(url, "/state")["current"] == live
        key("Control_L", "Shift_L", "c")
        tab("06-timers", 2)
        def timer():
            return request(url, "/state")["timers"][0]
        click(1892, 598)
        eventually(lambda: timer()["running"] and timer()["remaining_seconds"] < 299.95, "timer running", 4)
        click(1892, 598)
        eventually(lambda: not timer()["running"], "timer paused", 4)
        click(1870, 598)
        eventually(lambda: not timer()["running"] and timer()["remaining_seconds"] == 300, "timer reset", 4)
        result["timer_controls"] = True
        key("Control_L", "m")
        tab("07-messages", 3)
        key("Control_L", "Shift_L", "p")
        tab("08-overlays", 4)
        key("Control_L", "Shift_L", "m")
        tab("09-macros", 5)
        key("Control_L", "Shift_L", "v")
        hidden = grab("10-media-closed", editor)
        key("Control_L", "Shift_L", "v")
        shown = grab("11-media-reopened", editor)
        assert shown.getpixel((211, 810)) == (18, 18, 18) != hidden.getpixel((211, 810))
        result["media_panel"] = True
        key("Alt_L", "s")
        tab("12-stage-panel", 1)
        key("Control_L", "Shift_L", "a")
        tab("13-audio", 0)
        result["sidebar_shortcuts"] = 6
        click(259, 1017)
        eventually(lambda: request(url, "/state")["media_transition_ms"] == 350, "background fade", 4)
        assert request(url, "/state")["transition_ms"] == live["transition_ms"]
        click(235, 1017)
        eventually(lambda: not request(url, "/state")["media_transition_ms"], "background cut", 4)
        result["independent_transitions"] = True
        # Copy/cut and paste typed text in a real native field. No system
        # clipboard crosses the private X11 server.
        click(841, 1016)
        for letter in "zzz":
            key(letter)
        move(508, 687)
        def poster():
            return grab("14-clipboard", editor).getpixel((343, 903))
        filtered = poster()
        key("Control_L", "a")
        key("Control_L", "c")
        key("Control_L", "x")
        eventually(lambda: poster() != filtered, "cut clears filter", 4)
        key("Control_L", "v")
        eventually(lambda: poster() == filtered, "paste restores filter", 4)
        key("Control_L", "a")
        key("BackSpace")
        eventually(lambda: poster() != filtered, "filter reset", 4)
        result["clipboard"] = True
        key("Escape")
        assert request(url, "/state")["current"] == live, "Leaving the filter cleared the slide"
        result["escape_in_filter"] = True
        key("Control_L", "p")
        flush(.54)
        click(930, 496)
        grab("15-print", editor)
        click(851, 635)
        handout=out / "handout.html"
        eventually(lambda: handout.exists() and handout.read_bytes().endswith(b"</html>"), "print preview", 40)
        text=handout.read_text()
        assert text.count("<section>") == 2 and text.count("data:image/png;base64,") == 4
        assert "file://" not in text and "https://" not in text
        result["printed_pages"] = 2
        flush(.5)
        click(419, 13)
        move(428, 77)
        grab("16-help", editor)
        click(434, 76)
        captured = out / "urls.txt"
        catalog = "https://studio.ekkya.ru/features/"
        eventually(lambda: captured.exists() and captured.read_text().splitlines() == [catalog],
                   "feature catalog routed to the test browser", 6)
        assert request(url,"/state")["current"] == live
        result["feature_catalog"] = catalog
        click(419, 13)
        click(434, 96)
        move(494, 645)
        grab("17-training", editor)
        click(765, 533)
        click(765, 586)
        lessons = out / "lessons.txt"
        eventually(lambda: lessons.exists() and lessons.read_text().splitlines() == ["slides.mp4", "outputs.mp4"],
                   "local videos handed to the player", 4)
        result["training_links"] = 2
        key("Escape")
        key("Control_L", "Alt_L", "p")
        grab("18-planning", editor)
        click(778, 544)
        eventually(lambda: captured.read_text().splitlines() == [catalog, "https://www.planningcenteronline.com/"],
                   "provider link routed to a test launcher", 4)
        result["external_link_stub"] = True
        click(1154, 432)
        # Check the actual slide navigation and layer actions, independent
        # of the similarly named controls in the toolbar.
        key("Right")
        eventually(lambda: request(url,"/state")["current"]["id"] != live["id"], "next slide",4)
        key("Left")
        eventually(lambda: request(url,"/state")["current"] == live, "previous slide",4)
        key("F2")
        state_without_slide=request(url,"/state")
        assert state_without_slide["current"] is None and state_without_slide["media"] is not None
        key("F3")
        assert request(url,"/state")["media"] is None
        click(364,240)
        eventually(lambda: request(url,"/state")["current"] == live, "restore slide",4)
        result["layer_shortcuts"] = True
        assert request(url, "/state")["current"] == live
        assert not mirrors()
        result["current_preserved"] = True
        result["passed"] = True
    except Exception:
        print(subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)[:900])
        if "editor" in locals():
            grab("failed", editor)
        raise
    finally:
        stop_operator(proc)
        if wm and wm.poll() is None:
            wm.terminate()
            wm.wait(timeout=4)
        if health:
            stop_capture_runtime(url, health, proc, state, result)
        (out / "evidence.json").write_text(json.dumps(result, indent=2)+"\n")
        x.XCloseDisplay(display)
        print(result)


if __name__ == "__main__":
    main()
