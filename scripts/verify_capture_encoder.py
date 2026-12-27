#!/usr/bin/env python3
"""Encode synthetic frames and stereo audio via Ekkya's actual encoder, with no live outputs."""
import argparse
import json
import math
import os
import struct
import subprocess
from pathlib import Path

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--bin-dir',type=Path,default=Path('target/debug'))
    parser.add_argument('--codecs',nargs='+',default=['h264','proxy','lt','standard','hq'])
    parser.add_argument('--fps',type=int,default=30)
    opts=parser.parse_args()
    opts.output.mkdir(exist_ok=False,parents=True)
    folder=opts.output.resolve()
    report={}
    hz=opts.fps
    count=hz*2
    for codec in opts.codecs:
        path=folder/(codec+('.mp4' if codec.startswith('h') else '.mov'))
        spec=dict(id='qa',source='screen',directory=str(folder),codec=codec,width=320,height=180,fps=hz,kbps=1000)
        data=bytearray(json.dumps([{'spec':spec},str(path)]).encode()+b'\n')
        for n in range(count):
            if n in (0,hz):
                data+=b'\x01'+(b'\xe6\x18\x2a\xff' if n==0 else b'\x15\xcc\x37\xff')*(320*180)
            else:
                data+=b'\x02'
            for k in range(n*48000//hz,(n+1)*48000//hz):
                data+=struct.pack('<ff',.5*math.sin(2*math.pi*440*k/48000),0.)
        data+=b'\0'
        run=subprocess.run([opts.bin_dir/'presenter-media-worker','--encode'],input=data,timeout=25,capture_output=True)
        if run.returncode:raise RuntimeError((codec,run.stderr.decode()[-900:]))
        streams=json.loads(subprocess.check_output(['ffprobe','-v','error','-show_streams','-of','json',path]))['streams']
        v=next(s for s in streams if s['codec_type']=='video')
        a=next(s for s in streams if s['codec_type']=='audio')
        assert v['codec_name']==('hevc' if codec=='h265' else 'h264' if codec=='h264' else 'prores')
        assert int(v['nb_frames'])==count and v['avg_frame_rate']==f'{hz}/1' and (v['width'],v['height'])==(320,180)
        assert a['channels']==2 and abs(float(a['duration'])-2)<.08
        pcm=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-map','0:a','-f','f32le','-'])
        peaks=[max(abs(x)for x in ch) for ch in zip(*struct.iter_unpack('<ff',pcm))]
        assert peaks[0]>.3 and peaks[1]<.01,peaks
        pixels=subprocess.check_output(['ffmpeg','-v','error','-i',path,'-vf','scale=1:1','-pix_fmt','rgb24','-f','rawvideo','-'])
        assert pixels[0]>150 and pixels[1]<65 and pixels[-2]>130 and pixels[-3]<90,(pixels[:3],pixels[-3:])
        report[codec]=dict(profile=v['profile'],video=v['codec_name'],fps=v['avg_frame_rate'],frames=int(v['nb_frames']),duration=float(v['duration']),audio=a['codec_name'],peaks=peaks)
        print(codec, report[codec],flush=True)
        (folder/'encoders.json').write_text(json.dumps(report,indent=2)+'\n')
if __name__=='__main__':main()
