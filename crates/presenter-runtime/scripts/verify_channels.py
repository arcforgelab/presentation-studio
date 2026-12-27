#!/usr/bin/env python3
"""Run independent media with muted sinks, recover the decoder and verify frame identity."""
from pathlib import Path
import argparse
import json
import os
import signal
import subprocess
import time
import urllib.error
import uuid
from verify_media_process import Runtime, fixture, slide

def eventually(fn, message, seconds=14):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        try:
            result=fn()
            if result:
                return result
        except urllib.error.HTTPError as exc:
            if exc.code not in (404,503):
                raise
        time.sleep(0.06)
    raise RuntimeError(message)

def main():
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('--output',required=True,type=Path)
    args.add_argument('--bin-dir',type=Path,default=Path('target/debug'))
    args.add_argument('--plugins',type=Path,default=Path('.local/runtime/gstreamer-1.0'))
    options=args.parse_args()
    out=options.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    root=Path(__file__).resolve().parents[3]
    movie,_=fixture(root)
    wave=out/'test.wav'
    subprocess.run(['ffmpeg','-hide_banner','-loglevel','error','-f','lavfi','-i','sine=frequency=410:sample_rate=48000','-t','8',str(wave)],check=True)
    env=os.environ.copy()
    env["EKKYA_TEST_SILENT"]="1"
    env['GST_PLUGIN_PATH_1_0']=str(options.plugins.resolve())
    env['GST_REGISTRY_1_0']=str(out/'test-registry.bin')
    runtime=Runtime(root,out,out/'state','channel-check-'+str(uuid.uuid4()),env,options.bin_dir.resolve(),options.plugins.resolve())
    metrics={}
    try:
        def state(name):
            return runtime.json('/'+name+'/transport')
        def active(name):
            status=state(name)
            return status['available'] and status['playing'] and status['duration_seconds'] and status
        def transport(name,asset,action,**data):
            return runtime.http('/'+name+'/transport',dict(media_id=asset,action=action,**data),'PUT')[0]
        asset=dict(id='background',kind='video',name='B',path=str(movie),looping=True,muted=True)
        music=dict(id='music',kind='audio',name='A',path=str(wave),looping=True,muted=True)
        announcement=slide('overlay','Announcement')
        announcement['media']=dict(asset,id='overlay-video')
        runtime.apply(dict(type='set_media',media=asset))
        eventually(lambda:active('media'),'background did not open')
        background_pid=runtime.children()[0]
        runtime.apply(dict(type='set_media',media=music))
        eventually(lambda:active('audio'),'audio did not open')
        main=slide('song','Song')
        runtime.apply(dict(type='take',presentation_name='Song',slide=main,next=main))
        runtime.apply(dict(type='set_overlay',layer='announcements',slides=[announcement]))
        eventually(lambda:active('announcements'),'announcement did not open')
        pids=runtime.children()
        assert len(pids)==3 and background_pid in pids,pids
        metrics['channels']={key:state(key)['media_id'] for key in ['audio','media','announcements']}
        assert metrics['channels']==dict(audio='music',media='background',announcements='overlay-video')
        assert eventually(lambda:runtime.http('/preview/announcements')[2][:8]==b'\x89PNG\r\n\x1a\n','announcement has no frame')
        assert transport('media','background','pause')==202
        eventually(lambda:not state('media')['playing'],'pause failed')
        assert active('audio') and active('announcements')
        first=runtime.preview()[1]
        assert transport('media','background','seek',seconds=0.72)==202
        eventually(lambda:abs(state('media')['position_seconds']-0.72)<0.08,'paused seek failed')
        latest=runtime.preview(minimum_sequence=first+1)[1]
        assert not state('media')['playing']
        metrics['paused_seek']=[first,latest]
        try:
            transport('audio','background','play')
            raise AssertionError('cross-channel request accepted')
        except urllib.error.HTTPError as exc:
            assert exc.code==409
        runtime.apply(dict(type='clear',layer='announcements'))
        eventually(lambda:len(runtime.children())==2,'announcement worker not reaped')
        assert active('audio') and state('media')['available']
        assert background_pid in runtime.children()
        os.kill(background_pid,signal.SIGKILL)
        eventually(lambda:state('media')['error'] and not state('media')['available'],'decoder crash not reported')
        held=runtime.preview()[0]
        assert active('audio') and held==runtime.preview()[0]
        assert transport('media','background','play')==202
        eventually(lambda:active('media'),'decoder did not retry')
        assert background_pid not in runtime.children()
        metrics['recovered_after_decoder_crash']=True
        runtime.apply(dict(type='clear_audio'))
        eventually(lambda:len(runtime.children())==1,'audio worker still running')
        assert active('media') and runtime.json('/state')['current']['id']=='song'
        runtime.apply(dict(type='clear_group',layers=['media','slide'],audio=False))
        eventually(lambda:not runtime.children(),'clear did not release decoders')
        assert runtime.json('/state')['current'] is None
        for name in ['audio','media','announcements']:
            assert not state(name)['available']
        metrics['all_reaped']=True
        catalog=runtime.json('/workspace')
        catalog.setdefault('settings',{})['foreground']=['pause_if_audible','keep']
        runtime.http('/workspace',catalog,'PUT')
        runtime.apply(dict(type='set_media',media=music))
        eventually(lambda:active('audio'),'music did not restart')
        # Initial preroll must not flash or play sound for a fraction of a second.
        cued=dict(asset,muted=False,id='paused')
        runtime.apply(dict(type='cue_video',media=cued))
        eventually(lambda:state('media')['available'] and state('media')['duration_seconds'],'video did not preroll')
        runtime.preview()
        time.sleep(.3)
        assert state('media')['position_seconds']<.12 and not state('media')['playing'],state('media')
        assert state('audio')['playing']
        pids=set(runtime.children())
        runtime.apply(dict(type='cue_video',media=cued))
        eventually(lambda:len(runtime.children())==2 and set(runtime.children())!=pids and state('media')['available'] and state('media')['duration_seconds'],'second preroll')
        time.sleep(.22)
        assert state('media')['position_seconds']<.12 and not state('media')['playing']
        transport('media','paused','play')
        eventually(lambda:active('media') and state('media')['has_audio'],'cued movie did not play')
        eventually(lambda:not state('audio')['playing'],'foreground audio did not pause music')
        runtime.apply(dict(type='clear',layer='media'))
        eventually(lambda:active('audio'),'music did not resume')
        runtime.apply(dict(type='set_media',media=asset))
        eventually(lambda:active('media') and state('media')['media_id']=='background','muted background did not start')
        time.sleep(.4)
        assert state('audio')['playing']
        runtime.apply(dict(type='set_media',media=cued))
        eventually(lambda:not state('audio')['playing'],'automatic pause did not start')
        assert transport('audio','music','pause')==202
        time.sleep(.25)
        runtime.apply(dict(type='clear',layer='media'))
        time.sleep(.4)
        assert not state('audio')['playing'],'explicit pause was overridden'
        catalog['settings']['foreground']=['keep','clear']
        runtime.http('/workspace',catalog,'PUT')
        runtime.apply(dict(type='set_overlay',layer='announcements',slides=[announcement]))
        eventually(lambda:runtime.json('/state')['audio'] is None,'announcement did not clear music')
        runtime.apply(dict(type='clear',layer=None))
        eventually(lambda:not runtime.children(),'clear did not release announcement')
        metrics.update(cued_paused=True,selective_pause_and_resume=True,explicit_pause_protected=True,announcement_clear=True)
        pre=dict(asset,id='next-video',muted=False)
        cue=slide('cue','Prepared video')
        cue['media']=pre
        runtime.apply(dict(type='take',presentation_name='Prepare',slide=main,next=cue))
        eventually(lambda:runtime.json('/media/prepared')['media_id']==pre['id'],'missing preroll')
        assert len(runtime.children())==1
        waiting_pid=runtime.children()[0]
        assert not state('media')['available'] and runtime.json('/state')['media'] is None
        runtime.apply(dict(type='take',presentation_name='Prepare',slide=cue,next=None))
        eventually(lambda:active('media') and state('media')['position_seconds']>.1,'promotion failed')
        assert runtime.children()==[waiting_pid]
        assert state('media')['media_id']==pre['id']
        runtime.apply(dict(type='clear',layer=None))
        eventually(lambda:not runtime.children(),'preload not reaped')
        runtime.apply(dict(type='take',presentation_name='Prepare',slide=main,next=cue))
        eventually(lambda:runtime.json('/media/prepared')['media_id']==pre['id'],'repeat preroll')
        runtime.apply(dict(type='take',presentation_name='Other',slide=main,next=None))
        eventually(lambda:not runtime.children(),'skipped clip decoder leaked')
        assert not state('media')['available']
        metrics.update(preload=True,preroll_stays_off_air=True,promoted_without_respawn=True,skipped_video_reaped=True)
        # Verify the fader against decoded samples with a silent sink.
        catalog["settings"]["main_audio"]["fade_ms"]=2500
        runtime.http('/workspace',catalog,'PUT')
        runtime.apply(dict(type="set_media",media=dict(music,id="fade",looping=False,muted=False)))
        def measure(low,high):
            status=state("audio")
            if low<=status["position_seconds"]<=high and status["audio_peak_db"]:
                return max(status["audio_peak_db"])
        rising=eventually(lambda:measure(.35,1.25),"no fade in sound level")
        middle=eventually(lambda:measure(3.4,4.85),"no steady sound level")
        falling=eventually(lambda:measure(7.35,7.87),"no fade out sound level")
        metrics["envelope_db"]=[rising,middle,falling]
        assert rising<middle-4 and falling<middle-4,metrics["envelope_db"]
        runtime.apply(dict(type="clear_audio"))
        runtime.stop()
        (out/'evidence.json').write_text(json.dumps(metrics,indent=2)+'\n')
        print(json.dumps(metrics))
    finally:
        runtime.cleanup()
if __name__=='__main__':
    main()
