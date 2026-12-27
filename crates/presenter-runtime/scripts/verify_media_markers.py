#!/usr/bin/env python3
"""Synthetic headless check for marker playback, run from the repository root."""
import argparse
import os
import tempfile
import time
import uuid
from pathlib import Path
from verify_media_process import Runtime, command, slide
from verify_media_transport import wait_for, control, asset


def marker(ms, **action):
    return dict(id=str(ms), name=str(ms), source_ms=ms, color=[0,1,2,255], actions=[action])
def message(ms, text):
    return marker(ms, kind='message', text=text)
def run(root, directory, bin_dir, plugins):
    wav, clip = directory/'tone.wav', directory/'test.mp4'
    command('ffmpeg','-v','error','-f','lavfi','-i','sine=frequency=440:sample_rate=48000','-t','3',str(wav))
    command('ffmpeg','-v','error','-f','lavfi','-i','testsrc2=size=320x240:rate=30','-i',str(wav),'-t','3','-c:v','libx264','-pix_fmt','yuv420p','-c:a','aac',str(clip))
    env=dict(os.environ,EKKYA_TEST_SILENT="1",GST_PLUGIN_PATH_1_0=str(plugins),GST_REGISTRY_1_0=str(directory/'registry.bin'))
    show=Runtime(root,directory,directory/'state','marker-'+uuid.uuid4().hex,env,bin_dir,plugins)
    def live():
        return show.json('/state')
    def status():
        return show.json('/media/transport')
    def send(action,**kwargs):
        control(show, '/media/transport', 'test', action, **kwargs)
    def expect(value):
        return wait_for(live, lambda s: s['message']==value)
    try:
        print('Synthetic temporary runtime on', show.url)
        video=dict(asset(clip,'test'),presentation=dict(in_ms=500,out_ms=2500,rate_percent=200),markers=[
            message(250,'outside'),message(500,'start'),marker(700,kind='clear',layer='slide'),
            message(1500,'dest'),message(2250,'finish'),message(2500,'outside-end')])
        show.apply(dict(type='take', presentation_name='synthetic',slide=slide('s','s'),next=None))
        show.apply(dict(type='cue_video',media=video))
        wait_for(status,lambda s:s['available'] and not s['playing'])
        assert live()['message']==''
        send('seek',seconds=.5)
        paused=expect('dest')
        assert paused['current'] is not None
        time.sleep(.45)
        assert live()['revision']==paused['revision']
        send('seek',seconds=.15)
        wait_for(status,lambda s:abs(s['position_seconds']-.15)<.01)
        assert live()['revision']==paused['revision']
        send('play')
        wait_for(status,lambda s:s['ended'])
        held=expect('finish')
        assert held['current'] is not None
        assert held['revision']==paused['revision']+2, (paused['revision'],held['revision'])
        print('Paused precise seek on trimmed 2x clip, no intermediate actions, repeat after reverse seek and exclusive out point passed')
        send('play')
        expect('start')
        wait_for(live, lambda state:state['current'] is None)
        print('Replay from EOS and crossing the previously skipped clear-slide marker passed')
        show.apply(dict(type='clear',layer=None))
        video.update(looping=True, markers=[message(500,'start'),message(2350,'finish')])
        show.apply(dict(type='set_media',media=video))
        first=expect('start')
        expect('finish')
        second=expect('start')
        assert second['revision']==first['revision']+2
        print('Auto-loop tail and next head each fired once')
        show.apply(dict(type='clear',layer=None))
        a=dict(asset(clip,'a'), markers=[marker(100,kind='media',id='b')])
        b=dict(asset(wav,'b'), markers=[marker(100,kind='macro',id='back')])
        ws=show.json('/workspace')
        ws['media']=[a,b]
        show.http('/workspace',ws,'PUT')
        show.http('/automation',dict(macros=[dict(id='back',name='back',commands=[dict(type='set_media',media=a)])],timelines=[],schedules=[]),'PUT')
        show.apply(dict(type='set_media',media=a))
        wait_for(live,lambda state:state['audio'] is not None)
        refused=wait_for(live,lambda state:'recursive' in (state['last_error'] or ''))
        time.sleep(.3)
        assert live()['revision']==refused['revision']
        print('Video marker started a separate audio channel. Macro back-edge stopped before replay')
        show.apply(dict(type='clear',layer=None))
        short=dict(asset(wav,'short'),presentation=dict(out_ms=900,end='clear'),markers=[message(890,'last')])
        show.apply(dict(type='set_media',media=short))
        expect('last')
        wait_for(live,lambda state:state['audio'] is None)
        assert live()['message']=='last'
        print('Final 10ms audio marker delivered before auto-clear')
        show.stop()
    except Exception:
        print('Diagnostics', status(), live().get('message'), live().get('last_error'))
        raise
    finally:
        show.cleanup()


if __name__ == '__main__':
    root = Path(__file__).resolve().parents[3]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir",type=Path,default=root / "target/debug")
    parser.add_argument("--plugins",type=Path,default=root / ".local/runtime/gstreamer-1.0")
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='marker-runtime-') as tmp:
        run(root,Path(tmp),args.bin_dir.resolve(),args.plugins.resolve())
