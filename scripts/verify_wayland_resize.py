#!/usr/bin/env python3
"""Check two frameless tool windows on an isolated KWin virtual desktop.

Run as the child of verify_virtual_displays.py. This probe has no access to
other Wayland sockets and requires Plasma's protocol XML and a C compiler.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from capture_interface_states import allocated_port, owned_runtime_health, stop_operator, stop_capture_runtime
from verify_output_windows import eventually
from capture_operator_reference import request


def build_probe(directory, xml):
    if xml is None:
        source = Path(os.environ.get("CARGO_HOME", Path.home()/".cargo")) / "registry/src"
        roots = [Path("/usr/share/plasma-wayland-protocols"), *sorted(source.glob(
            "*/wayland-protocols-plasma-*/plasma-wayland-protocols/src/protocols"))]
        xml = next((root for root in roots if (root / "fake-input.xml").is_file()), None)
    if not xml:
        raise SystemExit("Supply --protocols with the Plasma Wayland protocol XML directory")
    code = [str(Path(__file__).parent/"fixtures/wayland_resize.c")]
    for stem in ("fake-input", "plasma-window-management"):
        for option, ext in (("client-header", ".h"), ("private-code", ".c")):
            subprocess.run(["wayland-scanner", option, xml/(stem+".xml"), directory/(stem+ext)], check=True)
        code.append(str(directory/(stem+".c")))
    driver = directory / "resize-probe"
    subprocess.run(["cc", "-Wall", "-O2", "-I", directory, *code, "-lwayland-client", "-o", driver], check=True)
    return driver


def verify(binary, out, driver):
    env=dict(os.environ,EKKYA_TEST_SILENT='1',RUST_LOG='egui_winit=trace')
    port=allocated_port()
    base=f"http://127.0.0.1:{port}"
    state=out/'user/demo/show-state'
    health=None
    report={}
    with (out/'operator.log').open('w') as log:
        proc=subprocess.Popen([str(binary),'--window-size','1280x720','--no-splash','--demo','--data-dir',str(out/'user'),'--port',str(port),'--ui-scale','1','--language','ru'],stdin=subprocess.DEVNULL,stdout=log,stderr=log,env=env,start_new_session=True)
        runtime=subprocess.Popen([str(driver)],text=True,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
        def do(cmd):
            runtime.stdin.write(cmd+'\n')
            runtime.stdin.flush()
            rows=[]
            for s in runtime.stdout:
                if s.strip()=='OK':return rows
                rows.append(s.strip())
            raise RuntimeError((runtime.poll(),cmd))
        def geo(name):
            for s in do('?'):
                pid,x,y,w,h,title=s.split(' ',5)
                if title.endswith(name) and int(pid) in (0,proc.pid) and int(w)>0:return tuple(map(int,(x,y,w,h)))
        def key(*codes):
            for k in codes:do(f'key {k} 1')
            time.sleep(.09)
            for k in codes[::-1]:do(f'key {k} 0')
            time.sleep(.35)
        def mov(x,y,delay=.15):
            do(f'xy {x} {y}')
            time.sleep(delay)
        def drag(name,x,y,dx,dy,tag,resize=False):
            before=geo(name)
            ax,ay=before[0]+x,before[1]+y
            mov(ax,ay)
            do('button 1')
            time.sleep(.07)
            for j in range(1,11):
                mov(ax+round(dx*j/10),ay+round(dy*j/10),.045)
            do('button 0')
            # KWin can still be applying queued configure events on a software
            # renderer. Keep the pointer stationary until the final geometry
            # settles, then require every subsequent pointer move to leave it
            # untouched. An unchanged window or endless resize must time out.
            released = changed = time.monotonic()
            last = before
            # Resizes wait for a new client buffer, which can take over a
            # second with llvmpipe. Movement only requires the compositor.
            quiet = 1.5 if resize else .4

            def settled():
                nonlocal changed, last
                current = geo(name)
                if current != last:
                    last, changed = current, time.monotonic()
                if current and current != before and time.monotonic() - changed >= quiet:
                    return current

            after = eventually(settled, f'{tag} stable geometry after release', 5)
            report.setdefault('last_change_ms', {})[tag] = round(1000 * (changed - released))
            print(tag,before,after,flush=True)
            assert after and (after[2:]!=before[2:] if resize else (before[:2]!=after[:2] and before[2:]==after[2:]))
            for p in [(72,200),(367,22),(380,24),(167,149),(360,42),(28,487)]:
                mov(after[0]+p[0],after[1]+p[1],.055)
                assert geo(name)==after,(tag,'sticky move after release',geo(name))
            # A slow backend must not hide a grab by delaying the update.
            time.sleep(quiet)
            assert geo(name)==after,(tag,'delayed move after release',geo(name))
            report[tag]=after
            return after
        def click(w,x,y):
            mov(w[0]+x,w[1]+y);do('button 1');time.sleep(.08);do('button 0');time.sleep(.48)
        try:
            health=eventually(lambda:owned_runtime_health(base,proc,state),'owned',15)
            time.sleep(1.)
            print('clients',do('?'),flush=True)
            w=eventually(lambda:geo('Ekkya Studio'),'operator window',6)
            click(w,w[2]//2,w[3]//2)
            key(29,51)
            print('after Ctrl+,',do('?'),flush=True)
            name="Настройки"
            cfg="Конфигурация экрана"
            w=eventually(lambda:geo(name),'preferences',5)
            time.sleep(.65)
            w=geo(name)
            dx=-73 if w[0]>100 else 98
            dy=35 if w[1]+w[3]+75<1080 else -39
            w=drag(name,344,28,dx,dy,'move')
            w=drag(name,w[2]-3,w[3]-3,119 if w[0]+w[2]+160<1920 else -50,-86,'resize',True)
            w=drag(name,410,20,-dx,-dy,'move-again')
            click(w,70,194)
            click(w,w[2]-119,w[3]-32)
            c=eventually(lambda:geo(cfg),'configure screens',6)
            time.sleep(.45)
            c=geo(cfg)
            c=drag(cfg,c[2]//2,16,82 if c[0]<870 else -84,39 if c[1]<305 else -38,'move-config')
            c=drag(cfg,c[2]-3,c[3]-3,66 if c[0]+c[2]+95<1920 else -30,-61,'resize-config',True)
            key(1)
            eventually(lambda: not geo(cfg), 'close screen configuration', 5)
            print('after Escape',do('?'),flush=True)
            assert not geo(cfg) and geo(name)
            click(w,70,121)
            click(w,w[2]-25,19)
            eventually(lambda:not geo(name),"close",5)
            assert not request(base,"/displays")['windows']
            report['passed']=True
        finally:
            runtime.stdin.close()
            runtime.wait(timeout=4)
            stop_operator(proc)
            if health:stop_capture_runtime(base,health,proc,state,report)
            (out/'evidence.json').write_text(json.dumps(report,indent=2))
            print(report)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--protocols", type=Path)
    args = parser.parse_args()
    if (os.environ.get("WAYLAND_DISPLAY") != "wayland-studio-test" or
        not os.environ.get("XDG_RUNTIME_DIR", "").startswith("/tmp/presentation-studio-test-") or
        "WAYLAND_SOCKET" in os.environ):
        raise SystemExit("Run inside scripts/verify_virtual_displays.py only")
    args.output.mkdir(parents=True)
    with tempfile.TemporaryDirectory() as tmp:
        verify(args.binary.absolute(), args.output.absolute(), build_probe(Path(tmp), args.protocols))


if __name__ == "__main__":
    main()
