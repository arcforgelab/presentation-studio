"""Compile a per-user NSIS installer from a verified 64-bit application tree."""
import argparse
import json
import math
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import subprocess
import struct
import tempfile

HERE=Path(__file__).resolve().parent


def welcome_art(path):
    """Render the Studio sound-wave mark at NSIS's native sidebar size."""
    width,height=164,314
    pixels=bytearray()
    for y in reversed(range(height)):
        for x in range(width):
            glow=math.exp(-((x-80)**2+(y-126)**2)/10500)
            rgb=[17+36*glow,12+28*glow,52+96*glow]
            for i in range(20):
                line=222+24*math.sin(x/37+i*.072)+i*1.6
                brightness=math.exp(-((y-line)/.67)**2)*(.7-i/45)
                rgb=[a+(b-a)*brightness for a,b in zip(rgb,(158+x*.5,120+x*.35,255))]
            dx,dy=max(abs(x-82)-19,0),max(abs(y-114)-19,0)
            if dx*dx+dy*dy<=13*13:
                rgb=[83,72,232]
                for i,h in enumerate((4,13,20,9,15,5)):
                    if (x-62-i*8)**2+max(0,abs(y-114)-h)**2<=5:rgb=[255]*3
            pixels.extend(round(n) for n in reversed(rgb))
    path.write_bytes(struct.pack("<2sIHHIIIIHHIIIIII",b"BM",54+len(pixels),0,0,54,
                                40,width,height,1,24,0,len(pixels),0,0,0,0)+pixels)


def build(source, output):
    source=source.resolve(strict=True)
    output=output.absolute()
    if output.exists() or output.is_relative_to(source):
        raise FileExistsError(output)
    manifest=json.loads((source/"bundle-manifest.json").read_text())
    version=manifest['version']
    if (not re.fullmatch(r'\d+\.\d+\.\d+',version)
            or manifest['target_os']!="windows" or not manifest['media_runtime_included']):
        raise ValueError("An assembled Windows media package is required")
    for name in ("presenter.exe","presenter-runtime.exe","presenter-media-worker.exe",
                 "libexec/gstreamer-1.0/gst-plugin-scanner.exe",
                 "lib/gstreamer-1.0/libgstplayback.dll", "lib/gstreamer-1.0/libgstlibav.dll"):
        with (source/name).open("rb") as f:
            if f.read(2)!=b'MZ':
                raise ValueError(f"Missing Windows binary {name}")
    output.parent.mkdir(parents=True,exist_ok=True)
    files=[]
    dirs=[]
    size=0
    for p in sorted(source.rglob("*")):
        path=str(PureWindowsPath(*p.relative_to(source).parts))
        if p.is_symlink() or re.search(r'[$\n\r":<>|?*]',path):
            raise ValueError(f"Unsafe package path: {path}")
        if p.is_dir():
            dirs.append(path)
        else:
            files.append(path)
            size+=p.stat().st_size
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        # Delete only packaged files. Unrelated files in the app directory
        # and all user documents must remain even after uninstallation.
        uninstall=Path(temp)/'remove.nsh'
        lines=[f'Delete "$INSTDIR\\{path}"' for path in files]
        lines.extend(f'RMDir "$INSTDIR\\{d}"' for d in reversed(dirs))
        uninstall.write_text('\n'.join(lines)+'\n',encoding='utf-8-sig')
        dest=Path(temp)/"EkkyaStudio.exe"
        sidebar=Path(temp)/"studio.bmp"
        welcome_art(sidebar)
        values=dict(VERSION=version,ICON=source/'resources'/'ekkya-studio.ico',
                    SIDEBAR=sidebar,
                    SIZE_KB=(size+1023)//1024,SIZE_MB=(size+1048575)//1048576,
                    MAX_PATH_PREFIX=254-max(len(p.encode('utf-16-le'))//2 for p in files),
                    SOURCE=source,DEST=dest,MANIFEST=uninstall)
        compiler=shutil.which("makensis")
        if not compiler:raise FileNotFoundError("NSIS 3 with Unicode support is required")
        flag="/" if os.name=='nt' else "-"
        subprocess.run([compiler,flag+"INPUTCHARSET","UTF8",flag+"V3",
                        *(f"{flag}D{k}={v}" for k,v in values.items()),HERE/"installer.nsi"],check=True)
        dest.rename(output)
    return output


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    print(build(args.source,args.output))
