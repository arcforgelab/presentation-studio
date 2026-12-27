#!/usr/bin/env python3
"""Measure a real splash lifetime on a private KWin Wayland session only."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from capture_interface_states import allocated_port, owned_runtime_health, stop_operator, stop_capture_runtime
from verify_output_windows import eventually

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--output',required=True,type=Path)
    parser.add_argument('--binary',default=Path("target/release/presenter"),type=Path)
    args=parser.parse_args()
    if not os.environ.get('WAYLAND_DISPLAY','').startswith('wayland-studio-test'):
        parser.error('Use verify_virtual_displays.py')
    root=args.output.absolute()
    root.mkdir(exist_ok=False,parents=True)
    health=None
    state=root/'data/demo/show-state'
    result={}
    port=allocated_port()
    url=f'http://127.0.0.1:{port}'
    log=root/'operator.log'
    with log.open("w") as stream:
        proc=subprocess.Popen([args.binary.absolute(),"--port",str(port),"--demo","--data-dir",root/'data',
                      '--window-size','1440x880','--ui-scale','1'],
            env=dict(os.environ,WAYLAND_DEBUG='client',EKKYA_TEST_SILENT='1'),
            stdin=subprocess.DEVNULL,stdout=stream,stderr=stream,start_new_session=True)
    def evidence():
        if proc.poll() is not None:
            raise RuntimeError('UI exited before reaching the workspace')
        text=log.read_text(errors="replace")
        def millis(t):
            parts=[float(s) for s in t.split(":")]
            if len(parts)==3:
                return ((parts[0]*60+parts[1])*60+parts[2])*1000
            return parts[0]
        start = re.search(r'\[\s*([\d:.]+)\][^\n]*?wl_surface[#@](\d+)\.attach\(wl_buffer',text)
        change = re.search(r'\[\s*([\d:.]+)\][^\n]*?set_window_geometry\(0, 0, 1440, 880\)',text)
        if start and change:
            assert 'set_app_id("ru.ekkya.Studio")' in text
            assert 'set_window_geometry(0, 0, 800, 500)' in text[:start.start()]
            t=round((millis(change[1])-millis(start[1]))%(24*3600000),2)
            result.update(app_id="ru.ekkya.Studio",splash_ms=t)
            assert 2600<=t<3400,t
            return True
        return False
    try:
        health=eventually(lambda:owned_runtime_health(url,proc,state),'own runtime')
        eventually(evidence,'real splash followed by the operator',13)
    finally:
        stop_operator(proc)
        stop_capture_runtime(url,health,proc,state,result)
        (root/'evidence.json').write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps(result))
if __name__=='__main__':main()
