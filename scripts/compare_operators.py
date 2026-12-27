#!/usr/bin/env python3
"""Controlled Linux GPUI and egui operator comparison on a shared native show.

Use verify_virtual_displays.py and synthetic test media. All children and their
web calls are local and isolated. No production show, credentials or user
content are read. Both operator windows exercise one 640x360 PNG preview.
"""
from pathlib import Path
import argparse
import hashlib
import json
import os
import psutil
import subprocess
import time
import urllib.request
import uuid
from profile_media import decoder_info,getport,published,summarize,usage,wait_for


def digest(file):
    with file.open('rb') as reader:
        return hashlib.file_digest(reader,"sha256").hexdigest()

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir",type=Path,default=Path("target/release"))
    parser.add_argument("--ui-dir",type=Path,default=Path("target/operator-benchmark/release"))
    parser.add_argument("--clips",type=Path,required=True)
    parser.add_argument("--plugins",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--seconds",type=float,default=12.)
    parser.add_argument("--rounds",type=int,default=2)
    parser.add_argument("--hz",type=int,choices=(10,60),default=10)
    parser.add_argument("--cases",nargs="+",default=["idle","short-hd","short-uhd","long-uhd","dual"])
    parser.add_argument("--raw", action="store_true",help="Request uncompressed native preview and skip unchanged frames")
    parser.add_argument("--with-audience",action="store_true")
    options=parser.parse_args()
    if not os.environ.get('WAYLAND_DISPLAY','').startswith('wayland-studio-test'):
        parser.error("use scripts/verify_virtual_displays.py with an isolated session")
    out=options.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    port=getport()
    owner=str(uuid.uuid4())
    base=f"http://127.0.0.1:{port}"
    env=dict(os.environ,BENCH_HZ=str(options.hz),BENCH_PORT=str(port),BENCH_INSTANCE=owner,GST_REGISTRY_1_0=os.environ.get("STUDIO_BENCH_REGISTRY",str(out/"registry.bin")),
        GST_PLUGIN_PATH_1_0=str(options.plugins.resolve()))
    if options.raw:env["BENCH_RAW"]="1"
    else:env.pop("BENCH_RAW",None)
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def http(path,body=None):
        req=urllib.request.Request(base+path,data=None if body is None else json.dumps(body).encode(),headers={"content-type":"application/json"})
        with opener.open(req,timeout=4) as r:
            content=r.read()
            if content:return json.loads(content)
    programs={"show":options.bin_dir/"presenter-runtime","decoder":options.bin_dir/"presenter-media-worker",
              "egui":options.ui_dir/"egui-window","gpui":options.ui_dir/"gpui-window"}
    report=dict(hz=options.hz,preview="RGBA" if options.raw else "PNG",fingerprints={k:digest(v) for k,v in programs.items()},driver=env.get("VK_DRIVER_FILES"),
                stages=[],note="Operator and runtime PSS are separate. CPU 100 percent equals one logical core.")
    def save():
        (out/"comparison.json").write_text(json.dumps(report,indent=2)+'\n')
    command=[str(programs['show']),'--port',str(port),'--instance-id',owner,'--state-dir',str(out/'state'),
            '--gst-plugin-path',str(options.plugins.resolve())]
    if not options.with_audience:command+=['--headless']
    log=(out/"runtime.log").open('w')
    proc=subprocess.Popen(command,env=env,start_new_session=True,stdout=log,stderr=log,stdin=subprocess.DEVNULL)
    runtime=psutil.Process(proc.pid)
    def health():
        r=http('/health')
        assert r['pid']==proc.pid and r['instance_id']==owner
        return r
    def send(command):
        data=dict(protocol_version=version,request_id=str(uuid.uuid4()),command=command)
        response=http('/command',data)
        assert response['accepted'],response
    def workers():
        return [c for c in runtime.children() if decoder_info(c) is not None]
    def video(name,layer):
        file=(options.clips/(name+'.mp4')).resolve()
        asset=dict(kind='video',name=name,id=str(uuid.uuid4()),path=str(file),muted=True,looping=True)
        if layer==0:send(dict(type='set_media',media=asset))
        else:
            slide=dict(id="overlay",name="video",width=1920,height=1080,group="test",background=[0,0,0,0],objects=[],notes="",transition_ms=0,media=asset)
            send(dict(type='set_overlay',layer='announcements',slides=[slide]))
        def ready():
            current=http("/state")
            if current.get("last_error"):
                raise RuntimeError(current["last_error"])
            active=workers()
            return len(active)==layer+1 and all((published(decoder_info(w)) or {}).get('sequence',0)>6 for w in active)
        return wait_for(ready,'video ready',25)

    def profile(system,name,repetition):
        prefix=f"{name}-{repetition}-{system}"
        logfile=out/(prefix+'.log')
        def progress():
            records=[json.loads(line) for line in logfile.read_text().splitlines() if line.startswith('{"') and line.endswith('}')]
            if child.poll() is not None:raise RuntimeError(f"{system} terminated. See {logfile}")
            return records[-1] if records else None
        with logfile.open("w") as log:
            start=time.monotonic()
            ui_env=env.copy()
            ui_env.pop("BENCH_IDLE",None)
            if name=="idle":ui_env["BENCH_IDLE"]="1"
            child=subprocess.Popen([str(programs[system])],env=ui_env,start_new_session=True,stdout=log,stderr=log,stdin=subprocess.DEVNULL)
            operator=psutil.Process(child.pid)
            rows=[]
            try:
                first=wait_for(progress,"first operator render",20)
                startup=round((time.monotonic()-start)*1000.)
                wait_for(lambda:progress()['elapsed']>=2 and (name=='idle' or progress()['uploads']>0),'warm operator preview',16)
                baseline=progress()
                active=workers()
                start=time.monotonic()
                while True:
                    elapsed=time.monotonic()-start
                    seq={f'worker{i}':published(decoder_info(w))['sequence'] for i,w in enumerate(active)}
                    procs={"operator":usage(operator),"show":usage(runtime)}
                    procs.update({f"worker{i}":usage(w)for i,w in enumerate(active)})
                    screens={k:w['frames']for k,w in http('/displays')['windows'].items()} if options.with_audience else {}
                    rows.append(dict(time=elapsed,processes=procs,sequence=seq,screens=screens))
                    if elapsed>=options.seconds:break
                    time.sleep(.35)
                final=progress()
                assert final['elapsed']>baseline['elapsed']
                assert (int(final['width']),int(final['height']))==(1500,880),final
                assert final['cards']==20
                if name!='idle':assert final['uploads']>baseline['uploads'] and len(active)==(2 if name=='dual' else 1)
                stats=summarize(rows)
                stats.update(system=system,case=name,iteration=repetition,startup_observed_ms=startup,
                             operator_delta_pss_mib=round(rows[-1]['processes']['operator']['pss']-rows[0]['processes']['operator']['pss'],1))
                for field in ['frames','requests','uploads','errors']:
                    stats[field+'_per_second']=round((final[field]-baseline[field])/(final['elapsed']-baseline['elapsed']),2)
                gpu=[line.split()[-1] for line in Path(f'/proc/{child.pid}/maps').read_text().splitlines() if any(s in line for s in ('libnvidia-glcore','libvulkan_intel','libvulkan_lvp'))]
                stats['gpu_driver']=sorted(set(Path(p).name for p in gpu))
                (out/(prefix+'.json')).write_text(json.dumps(rows,indent=1)+'\n')
                report['stages'].append(stats)
                save()
                print(prefix,stats['processes']['operator'],stats['frames_per_second'],stats['uploads_per_second'],stats['gpu_driver'],flush=True)
            finally:
                if child.poll() is None:
                    child.terminate()
                    try:child.wait(timeout=5)
                    except subprocess.TimeoutExpired:child.kill();child.wait()
                log.flush()
    try:
        version=wait_for(health,"run isolated show")['protocol_version']
        if options.with_audience:
            monitor=wait_for(lambda:http('/displays')['monitors'],'monitor list')[0]
            send(dict(type="set_outputs",outputs=[dict(id='audience',name="Audience",role="audience",width=monitor["width"],height=monitor["height"],
                  enabled=True,target=dict(kind="system",fullscreen=True,monitor=monitor["id"]),layers={})]))
            report["surface"]=wait_for(lambda:http('/displays')['windows'].get('audience',{}).get('frames') and http('/displays')['windows']['audience'],'opening audience')
        for i,name in enumerate(options.cases):
            if name!='idle':video('long-uhd' if name=='dual' else name,0)
            if name=='dual':video('short-uhd',1)
            for repetition in range(options.rounds):
                order=['egui','gpui'] if (i+repetition)%2==0 else ['gpui','egui']
                for system in order:profile(system,name,repetition)
            send(dict(type='clear',layer=None))
            wait_for(lambda:not workers(),'workers stopped')
        report['finished']=True
    finally:
        if proc.poll() is None:
            try:
                health()
                http('/shutdown',{})
                proc.wait(timeout=9)
            except (OSError,subprocess.TimeoutExpired):
                proc.terminate();proc.wait(timeout=8)
        log.close()
        save()

if __name__=='__main__':
    main()
