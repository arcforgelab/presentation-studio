#!/usr/bin/env python3
"""Run capture in an isolated show. The only audio is a generated sine wave.
A local RTMP receiver is optional and binds to IPv4 loopback only."""
import argparse
import json
from pathlib import Path
import os
import subprocess
import time
import urllib.request
import uuid
import contextlib
import signal
import struct
import statistics
import psutil
from fractions import Fraction
from profile_media import getport,wait_for,usage,drm_resident
def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--bin-dir',type=Path,default=Path('target/debug'))
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--plugins',type=Path,default=Path('.local/runtime/gstreamer-1.0'))
    parser.add_argument('--rtmp',action='store_true')
    parser.add_argument('--fps',type=int,default=30)
    parser.add_argument('--size',type=int,default=640)
    parser.add_argument('--seconds',type=float,default=1.25)
    parser.add_argument('--motion',type=Path,help='Loop a muted test clip instead of the two static colours')
    parser.add_argument('--dissolve',action='store_true',help='Check the separate media dissolve and a fixed foreground')
    parser.add_argument('--remove-source',action='store_true',help='Remove the recorded screen during capture and verify the saved fragment')
    parser.add_argument('--measure',action='store_true',help='Sample process PSS and Intel driver allocations')
    args=parser.parse_args()
    if args.dissolve and (args.motion or args.seconds<1.1):
        parser.error('--dissolve needs two still images and at least 1.1 seconds per colour')
    root=args.output.resolve()
    root.mkdir(exist_ok=False,parents=True)
    env=dict(os.environ,EKKYA_TEST_SILENT='1',GST_PLUGIN_PATH_1_0=str(args.plugins.resolve()),GST_REGISTRY_1_0=os.environ.get('STUDIO_BENCH_REGISTRY',str(root/'registry.bin')))
    if args.rtmp:env.update(GIO_USE_PROXY_RESOLVER='dummy',NO_PROXY='127.0.0.1,localhost',no_proxy='127.0.0.1,localhost')
    origin=str(uuid.uuid4())
    port=getport()
    audio=root/'tone.wav'
    subprocess.run(['ffmpeg','-loglevel','error','-f','lavfi','-i','sine=frequency=442:sample_rate=48000:duration=30','-af','pan=stereo|FL=c0|FR=0*c0',audio],check=True)
    command=[args.bin_dir/'presenter-runtime','--headless','--state-dir',root/'status','--port',str(port),'--instance-id',origin,
        '--gst-plugin-path',args.plugins.resolve()]
    server=subprocess.Popen(command,stdout=subprocess.DEVNULL,stderr=(root/'runtime.log').open('w'),env=env,start_new_session=True)
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def call(path,body=None,method=None):
        payload=json.dumps(body).encode() if body is not None else None
        request=urllib.request.Request(f'http://127.0.0.1:{port}'+path,payload,{'Content-Type':'application/json'},method=method)
        with opener.open(request,timeout=3)as res:
            data=res.read()
            return json.loads(data) if data else None
    def owner():
        info=call('/health')
        assert info['pid']==server.pid and info['instance_id']==origin
        return info
    def act(command):
        result=call('/command',dict(command=command,protocol_version=protocol,request_id=str(uuid.uuid4())))
        assert result['accepted'],result
    def take(rgb):
        if args.dissolve:
            path=root/('source-%d.png'%rgb[0])
            subprocess.run(['ffmpeg','-v','error','-f','lavfi','-i',
                'color=c=0x%02x%02x%02x:s=640x360'%tuple(rgb),'-frames:v','1',path],check=True)
            act(dict(type='set_media',media=dict(id=path.stem,name=path.name,kind='image',
                                                path=str(path),looping=False,muted=True)))
            return
        slide=dict(id=str(uuid.uuid4()),name='cue',width=1920,height=1080,group='capture',background=[*rgb,255],objects=[],notes='',transition_ms=0)
        act(dict(type='take',presentation_name='Numbers',slide=slide,next=None))
    listener=None
    measurements=[]
    def measure():
        if measurements and time.monotonic()-measurements[-1]['t']<.32:return
        show=psutil.Process(server.pid)
        procs=[show,*show.children()]
        observations=[(usage(p),drm_resident(p)) for p in procs]
        measurements.append(dict(t=time.monotonic(),pss=sum(o['pss'] for o,_ in observations),
            drm=sum(d or 0 for _,d in observations),procs=len(procs)))
    def check(path):
        streams=json.loads(subprocess.check_output(['ffprobe','-loglevel','error','-count_packets','-show_streams','-of','json',path]))['streams']
        v=next(s for s in streams if s['codec_type']=='video')
        a=next(s for s in streams if s['codec_type']=='audio')
        assert v['width']==args.size and a['channels']==2 and a['sample_rate']=='48000'
        # The millisecond time base of FLV can make ffmpeg synthesize frames
        # for a constant rate conversion. Count only recorded frames.
        pixels=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-vf','scale=1:1','-fps_mode','passthrough','-f','rawvideo','-pix_fmt','rgb24','-'])
        pcm=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-map','0:a','-f','f32le','-'])
        peaks=[max(abs(x)for x in ch)for ch in zip(*struct.iter_unpack('<ff',pcm))]
        info=dict(path=path.name,video=v['codec_name'],fps=v['avg_frame_rate'],frames=len(pixels)//3,first=list(pixels[:3]),last=list(pixels[-3:]),audio=a['codec_name'],audio_peaks=peaks)
        assert abs(float(Fraction(v['avg_frame_rate']))-args.fps)<.5,info
        info['video_packets']=int(v['nb_read_packets'])
        info['audio_packets']=int(a['nb_read_packets'])
        assert info['frames']==info['video_packets']==status['frames'],info
        # A valid frame count alone can hide a queue that has rewritten
        # timestamps as multiple packets arrived together after a stall.
        for key,stream,hz in [('video',v,args.fps),('audio',a,48000/1024)]:
            packets=subprocess.check_output(['ffprobe','-v','error','-select_streams',str(stream['index']),
                '-show_packets','-show_entries','packet=dts_time','-of','json',path],text=True)
            times=[float(packet['dts_time']) for packet in json.loads(packets)['packets']]
            gaps=[1000*(b-a) for a,b in zip(times,times[1:])]
            info[key+'_gap_ms']=[round(min(gaps),3),round(max(gaps),3)]
            assert min(gaps)>0 and max(abs(g-1000/hz) for g in gaps)<1.1,info
        sums=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-map','0:v','-map','0:a',
                                      '-c','copy','-f','streamhash','-hash','sha256','-'],text=True)
        info['stream_hashes']=[line.split(',')[-1].strip() for line in sums.splitlines() if line and not line.startswith('#')]
        assert len(info['stream_hashes'])==2
        if args.motion:
            # Downsample and compare luma at fixed coordinates. H.264 can make
            # re-encoded copies slightly different even for a stationary frame.
            mini=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-vf','scale=80:45','-fps_mode','passthrough','-pix_fmt','gray','-f','rawvideo','-'])
            size=80*45
            diffs=[sum(abs(x-y) for x,y in zip(mini[k-size:k],mini[k:k+size]))/size for k in range(size,len(mini),size)]
            info.update(changes_above_noise=sum(d>.35 for d in diffs),
                        mean_delta=round(statistics.mean(diffs),2),
                        median_delta=round(statistics.median(diffs),2))
            assert info['changes_above_noise']>len(diffs)*.45, info
        else:
            assert pixels[0]>160 and pixels[1]<65 and pixels[-2]>125 and pixels[-3]<80,info
        if args.dissolve:
            # Red and green must overlap briefly. A cut has no intermediate
            # samples, and a flash to black breaks the lower brightness bound.
            colors=list(struct.iter_unpack('BBB',pixels))
            middle=sum(r>42 and g>50 for r,g,_ in colors)
            info['intermediate_frames']=middle
            assert args.fps*.16<middle<args.fps*.92,info
            assert min(r+g for r,g,_ in colors)>140,info
            patch=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-vf',
                'crop=iw/32:ih/32:iw*0.08:ih*0.12,scale=1:1','-fps_mode','passthrough','-f','rawvideo','-pix_fmt','rgb24','-'])
            assert min(patch)>216 and len(patch)==len(pixels)
        print(info,flush=True)
        assert peaks[1]>.025 and peaks[0]<.015,info
        assert len(pixels)//3>=args.seconds*1.8*args.fps
        return info
    try:
        protocol=wait_for(owner,'capture show',20)['protocol_version']
        out=dict(id='house',role='audience',name='Screen',width=1920,height=1080,enabled=False,target=dict(kind='placeholder'),layers={})
        act(dict(type='set_outputs',outputs=[out]))
        if args.dissolve:
            act(dict(type='set_media_transition',milliseconds=650))
            mark=dict(id='locked',name='Locked foreground',visible=True,rotation=0,
                rect=dict(x=65,y=60,width=255,height=166),
                content=dict(kind='shape',shape='rectangle',fill=[255]*4,stroke=[0]*4,stroke_width=0))
            slide=dict(id='fixed',name='Mark',width=1920,height=1080,group='capture',
                       background=[0]*4,objects=[mark],notes='',transition_ms=0)
            act(dict(type='take',presentation_name='Check',slide=slide,next=None))
            assert call('/state')['media_transition_ms']==650
        if args.motion:
            act(dict(type='set_media',media=dict(id='video',name='Motion',kind='video',path=str(args.motion.resolve(strict=True)),looping=True,muted=True)))
            def ready():
                info=call('/media/transport')
                if info.get('error'):raise RuntimeError(str(info))
                return info['position_seconds']>.45
            wait_for(ready,'moving source',35)
        else:
            take([218,20,38])
        act(dict(type='set_media',media=dict(id='audio',name='Stereo',kind='audio',path=str(audio),looping=False,muted=False)))
        def playing():
            info=call('/audio/transport')
            if info.get('error'):raise RuntimeError(str(info))
            return info['position_seconds']>.3
        wait_for(playing,'audio input',35)
        spec=dict(source='house',directory=str(root),width=args.size,height=args.size*9//16,fps=args.fps,kbps=4500,codec='h264',audio=[[False,True],[False,False]],target='disk')
        request={'spec':spec}
        if args.rtmp:
            local='rtmp://127.0.0.1:'+str(getport())+'/local'
            request.update(address=local,key='fixture')
            spec.update(target='rtmp',local_copy=True)
            listener=subprocess.Popen(['ffmpeg','-v','error','-listen','1','-i',local+'/fixture','-c','copy',root/'received.flv'],stderr=(root/'receiver.log').open('w'),start_new_session=True)
            time.sleep(.45)
        call('/capture/start',request,'PUT')
        def frames(n):
            if args.measure:measure()
            state=call('/capture')
            if state.get('error'):raise RuntimeError(state)
            return state['frames']>=n
        wait_for(lambda:frames(int(args.fps*args.seconds)),'first capture interval',25+args.seconds)
        if not args.motion:take([25,201,67])
        wait_for(lambda:frames(int(args.fps*args.seconds*2)),'second capture interval',25+args.seconds)
        if args.remove_source:
            act(dict(type='set_outputs',outputs=[]))
        else:
            call('/capture/stop',{})
        wait_for(lambda:not call('/capture')['running'],'finalize capture',18)
        status=call('/capture')
        print(status,flush=True)
        expected_error='Recording source removed' if args.remove_source else None
        assert status['error']==expected_error and status['path'] and not list(root.glob('*.part')),status
        assert not call('/displays')['windows']
        info=check(Path(status['path']))
        report={'status':status,'file':info}
        if measurements:
            report['memory']={'samples':measurements,'median_pss_mib':round(statistics.median(m['pss'] for m in measurements),1),
                              'peak_pss_mib':round(max(m['pss'] for m in measurements),1),
                              'intel_drm_mib':round(statistics.median(m['drm'] for m in measurements),1)}
            print({k:v for k,v in report['memory'].items() if k!='samples'},flush=True)
        if listener:
            assert listener.wait(timeout=5)==0
            report['loopback']=check(root/'received.flv')
            for field in ('video_packets','audio_packets','stream_hashes'):
                assert report['loopback'][field]==info[field],field
        (root/'verified.json').write_text(json.dumps(report,indent=2)+'\n')
    finally:
        if server.poll() is None:
            with contextlib.suppress(Exception):owner();call('/shutdown',{})
            try:server.wait(timeout=10)
            except subprocess.TimeoutExpired:os.killpg(server.pid,signal.SIGTERM);server.wait(timeout=4)
        if listener and listener.poll() is None:
            listener.terminate();listener.wait(timeout=6)
if __name__=='__main__':main()
