#!/usr/bin/env python3
"""Linux memory/CPU profiling for a private Ekkya Studio show. No active workspace is read.

Measure PSS per process, CPU-seconds and per-screen submitted frames. These are
not measurements of actual scan-out latency. Run with verify_virtual_displays.py
unless --headless is set. Benchmarks use only the supplied synthetic clips.
"""
import argparse
import json
import os
import hashlib
from pathlib import Path
import signal
import socket
import statistics as stats
import struct
import subprocess
import time
import urllib.request
import uuid
import psutil

MIB=1024**2
def getport():
    with socket.socket() as s:
        s.bind(('127.0.0.1',0))
        return s.getsockname()[1]
def wait_for(fn,description,timeout=15):
    end=time.monotonic()+timeout
    error=None
    while time.monotonic()<end:
        try:
            result=fn()
            if result:
                return result
        except (OSError,ValueError,psutil.NoSuchProcess) as exc:
            error=str(exc)
        time.sleep(.018)
    raise RuntimeError(str((description,error)))
def handle(proc):
    try:
        return proc.cmdline()
    except (OSError,psutil.NoSuchProcess):
        return []
def decoder_info(proc):
    cmd=handle(proc)
    if '--mmap' not in cmd:return None
    return Path(cmd[cmd.index('--mmap')+1])
def published(path):
    # Only the published sequence is observed. No frame payload is read.
    try:
        with path.open('rb',buffering=0) as f:
            active=os.pread(f.fileno(),1,8)
            if active not in (b'\0',b'\1'):return None
            offset=64+active[0]*(64+3840*2160*4)
            raw=os.pread(f.fileno(),27,offset)
            if len(raw)!=27:return None
            sequence,w,h,pts=struct.unpack('<QIIQ',raw[:24])
            layout={0:'RGBA',1:'NV12',2:'I420'}.get(raw[24],'unsupported')
            if sequence and w and h:return dict(sequence=sequence,width=w,height=h,pts_ns=pts,layout=layout)
    except OSError:return None

def framebuffer(procs):
    # Filter pmon rows by PIDs owned by this test. Exclude the user's other
    # windows, virtual compositor, and any background driver allocations.
    try:
        data=subprocess.check_output(["nvidia-smi","pmon","-s","m","-c","1"],timeout=4,stderr=subprocess.DEVNULL,text=True)
    except (OSError,subprocess.SubprocessError):
        return {}
    names={str(p["pid"]):name for name,p in procs.items()}
    rows={}
    for line in data.splitlines():
        fields=line.split()
        if len(fields)>4 and fields[1] in names and fields[3].isnumeric():
            rows[names[fields[1]]]=int(fields[3])
    return rows

def drm_resident(proc):
    """Per Intel DRM client, avoid counting aliases of the same fd twice.

    Some buffers are shared across clients, mapped into PSS or both. Report
    this separately, never add it to system memory.
    """
    clients={}
    for file in Path(f"/proc/{proc.pid}/fdinfo").glob("*"):
        try:
            fields=dict(line.split(":",1) for line in file.read_text().splitlines() if ":" in line)
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
        if fields.get("drm-driver","").strip() not in ("xe","i915"):continue
        client=fields.get("drm-client-id")
        if not client:continue
        sizes=[]
        for key,value in fields.items():
            if not key.startswith("drm-resident-"):continue
            parts=value.split()
            units={"B":1, "bytes":1,"KiB":1024,"MiB":MIB}
            if len(parts)==2 and parts[1] in units and parts[0].isdigit():
                sizes.append(int(parts[0])*units[parts[1]])
        if sizes:clients[client]=sum(sizes)
    return round(sum(clients.values())/MIB,1) if clients else None

def usage(proc):
    mem={}
    for line in Path(f'/proc/{proc.pid}/smaps_rollup').read_text().splitlines():
        name,_,value=line.partition(':')
        if name in ('Pss','Rss','Private_Clean','Private_Dirty','SwapPss'):
            mem[name]=int(value.strip().split()[0])/1024
    cpu=proc.cpu_times()
    return dict(pid=proc.pid,pss=mem['Pss'],rss=mem['Rss'],uss=mem['Private_Clean']+mem['Private_Dirty'],
                swap=mem.get('SwapPss',0),seconds=cpu.user+cpu.system)
def summarize(rows):
    elapsed=rows[-1]['time']-rows[0]['time']
    channels=rows[0]['processes'].keys()
    result={}
    for key in channels:
        vals=[row['processes'][key] for row in rows if key in row['processes']]
        result[key]=dict(pss_mib=round(stats.median(v['pss'] for v in vals),1),
                         peak_pss_mib=round(max(v['pss'] for v in vals),1),
                         peak_rss_mib=round(max(v['rss'] for v in vals),1),
                         cpu_pct=round(100*(vals[-1]['seconds']-vals[0]['seconds'])/elapsed,1))
    totals=[sum(process['pss'] for process in row['processes'].values()) for row in rows]
    def rate(key):
        if key not in rows[0]:return {}
        return {k:round((value-rows[0][key][k])/elapsed,1) for k,value in rows[-1][key].items() if k in rows[0][key]}
    return {'duration':round(elapsed,2),'samples':len(rows),'pss_mib':round(stats.median(totals),1),
            'peak_pss_mib':round(max(totals),1),'pss_delta_mib':round(totals[-1]-totals[0],1),
            'cpu_pct':round(sum(v['cpu_pct'] for v in result.values()),1),'processes':result,
            'published_fps':rate('sequence'),'submitted_fps':rate('screens'),
            'new_media_fps':rate('new_media'),'new_overlay_fps':rate('new_overlay')}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--clips',type=Path,required=True)
    parser.add_argument('--cases',nargs='+',default=['short-hd','short-uhd30','short-uhd','long-uhd','dual'])
    parser.add_argument('--plugins',type=Path,required=True)
    parser.add_argument('--seconds',type=float,default=7)
    parser.add_argument('--launcher',type=Path,help='Launch a packaged operator with its actual graphics and codec settings')
    parser.add_argument('--headless',action='store_true')
    parser.add_argument('--runtime-only',action='store_true')
    parser.add_argument('--audiences',type=int,choices=[0,1,2],default=1)
    parser.add_argument('--stage',action='store_true')
    choice=parser.add_mutually_exclusive_group()
    choice.add_argument('--cpu',action='store_true')
    choice.add_argument('--va',action='store_true',help='Prefer VA-API over NVIDIA when decoding H.264')
    parser.add_argument('--extra-plugins',type=Path)
    parser.add_argument('--stage-fullscreen',action='store_true',help='Assign the stage to a separate virtual monitor')
    parser.add_argument('--drm',action='store_true',help='Record Intel DRM client memory separately from process PSS')
    parser.add_argument('--pmon',action='store_true')
    args=parser.parse_args()
    out=args.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    if args.seconds<1:parser.error("--seconds must be at least 1")
    if args.stage_fullscreen:args.stage=True
    if not args.headless and not os.environ.get('WAYLAND_DISPLAY','').startswith('wayland-studio-test'):
        parser.error('Run with scripts/verify_virtual_displays.py')
    port=getport()
    base=f'http://127.0.0.1:{port}'
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    env=os.environ.copy()
    env['PRESENTER_GST_PLUGIN_PATH']=str(args.plugins.resolve())
    env['GST_PLUGIN_PATH_1_0']=os.pathsep.join(str(p.resolve())for p in (args.plugins,args.extra_plugins)if p)
    env['GST_REGISTRY_1_0']=os.environ.get('STUDIO_BENCH_REGISTRY',str(out/'registry.bin'))
    env['RUST_LOG']='wgpu_core=info,egui_wgpu=info'
    if args.cpu:env['GST_PLUGIN_FEATURE_RANK']='nvh264dec:NONE,nvautogpuh264dec:NONE,vah264dec:NONE,avdec_h264:MAX'
    if args.va:env['GST_PLUGIN_FEATURE_RANK']='nvh264dec:NONE,nvautogpuh264dec:NONE,vah264dec:MAX'
    env['GST_DEBUG']='2,decodebin:4'
    env['GST_DEBUG_NO_COLOR']='1'
    directory=(out/'workspace').resolve()
    directory.mkdir()
    runtime_only=args.runtime_only or args.headless
    if args.launcher and runtime_only:parser.error('--launcher requires the operator')
    executable=args.launcher or (args.bin_dir/('presenter-runtime' if runtime_only else 'presenter'))
    command=[str(executable.absolute()),'--port',str(port)]
    if runtime_only:
        command+=['--state-dir',str(directory/'show-state'),'--instance-id',str(uuid.uuid4()),'--gst-plugin-path',str(args.plugins.resolve())]
        if args.headless:command.append('--headless')
    else:
        command+=['--demo','--data-dir',str(directory),'--language','en','--window-size','1500x880','--no-splash']
    log=(out/'process.log').open('w')
    process=subprocess.Popen(command,start_new_session=True,stdin=subprocess.DEVNULL,stdout=log,stderr=log,env=env)
    operator=None if runtime_only else psutil.Process(process.pid)
    def call(path,data=None):
        payload=None if data is None else json.dumps(data).encode()
        req=urllib.request.Request(base+path,data=payload,headers={'content-type':'application/json'})
        with opener.open(req,timeout=4) as r:
            raw=r.read()
            return json.loads(raw) if raw else None
    def own():
        h=call('/health')
        assert h['service']=='presenter-runtime'
        pid=h['pid']
        assert os.getpgid(pid)==process.pid
        assert any(x.startswith(str(directory)) for x in handle(psutil.Process(pid)))
        return h
    def act(action):
        reply=call('/command',{'request_id':str(uuid.uuid4()),'protocol_version':health['protocol_version'],'command':action})
        assert reply['accepted'],reply
        return reply['state']['revision']
    def workers():
        return [c for c in runtime.children() if decoder_info(c) is not None]
    def sample():
        entries={'show':runtime}
        if operator:entries['operator']=operator
        sequences={}
        for name,proc in decoders.items():
            entries[name]=proc
            frame=published(decoder_info(proc))
            if frame:sequences[name]=frame['sequence']
        displays=call('/displays')['windows']
        return dict(time=time.monotonic(),sequence=sequences,
                    new_media={k:s['media_frames'] for k,s in displays.items() if 'media_frames' in s},
                    new_overlay={k:s['announcement_frames'] for k,s in displays.items() if 'announcement_frames' in s},
                    drm={k:drm_resident(p) for k,p in entries.items()} if args.drm else {},
                    screens={k:s['frames'] for k,s in displays.items()},processes={k:usage(p) for k,p in entries.items()})
    def capture(name,seconds):
        rows=[]
        gpu=[]
        positions=[]
        next_status=0
        next_gpu=time.monotonic()+0.45
        end=time.monotonic()+seconds
        while True:
            rows.append(sample())
            if decoders and rows[-1]['time']>=next_status:
                transport=call('/media/transport')
                if transport.get('error'):
                    raise RuntimeError(transport['error'])
                positions.append((round(rows[-1]['time']-rows[0]['time'],2),
                                  round(transport.get('position_seconds',0),2)))
                next_status=rows[-1]['time']+1
                if seconds>60 and len(positions)%20==0:
                    values=summarize(rows)
                    print(name,positions[-1],values["pss_mib"],values["peak_pss_mib"],values["new_media_fps"],flush=True)
            if rows[-1]['time']>=end:break
            if args.pmon and time.monotonic()>=next_gpu:
                gpu.append(framebuffer(rows[-1]['processes']))
                next_gpu=time.monotonic()+1.5
            time.sleep(.32)
        measures=summarize(rows)
        if positions:
            measures['max_position_seconds']=max(position for t,position in positions)
            measures['wraps']=sum(b[1]<a[1]-1. for a,b in zip(positions,positions[1:]))
            (out/(name+'-position.json')).write_text(json.dumps(positions)+'\n')
        if args.drm:
            vals=[r['drm'] for r in rows if any(v is not None for v in r['drm'].values())]
            measures['intel_drm_median_mib']=round(stats.median(sum(v or 0 for v in row.values()) for row in vals),1) if vals else None
        if gpu:
            measures["pmon"]=gpu
            measures["pmon_median_mb"]=stats.median([sum(g.values()) for g in gpu if len(g)==len(rows[0]["processes"])]) if any(len(g)==len(rows[0]["processes"]) for g in gpu) else None
        (out/(name+'.json')).write_text(json.dumps(rows,indent=1)+'\n')
        results['cases'][name]=measures
        return measures
    def save():
        (out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
    results=dict(arguments=vars(args).copy(),driver=env.get('VK_DRIVER_FILES'),cases={},fingerprints={})
    for name in ("presenter","presenter-runtime","presenter-media-worker"):
        binary=args.bin_dir/name
        if binary.exists():
            with binary.open("rb") as file:results['fingerprints'][name]=hashlib.file_digest(file,"sha256").hexdigest()
    results['arguments']={k:str(v) if isinstance(v,Path) else v for k,v in vars(args).items()}
    try:
        health=wait_for(own,'show startup',24)
        runtime=psutil.Process(health['pid'])
        if operator:
            wait_for(lambda:call('/workspace')['presentations'],'catalog')
            time.sleep(1.8)
        outputs=[]
        if not args.headless and args.audiences:
            monitors=wait_for(lambda:call('/displays')['monitors'],'monitors')
            assert len(monitors)>=args.audiences+int(args.stage_fullscreen),'Not enough virtual displays'
            if os.environ.get("STUDIO_QA_STAGE_HD") == "1":
                monitors = sorted(monitors,key=lambda monitor: -monitor['width'])
                assert [(m['width'],m['height']) for m in monitors]==[(3840,2160),(3840,2160),(1920,1080)], monitors
            for i in range(args.audiences):
                info=monitors[i]
                outputs.append(dict(id=f'audience-{i}',name='Audience',role='audience',width=info['width'],height=info['height'],
                                    enabled=True,target=dict(kind='system',monitor=info['id'],fullscreen=True),layers={}))
            if args.stage:
                stage=monitors[args.audiences] if args.stage_fullscreen else dict(width=1920,height=1080,id=None)
                outputs.append(dict(id='stage',name='Stage',role='stage',width=stage['width'],height=stage['height'],enabled=True,
                                    target=dict(kind='system',monitor=stage['id'],fullscreen=args.stage_fullscreen),layers={}))
            act(dict(type='set_outputs',outputs=outputs))
            def ready():
                windows=call('/displays')['windows']
                return windows if len(windows)==len(outputs) and all(v['frames'] and not v['error'] for v in windows.values()) else None
            results['windows']=wait_for(ready,'native windows',24)
            for output in outputs:
                if output['target']['fullscreen']:
                    def sized():
                        window=call('/displays')['windows'][output['id']]
                        return window if (window['width'],window['height'])==(output['width'],output['height']) else None
                    results['windows'][output['id']]=wait_for(sized,'fullscreen surface',8)
        decoders={}
        time.sleep(1)
        print('idle',capture('idle',2.1),flush=True)
        save()
        for name in args.cases:
            active=[]
            for i,file in enumerate(['long-uhd','short-uhd'] if name=='dual' else [name]):
                clip=(args.clips/(file+'.mp4')).resolve()
                assert clip.is_file(),clip
                asset=dict(path=str(clip),name=clip.name,kind='video',looping=True,muted=True,id=str(uuid.uuid4()))
                if i==0:command=dict(type='set_media',media=asset)
                else:
                    slide=dict(id='ann',name='overlay',group='QA',width=1920,height=1080,background=[0,0,0,0],objects=[],notes='',transition_ms=0,media=asset)
                    command=dict(type='set_overlay',layer='announcements',slides=[slide])
                start=time.monotonic()
                revision=act(command)
                ack=time.monotonic()
                def fresh():
                    current=call('/state')
                    if current.get('last_error'):raise RuntimeError(current['last_error'])
                    return next((child for child in workers() if child.pid not in [d.pid for d in decoders.values()] and published(decoder_info(child))),None)
                decoder=wait_for(fresh,'first complete decoded frame',20)
                complete=time.monotonic()
                decoders[f'worker{i}']=decoder
                active.append(dict(file=file,size=clip.stat().st_size,ack_ms=round((ack-start)*1000,1),
                             first_slot_observed_ms=round((complete-start)*1000,1),decoder=decoder.pid,layout=published(decoder_info(decoder))['layout'],resolution=[published(decoder_info(decoder))[k] for k in ('width','height')]))
                wait_for(lambda:published(decoder_info(decoder))['sequence']>5,'worker progression')
            time.sleep(1.4)
            measures=capture(name,args.seconds)
            measures['starts']=active
            measures['state_error']=call('/state')['last_error']
            measures['gpu_libraries']={role:sorted(set(Path(line.split()[-1]).name for line in
                Path(f'/proc/{proc.pid}/maps').read_text().splitlines() if any(tag in line for tag in ('libnvcuvid','libvulkan_intel','libnvidia-glcore','libgstnvcodec','libgstlibav','libnvidia-vulkan','libgstva.so','iHD_drv_video','libva-drm'))))
                for role,proc in [('show',runtime),*decoders.items()]}
            if args.va:
                assert all(any('iHD_drv_video' in f or 'radeonsi_drv_video' in f for f in measures['gpu_libraries'][role]) for role in decoders), measures['gpu_libraries']
            print(name,measures,flush=True)
            save()
            act(dict(type='clear',layer=None))
            wait_for(lambda:not workers(),'decoder cleanup')
            decoders={}
            time.sleep(.7)
        print('cleared',capture('cleared',2.1),flush=True)
        results['finished']=True
        save()
    finally:
        if operator and process.poll() is None:
            process.terminate()
            process.wait(timeout=8)
        try:
            own()
            call('/shutdown',{})
        except (OSError,ValueError,psutil.NoSuchProcess):
            pass
        if not runtime_only and 'runtime' in locals():
            try:runtime.wait(timeout=10)
            except (psutil.TimeoutExpired,psutil.NoSuchProcess):pass
        if runtime_only and process.poll() is None:
            try:process.wait(timeout=9)
            except subprocess.TimeoutExpired:process.terminate();process.wait(timeout=6)
        log.close()

if __name__=='__main__':
    main()
