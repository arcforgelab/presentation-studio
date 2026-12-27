#!/usr/bin/env python3
"""Exercise actual Audience and Stage surfaces in a dedicated graphical test session.

Pass --virtual-session only in an isolated session with its own two virtual
displays. The test never uses a default port, the operator's real files or its
active show. It saves GPU readbacks, not screenshots of the desktop.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import time
import urllib.request
import uuid
from PIL import Image, ImageStat
from verify_output_fixture import verify_split_views


def eventually(fn, description, timeout=25):
    until = time.monotonic() + timeout
    last = None
    while time.monotonic() < until:
        try:
            last = fn()
            if last:
                return last
        except (OSError, ValueError) as error:
            last = str(error)
        time.sleep(0.075)
    raise RuntimeError(f'Timeout: {description} ({last!r})')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, default=Path('target/debug'))
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--virtual-session', action='store_true')
    parser.add_argument('--video',action='store_true',help='Also verify decoded YUV pixels and live window isolation')
    parser.add_argument('--plugins',type=Path,default=Path('.local/runtime/gstreamer-1.0'))
    args = parser.parse_args()
    if not args.virtual_session or not os.getenv('WAYLAND_DISPLAY', '').startswith('wayland-studio-test'):
        parser.error('Use a dedicated wayland-studio-test compositor, never the live workstation')
    directory = args.output.resolve()
    directory.mkdir(parents=True, exist_ok=False)
    binary = (args.bin_dir / 'presenter-runtime').resolve(strict=True)
    frames = directory/'captures'
    with socket.socket() as listener:
        listener.bind(('127.0.0.1', 0))
        port = listener.getsockname()[1]
    base = f'http://127.0.0.1:{port}'
    instance = str(uuid.uuid4())
    env = dict(os.environ, EKKYA_TEST_SILENT='1')
    if args.video:
        env['GST_PLUGIN_PATH_1_0']=os.pathsep.join(filter(None,[str(args.plugins.resolve()),env.get('GST_PLUGIN_PATH_1_0')]))
        env['GST_REGISTRY_1_0']=env.get('STUDIO_BENCH_REGISTRY',str(directory/'registry.bin'))
    proc = subprocess.Popen([str(binary), '--port', str(port), '--instance-id', instance,
                             '--state-dir', str(directory/'show'), '--capture-dir', str(frames)],
                            start_new_session=True, stdout=subprocess.DEVNULL,env=env,
                            stderr=(directory/'runtime.log').open('w'))
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def request(path, payload=None, method=None):
        if proc.poll() is not None:
            raise RuntimeError(f'Show process exited with {proc.returncode}. See {directory / "runtime.log"}')
        body = None if payload is None else json.dumps(payload).encode()
        with opener.open(urllib.request.Request(base+path, data=body, headers={'Content-Type': 'application/json'},method=method),timeout=3) as res:
            data=res.read()
            return json.loads(data) if data else None

    def owner():
        info = request('/health')
        assert info['pid']==proc.pid and info['instance_id']==instance
        return info

    def act(command):
        request_id=str(uuid.uuid4())
        reply=request('/command',dict(request_id=request_id, protocol_version=protocol,command=command))
        assert reply['accepted'],reply
        return reply['state']['revision']

    def wait_for_windows(revision,count):
        def check():
            status=request('/displays')['windows']
            if len(status)==count and all(w['frames'] and w['revision']>=revision and w['error'] is None for w in status.values()):
                return {'revision':revision,'windows':status}
        return eventually(check, f'{count} painted windows for revision {revision}')

    results={'binary':str(binary),'sha256':hashlib.sha256(binary.read_bytes()).hexdigest()}
    try:
        protocol=eventually(owner,'own process')['protocol_version']
        monitors=eventually(lambda: request('/displays')['monitors'],'monitor inventory')
        results['monitors']=monitors
        assert len(monitors)>=2,monitors
        outputs=[dict(id=f'test-{role}',name=role,role=role,width=1920,height=1080,enabled=True,
                      target=dict(kind='system', monitor=monitors[i]['id'],fullscreen=True),layers={})
                 for i,role in enumerate(['audience','stage'])]
        slide=dict(id='test-slide',name='Solid red',group='Test',width=1920,height=1080,
                   background=[180,24,45,255],objects=[],notes='',transition_ms=0)
        act(dict(type='take',presentation_name='Test',slide=slide,next=None))
        rev=act(dict(type='set_outputs',outputs=outputs))
        results['initial']=wait_for_windows(rev,2)
        def matched():
            windows=request('/displays')['windows']
            return windows if all(windows[o['id']]['monitor']==o['target']['monitor'] for o in outputs) else None
        results['matched']=eventually(matched,'fullscreen windows on two assigned displays')
        def captures():
            files=list(frames.glob(f'output-*-{rev}.png'))
            if len(files)!=2:return None
            evidence={}
            for path in files:
                with Image.open(path) as im:
                    rgb=im.convert('RGB')
                    evidence[path.name]={'size':im.size,'mean':ImageStat.Stat(rgb).mean,'extrema':rgb.getextrema()}
            return evidence
        results['readbacks']=eventually(captures,'two real GPU readbacks')
        red=[r for r in results['readbacks'].values() if r['mean'][0]>145 and r['mean'][1]<45 and r['mean'][2]<70]
        assert len(red)==1,results['readbacks']
        assert any(r['extrema'][1][1]-r['extrema'][1][0]>80 for r in results['readbacks'].values())
        # The initial red surface identifies the Audience viewport and lets
        # us inspect the actual final pixels after the calibration pass.
        prefix=next(key.rsplit('-',1)[0] for key,value in results['readbacks'].items() if value in red)
        def audience_pixels(revision):
            image=frames/f'{prefix}-{revision}.png'
            def read():
                with Image.open(image) as src:
                    return src.convert('RGB')
            return eventually(read, 'readback of corrected Audience output')
        # Open two genuine additional native surfaces. Their source, title,
        # content and lifetime are distinct. No monitor is reconfigured.
        def copies():
            return [request('/windowed-outputs',{'source':o['id']},'PUT')['id'] for o in outputs]
        a,b=copies()
        assert a!=b and a not in {o['id'] for o in outputs}
        result=wait_for_windows(rev,4)
        assert result['windows'][a]['source']==outputs[0]['id']
        assert result['windows'][b]['source']==outputs[1]['id']
        assert request('/state')['revision']==rev
        def mirror_pixels():
            evidence={}
            for path in frames.glob(f'output-*-{rev}.png'):
                if path.name in results['readbacks']:continue
                with Image.open(path) as im:
                    rgb=im.convert('RGB')
                    evidence[path.name]={'size':im.size,'mean':ImageStat.Stat(rgb).mean,'extrema':rgb.getextrema()}
            return evidence if len(evidence)==2 else None
        mirrored=eventually(mirror_pixels,'windowed audience and stage pixels')
        assert len([item for item in mirrored.values()if item['mean'][0]>140 and item['mean'][1]<50])==1,mirrored
        assert any(item['extrema'][1][1]>120 for item in mirrored.values())
        results['windowed']={'open':result,'pixels':mirrored}
        assert all(record['size']==(1000,563) for record in mirrored.values()),mirrored
        mirror_prefix=next(key.rsplit('-',1)[0] for key,item in mirrored.items() if item['mean'][0]>140 and item['mean'][1]<50)
        stage_prefix=next(key.rsplit('-',1)[0] for key,item in mirrored.items() if item['mean'][1]>=50 or item['mean'][0]<=140)
        results['stage_example']=verify_split_views(act,wait_for_windows,frames,mirror_prefix,stage_prefix,outputs[0]['id'])
        act(dict(type='remove_timer',id='segment'))
        rev=act(dict(type='take',presentation_name='Test',slide=slide,next=None))
        wait_for_windows(rev,4)
        if args.video:
            def sample(prefix,revision):
                def read():
                    with Image.open(frames/f'{prefix}-{revision}.png') as im:
                        rgb=im.convert('RGB')
                        return [rgb.getpixel((im.width*i//4,im.height//2)) for i in (1,3)]
                return eventually(read,'new GPU pixels')
            results['motion']=[]
            act(dict(type='clear',layer='slide'))
            for width,height,left_color,right_color in [(1920,1080,'red','blue'),(854,480,'lime','red')]:
                # A moving white bar above a two-colour test card. The second
                # size exercises padding of both luma and subsampled chroma.
                path=directory/f'{width}.mp4'
                graph=(f'color={left_color}:s={width}x{height}:r=60,drawbox=x=iw/2:y=0:w=iw/2:h=ih:color={right_color}:t=fill[bg];'
                       'color=white:s=40x30:r=60[bar];[bg][bar]overlay=x=mod(t*140\\,W):y=0')
                subprocess.run(['ffmpeg','-v','error','-f','lavfi','-i',graph,'-an','-t','3','-c:v','libx264','-preset','veryfast','-threads','2','-pix_fmt','yuv420p',path],check=True)
                rev=act(dict(type='set_media',media=dict(id=str(width),name=path.name,kind='video',muted=True,looping=True,path=str(path))))
                start=wait_for_windows(rev,4)['windows']
                def moving():
                    ws=request('/displays')['windows']
                    return ws if all(ws[k]['media_frames']>start[k]['media_frames']+12 for k in ('test-audience',a)) else None
                progress=eventually(moving,'two windows with live video',40)
                assert all(progress[k]['media_frames']==0 for k in ('test-stage',b))
                rev=act(dict(type='set_message',text=''))
                wait_for_windows(rev,4)
                colors={'red':(255,0,0),'lime':(0,255,0),'blue':(0,0,255)}
                expected=[colors[left_color],colors[right_color]]
                for key in [prefix,mirror_prefix]:
                    pixels=sample(key,rev)
                    assert max(abs(x-y) for p,q in zip(pixels,expected) for x,y in zip(p,q))<32,(width,key,pixels,expected)
                stage_pixels=sample(stage_prefix,rev)
                assert stage_pixels!=pixels
                results['motion'].append(dict(size=[width,height],revision=rev,expected=expected,window=pixels,stage=stage_pixels,progress=progress))
            rev=act(dict(type='screen_test',test=dict(shown=True,target='test-audience',pattern='white')))
            assert min(sample(mirror_prefix,rev)[0])>230
            assert min(sample(stage_prefix,rev)[0])<220
            rev=act(dict(type='screen_test',test=dict(shown=False)))
            assert sample(mirror_prefix,rev)[0][1]>220
            act(dict(type='clear',layer='media'))
            rev=act(dict(type='take',presentation_name='Test',slide=slide,next=None))
            wait_for_windows(rev,4)
        request('/windowed-outputs',{'close':a},'PUT')
        remain=wait_for_windows(rev,3)
        assert a not in remain['windows'] and b in remain['windows']
        results['windowed']['after_closing_audience']=remain
        rev=act(dict(type='set_stage_only',enabled=True))
        wait_for_windows(rev,3)
        assert max(audience_pixels(rev).getpixel((200,200)))<12
        assert request('/state')['current']['id']=='test-slide'
        rev=act(dict(type='set_stage_only',enabled=False))
        assert audience_pixels(rev).getpixel((200,200))[0]>150
        request('/windowed-outputs',{'close':b},'PUT')
        wait_for_windows(rev,2)
        results['windowed']['closed_both']=True
        outputs[0]['calibration']=dict(rgb=[-50.0,0,0],pin=True,offsets=[[-180,0],[0,0],[-180,0],[0,0]],delay_frames=2)
        rev=act(dict(type='set_outputs',outputs=outputs))
        wait_for_windows(rev,2)
        corrected=audience_pixels(rev)
        left=corrected.getpixel((25,420))
        mid=corrected.getpixel((960,540))
        assert max(left)<8 and abs(mid[0]-90)<6 and abs(mid[1]-24)<5,(left,mid)
        results['gpu_calibration']={'left':left,'middle':mid,'delay_frames':2}
        outputs[0]['calibration']={}
        rev=act(dict(type='set_outputs',outputs=outputs))
        assert audience_pixels(rev).getpixel((25,420))[0]>150
        # A logical screen may occupy a quadrant of a device, two devices or
        # a fill/key pair. Check final pixels, not just serialized settings.
        def routed(revision, count):
            wait_for_windows(revision,count)
            def done():
                paths=list(frames.glob(f'output-*-{revision}.png'))
                if len(paths)!=count:
                    return None
                return {path.name.rsplit('-',1)[0]:Image.open(path).convert('RGB') for path in paths}
            return eventually(done,"read back all assigned devices",12)

        def setup(primary, count=2):
            revision=act(dict(type="set_outputs",outputs=[primary]))
            actual=routed(revision,count)
            assert prefix in actual, list(actual)
            return actual[prefix],next((v for k,v in actual.items() if k!=prefix),None)
        def pixel(image,x=.5,y=.5):
            return image.getpixel((round(image.width*x),round(image.height*y)))
        primary=outputs[0].copy()
        primary["calibration"]={"target":[960,540,960,540]}
        im,_=setup(primary,1)
        samples=[pixel(im,x,y) for y in (.25,.75) for x in (.25,.75)]
        assert max(max(p) for p in samples[:-1])<10 and samples[3][0]>160,samples
        results["quadrants"]=samples
        second={"target":outputs[1]["target"],"name":"second","size":[1920,1080]}
        primary["calibration"]={"mode":"mirror"}
        primary["routing"]={"rows":1,"columns":2,"extra":[{"fill":second}]}
        first,other=setup(primary)
        assert pixel(first)==pixel(other) and pixel(first)[0]>160
        results["mirror"]=[pixel(first),pixel(other)]
        # The same two halves must be visible on different physical devices.
        two=dict(slide,id="two-panels",width=3840,objects=[
            dict(id="green",name="Right",visible=True,rotation=0,
                 rect=dict(x=1920,y=0,width=1920,height=1080),
                 content=dict(kind="shape",shape="rectangle",fill=[21,201,60,255],stroke=[0]*4,stroke_width=0))])
        act(dict(type='take',presentation_name='Two panels',slide=two,next=None))
        primary["calibration"]={"mode":"grouped"}
        first,other=setup(primary)
        assert pixel(first)[0]>160 and pixel(other)[1]>180,(pixel(first),pixel(other))
        results["grouped"]=[pixel(first),pixel(other)]
        # A 400 px overlap darkens the interior edges only, not the exterior.
        act(dict(type='take',presentation_name='Blend',slide=dict(two,id="line",objects=[],width=3440),next=None))
        primary["calibration"]={"mode":"edge_blend"}
        primary["routing"]["edges"]=[{"width":400}]
        first,other=setup(primary)
        values=[pixel(first,.04)[0],pixel(first,.96)[0],pixel(other,.04)[0],pixel(other,.96)[0]]
        assert values[0]>160 and values[1]<55 and values[2]<55 and values[3]>160,values
        results["blend"]=values
        alpha=dict(slide,id="alpha",background=[180,24,45,128])
        act(dict(type="take",presentation_name="Alpha",slide=alpha,next=None))
        primary["calibration"]={"alpha":"straight"}
        primary["routing"]={"key":second}
        first,other=setup(primary)
        straight=pixel(first)
        matte=pixel(other)
        assert max(matte)-min(matte)<=2 and 110<=matte[1]<=145,(straight,matte)
        primary["calibration"]={"alpha":"premultiplied"}
        first,other=setup(primary)
        assert pixel(first)[0]<straight[0]*.7 and pixel(other)==matte,(straight,pixel(first),matte,pixel(other))
        results["fill_key"]={"straight":straight,"premultiplied":pixel(first),"key":matte}
        act(dict(type="take",presentation_name="Test",slide=slide,next=None))
        rev=act(dict(type="set_outputs",outputs=outputs))
        wait_for_windows(rev,2)
        outputs[0]['enabled']=False
        rev=act(dict(type='set_outputs',outputs=outputs))
        results['stage_only']=wait_for_windows(rev,1)
        assert 'test-stage' in results['stage_only']['windows']
        outputs[1]['enabled']=False
        rev=act(dict(type='set_outputs',outputs=outputs))
        results['all_closed']=wait_for_windows(rev,0)
        a,b=copies()
        view=wait_for_windows(rev,2)
        assert set(view['windows'])=={a,b}
        assert all(not o['enabled'] for o in request('/state')['outputs'])
        assert all(w['source'] in {'test-stage','test-audience'} for w in view['windows'].values())
        results['independent_offline_windows']=view
        request('/windowed-outputs',{'close':b},'PUT')
        assert set(wait_for_windows(rev,1)['windows'])=={a}
        request('/windowed-outputs',{'close':a},'PUT')
        wait_for_windows(rev,0)
        results['windowed']['works_with_both_outputs_off']=True
        time.sleep(.5)
        assert owner()['pid']==proc.pid
        for o in outputs:o['enabled']=True
        rev=act(dict(type='set_outputs',outputs=outputs))
        results['reopened']=wait_for_windows(rev,2)
        missing='unplugged-output'
        outputs[0]['target']['monitor']=missing
        rev=act(dict(type='set_outputs',outputs=outputs))
        def absent():
            status=request('/displays')['windows']
            if status.get('test-audience',{}).get('error') and status.get('test-stage',{}).get('revision',-1)>=rev:
                return status
        results['unplugged_target']=eventually(absent,'missing display isolated')
        assert results['unplugged_target']['test-audience']['frames']==0
        outputs[0]['target']=dict(kind='system',monitor=None,fullscreen=False)
        rev=act(dict(type='set_outputs',outputs=outputs))
        results['recovered_window']=wait_for_windows(rev,2)
        results['status']='passed'
    finally:
        if proc.poll() is None:
            try:
                owner()
                request('/shutdown',{})
                proc.wait(timeout=8)
            except (OSError,subprocess.TimeoutExpired):
                if proc.poll() is None:
                    proc.terminate()
                    proc.wait(timeout=5)
        results['exit_code']=proc.returncode
        (directory/'evidence.json').write_text(json.dumps(results,indent=2)+'\n')
    assert proc.returncode==0
    print('PASS: two bound outputs, GPU readback, all closed/reopened, missing monitor and windowed recovery')


if __name__=='__main__':
    main()
