#!/usr/bin/env python3
"""Measure from native loopback commands through an observed, submitted surface.

Run inside verify_virtual_displays.py. No interaction with active shows, remote
services or physical outputs. This is a software measurement, excluding input
devices, monitor scanout and projector latency.
"""
import argparse
import contextlib
import http.client
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import time
import uuid
from capture_interface_states import allocated_port, owned_runtime_health, stop_capture_runtime, stop_operator
from verify_output_windows import eventually


def summary(xs):
    return dict(median=round(statistics.median(xs), 2),
                p95=round(sorted(xs)[math.ceil(len(xs)*.95)-1], 2), max=round(max(xs), 2))


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--binary',type=Path,default=Path('target/release/presenter'))
    parser.add_argument('--rounds',type=int,default=40)
    parser.add_argument('--clip',type=Path)
    args=parser.parse_args()
    if not os.environ.get('WAYLAND_DISPLAY','').startswith('wayland-studio-test'):
        parser.error('requires verify_virtual_displays.py')
    out=args.output.absolute()
    out.mkdir(parents=True,exist_ok=False)
    state=out/'workspace'/'demo'/'show-state'
    port=allocated_port()
    base=f'http://127.0.0.1:{port}'
    client=http.client.HTTPConnection('127.0.0.1',port,timeout=5)
    report={'cases':{}}
    command=[str(args.binary.absolute()),'--demo','--no-splash','--data-dir',str(out/'workspace'),
             '--port',str(port),'--language','ru','--window-size','1440x840']
    with (out/'operator.log').open('w') as log:
        process=subprocess.Popen(command,env=dict(os.environ,EKKYA_TEST_SILENT='1'),
            stdin=subprocess.DEVNULL,stdout=log,stderr=log,start_new_session=True)
    health=None
    try:
        health=eventually(lambda:owned_runtime_health(base,process,state),'isolated show')
        def call(path,command=None,method=None):
            headers={'Content-Type':'application/json'}
            payload=None if command is None else json.dumps(command).encode()
            client.request(method or ('GET' if payload is None else 'POST'),path,payload,headers)
            response=client.getresponse()
            content=response.read()
            assert response.status in (200,201,202,204),(path,response.status)
            return json.loads(content) if content else {}

        def act(**command):
            data=call('/command',dict(protocol_version=health['protocol_version'],
                                     request_id=str(uuid.uuid4()),command=command))
            assert data['accepted'] and not data['error']
            return data['state']['revision']

        def ready():
            ws=call('/workspace')
            live=call('/state')
            if not ws['presentations'] or len(live['outputs'])<2:
                return None
            return ws

        catalog=eventually(ready,'loaded workspace')
        time.sleep(.8)
        outputs=call('/state')['outputs']
        assert outputs and not any(o['enabled'] for o in outputs)
        windows={o['role']:call('/windowed-outputs',{'source':o['id']},'PUT')['id'] for o in outputs[:2]}
        def check_views():
            views=call('/displays')['windows']
            return views if set(views)==set(windows.values()) and all(w['frames'] and not w['error'] for w in views.values()) else None

        views=eventually(check_views,'both windows')
        report.update(sizes={k:[views[key]['width'],views[key]['height']] for k,key in windows.items()})
        prototype=catalog['presentations'][0]['slides'][0]['objects'][0]
        slides=[]
        for i in range(4):
            obj=dict(prototype,id=f'body-{i}',rect=dict(x=96,y=185,width=1728,height=730))
            obj['content']=dict(kind='text',text=dict(text=f'Воскресное служение\nСтрока {i+1}',
                font_family='DejaVu Sans',font_size=92,color=[255]*4,bold=True,italic=False,
                align='center',line_height=1.1,spans=[]))
            slides.append(dict(id=f'cue-{i}',name=f'Cue {i+1}',group='PreShow',width=1920,
                height=1080,background=[0]*4,objects=[obj],notes='',transition_ms=0))
        def switch(i):
            start=time.perf_counter()
            current=call('/health')
            assert (health['instance_id'],health['pid'])==(current['instance_id'],current['pid'])
            handshake=time.perf_counter()
            revision=act(type='take',slide=slides[i%4],next=slides[(i+1)%4],presentation_name='Service')
            accepted=time.perf_counter()
            completed={}
            while len(completed)<len(windows):
                if time.perf_counter()-start>5:raise RuntimeError('stalled display')
                active=call('/displays')['windows']
                stamp=time.perf_counter()
                for key,name in windows.items():
                    if active[name]['revision']>=revision and not active[name]['error']:
                        completed.setdefault(key,stamp)
                if len(completed)<len(windows):time.sleep(.001)
            completed.update(handshake=handshake,ack=accepted,both=max(completed.values()))
            return {key:round(1000*(value-start),3) for key,value in completed.items()}

        for mode in (['text','motion'] if args.clip else ['text']):
            if mode=='motion':
                asset=dict(id='motion',kind='video',path=str(args.clip.resolve(strict=True)),
                           name='Motion',looping=True,muted=True)
                begin=time.perf_counter()
                act(type='set_media',media=asset)
                eventually(lambda:call('/displays')['windows'][windows['audience']]['media_frames']>0,'first video frame',30)
                report['cold_video_observed_ms']=round((time.perf_counter()-begin)*1000,2)
                time.sleep(1)
            startup=[switch(i) for i in range(4)]
            rows=[]
            for i in range(args.rounds):
                time.sleep(.084+(i%5)*.008)
                rows.append(switch(i))
            data={key:summary([s[key]for s in rows])for key in rows[0]}
            print(mode,data,flush=True)
            report['cases'][mode]=dict(starts=startup,samples=rows,summary_ms=data)
            assert process.poll() is None
        if args.clip:
            # Preload the upcoming clip without changing the current picture.
            prepared=[]
            for index in range(6):
                act(type="clear",layer=None)
                asset=dict(id=f"prepared-{index}",kind="video",path=str(args.clip.resolve(strict=True)),
                           name="Next video",looping=True,muted=True)
                incoming=dict(slides[2],media=asset)
                act(type="take",slide=slides[1],next=incoming,presentation_name="Service")
                eventually(lambda:call('/media/prepared').get('media_id')==asset["id"],'preloaded video',35)
                assert call('/state')['media'] is None
                before=call('/displays')['windows'][windows['audience']]['media_frames']
                start=time.perf_counter()
                assert call('/health')['pid']==health['pid']
                revision=act(type='take',slide=incoming,next=slides[3],presentation_name='Service')
                while True:
                    painted=call('/displays')['windows']
                    if all(w['revision']>=revision for w in painted.values()) and painted[windows['audience']]['media_frames']>before:break
                    if time.perf_counter()-start>5:raise RuntimeError("preloaded video failed")
                    time.sleep(.001)
                prepared.append(round((time.perf_counter()-start)*1000,3))
                eventually(lambda:call('/media/transport')['playing'],'promoted transport')
                time.sleep(.12)
            report['preloaded_video']={'ms':prepared,'summary_ms':summary(prepared)}
            print("preloaded",report["preloaded_video"],flush=True)
        report['status']='passed'
    finally:
        with contextlib.suppress(Exception):
            client.close()
        stop_operator(process)
        stop_capture_runtime(base,health,process,state,report)
        (out/'evidence.json').write_text(json.dumps(report,indent=2)+'\n')
    assert report.get('own_runtime_stopped')


if __name__=='__main__':
    main()
