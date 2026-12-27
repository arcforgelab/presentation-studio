#!/usr/bin/env python3
"""Exercise an update, custom root and recall in an isolated Xvfb/home."""
from ctypes import c_ulong
from pathlib import Path
import argparse
import json
import os
import re
import subprocess
import tempfile
import time
from PIL import ImageGrab
from verify_desktop_clicks import connect
from verify_output_windows import eventually


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--installer',type=Path,required=True)
    parser.add_argument('--previous',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    opts=parser.parse_args()
    if not __debug__:raise SystemExit("Assertions must be enabled")
    out=opts.output.absolute()
    out.mkdir(parents=True,exist_ok=False)
    x,xt,display=connect()
    installer=opts.installer.resolve(strict=True)
    previous=opts.previous.resolve(strict=True)
    report={}
    with tempfile.TemporaryDirectory(dir=out) as temp:
        home=Path(temp)
        env=dict(os.environ,HOME=temp,LANG="ru_RU.UTF-8",LC_ALL="ru_RU.UTF-8",GDK_BACKEND='x11',
                 XDG_RUNTIME_DIR=temp,XDG_CONFIG_HOME=str(home/'config'),XDG_CACHE_HOME=str(home/'cache'),
                 XDG_DATA_HOME=str(home/'data'),PRESENTER_DESKTOP_DIR=str(home/'Desktop'),NO_AT_BRIDGE='1')
        for var in ['DBUS_SESSION_BUS_ADDRESS','WAYLAND_DISPLAY','SESSION_MANAGER','PRESENTER_BIN_DIR','PRESENTER_INSTALL_ROOT','PRESENTER_DATA_HOME','KDE_FULL_SESSION']:
            env.pop(var,None)

        def command(*args):
            return subprocess.check_output(args,env=env,text=True,timeout=180,cwd=home)
        def key():
            k=x.XKeysymToKeycode(display,x.XStringToKeysym(b'Return'))
            for state in (1,0):
                xt.XTestFakeKeyEvent(display,k,state,0)
                x.XSync(display,0)
                time.sleep(.12)
        def capture(tag,window):
            fields=dict(re.findall(r'^\s*([^:\n]+):\s*(-?\d+)',command('xwininfo','-id',str(window),'-stats'),re.M))
            a,b,w,h=[int(fields[s]) for s in ('Absolute upper-left X','Absolute upper-left Y','Width','Height')]
            ImageGrab.grab(xdisplay=os.environ['DISPLAY'],bbox=(a,b,a+w,b+h)).save(out/(tag+'.png'))
        def find(title):
            tree=command('xwininfo','-root','-tree')
            hit=re.search('0x([a-f0-9]+) "'+re.escape(title)+'"',tree)
            return int(hit[1],16) if hit else None
        def version():
            return command(home/'.local/bin/ekkya-studio','--version').strip().split()[-1]
        def gui(tag,folder,existing,expected):
            with (out/(tag+'.log')).open('w') as log:
                proc=subprocess.Popen([installer,'--gui'],env=env,cwd=home,stdout=log,stderr=log)
            try:
                window=eventually(lambda:find(expected),'installer window '+expected,60)
                x.XSetInputFocus(display,c_ulong(window),2,0)
                x.XSync(display,0);time.sleep(.7)
                capture(tag,window)
                key()
                eventually(lambda: (folder/'current').is_symlink() and (folder/'current').resolve()!=existing,
                           'activated release',45)
                time.sleep(.7);capture(tag+'-done',window)
                key()
                assert proc.wait(15)==0
                assert (folder/'previous').resolve()==existing
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    proc.wait(10)
        initial=home/'.local/opt/presentation-studio'
        sentinel=home/'data/presenter/untouched'
        sentinel.parent.mkdir(parents=True);sentinel.write_text('do not change')
        command(previous,'--install','--no-desktop')
        old=(initial/'current').resolve()
        report['original']=version()
        before=command(installer,'--info')
        assert 'Обновить' in before and report['original'] in before
        assert (initial/'current').resolve()==old
        gui('upgrade',initial,old,'Обновить Ekkya Studio')
        report['upgraded']=version()
        assert report['upgraded'] in installer.name
        custom=home/'Новая папка для Studio'
        command(installer,'--install','--prefix',custom,'--no-desktop')
        selected=(custom/'current').resolve()
        assert selected.is_dir() and selected.is_relative_to(custom)
        assert version()==report['upgraded']
        after=command(installer,'--info')
        assert 'Переустановить' in after and str(custom) in after
        gui('reinstall',custom,selected,'Переустановить Ekkya Studio')
        assert (home/'Desktop/Ekkya Studio.desktop').is_file()
        assert sentinel.read_text()=='do not change'
        assert old.is_dir() and (initial/'previous').resolve()==old
        report.update(custom_path=True,remembered=True,backup=True,settings_preserved=True)
        (out/'report.json').write_text(json.dumps(report,indent=2))
        print(report)
    x.XCloseDisplay(display)


if __name__=='__main__': main()
