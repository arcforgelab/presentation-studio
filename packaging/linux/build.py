#!/usr/bin/env python3
"""Build a self-contained, checked .run for the current Linux x86_64 bundle."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent


def build(source,output):
    source=source.resolve(strict=True)
    output=output.absolute()
    if output.exists() or output.is_relative_to(source):
        raise FileExistsError(output)
    info=json.loads((source/'bundle-manifest.json').read_text())
    version=info['version']
    if (info.get('target_os')!='linux' or not info.get('media_runtime_included')
            or not re.fullmatch(r'\d+\.\d+\.\d+',version)):
        raise ValueError('Expected a Linux package including media libraries')
    for name in ['bin/presenter','bin/presenter-runtime','bin/presenter-media-worker',
                 'runtime/gst-plugin-scanner','runtime/gstreamer-1.0/libgstplayback.so']:
        with (source/name).open('rb') as stream:
            if stream.read(4)!=b'\x7fELF':raise ValueError(f'Not an ELF file: {name}')
    for item in ('install.sh','launch.sh','share/presentation-studio.png','share/presentation-studio.svg'):
        if not (source/item).is_file():raise FileNotFoundError(item)

    def metadata(file):
        if '__pycache__' in Path(file.name).parts or file.name.endswith(('.pyc', '.pyo')):
            return None
        if not file.isfile() and not file.isdir():
            raise ValueError(f'Unexpected bundle entry: {file.name}')
        file.uid=file.gid=0
        file.uname=file.gname='root'
        file.mtime=0
        return file

    output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent)as work:
        payload=Path(work)/'payload.tar.gz'
        with tarfile.open(payload,'w:gz',compresslevel=6)as archive:
            for f in sorted(source.iterdir()):
                if f.name!='wizard.py':archive.add(f,arcname=f.name,filter=metadata)
            archive.add(HERE/'wizard.py',arcname='wizard.py',filter=metadata)
        prefix=(HERE/'installer-header.sh').read_text()
        with payload.open('rb')as stream:
            digest=hashlib.file_digest(stream,'sha256').hexdigest()
        header=prefix.replace('@VERSION@',version).replace('@SHA256@',digest).replace('@OFFSET@','000000000000').encode()
        offset=f'{len(header)+1:012d}'.encode()
        assert header.count(b'000000000000')==1
        header=header.replace(b'000000000000',offset)
        dest=Path(work)/'ekkya.run'
        with dest.open('xb')as out, payload.open('rb')as src:
            out.write(header)
            shutil.copyfileobj(src,out,1024**2)
        dest.chmod(0o755)
        dest.rename(output)
    return output


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source',required=True,type=Path)
    parser.add_argument('--output',required=True,type=Path)
    args=parser.parse_args()
    print(build(args.source,args.output))
