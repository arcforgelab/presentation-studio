#!/usr/bin/env python3
"""Reopen a locally produced component and check every path and Mach-O slice."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import plistlib
import shutil
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ET


def parse_bom(data):
    def read(fmt, buf, offset=0):
        return struct.unpack_from('>'+fmt,buf,offset)

    magic, version, _, index, length, pos, _=read("8s6I",data)
    assert magic==b'BOMStore' and version==1 and index+length==len(data)
    def block(i):
        address,size=read("II",data,index+4+8*i)
        assert address>0 and size>0 and address+size<=index
        return data[address:address+size]

    n,=read('I',data,pos)
    pos+=4
    variables={}
    for _ in range(n):
        key,count=read("IB",data,pos)
        pos+=5
        variables[data[pos:pos+count]]=key
        pos+=count
    label,_,node,_,count=read('4s4I',block(variables[b'Paths']))
    assert label==b'tree'
    while read('H',block(node))[0]==0:
        node,=read('I',block(node),12)
    names={}
    entries={}
    seen=set()
    while node:
        assert node not in seen
        seen.add(node)
        block_data=block(node)
        leaf,items,node,_=read("HHII",block_data)
        assert leaf==1
        for i in range(items):
            ref,fn=read('II',block_data,12+8*i)
            key,second=read('II',block(ref))
            parent,=read("I",block(fn))
            name=block(fn)[4:].rstrip(b'\0').decode("utf-8")
            path=names[parent]/name if parent else Path(name)
            assert path not in entries and not path.is_absolute() and '..' not in path.parts
            names[key]=path
            kind,_,_,mode,uid,gid,_,size=read("BBHHIIII",block(second))
            entries[path]=(kind,mode,uid,gid,size)
    assert len(entries)==count
    return entries


def check(package,original):
    tool=shutil.which('llvm-otool') or 'otool'
    lipo=shutil.which('llvm-lipo') or 'lipo'
    with tempfile.TemporaryDirectory() as temp:
        work=Path(temp)
        unpacked=work/'unpacked'
        unpacked.mkdir()
        subprocess.run(['bsdtar','-xf',package,'-C',work],check=True)
        subprocess.run(['bsdtar','-xpf',work/'Payload','--no-same-owner','-C',unpacked],check=True)
        info=ET.parse(work/'PackageInfo').getroot()
        assert info.get('install-location')=='/Applications'
        bom=parse_bom((work/'Bom').read_bytes())
        paths={Path('.'), *(p.relative_to(unpacked) for p in unpacked.rglob('*'))}
        assert paths==set(bom), (paths-set(bom),set(bom)-paths)
        assert int(info.find('payload').get('numberOfFiles'))==len(bom)
        if original:
            subprocess.run(['diff','-qr',original,unpacked],check=True)
        for relative,(kind,mode,uid,gid,size) in bom.items():
            path=unpacked/relative
            assert (uid,gid)==(0,80)
            if kind==1:
                assert path.is_file() and path.stat().st_size==size,relative
                assert path.stat().st_mode&0o777==mode&0o777, relative
            else:
                assert kind==2 and path.is_dir()
        root=unpacked/'Ekkya Studio.app/Contents'
        plist=plistlib.loads((root/'Info.plist').read_bytes())
        assert plist['CFBundleIdentifier']=='ru.ekkya.Studio' and plist['CFBundleShortVersionString']==info.get('version')
        rs=plistlib.loads((root/'_CodeSignature/CodeResources').read_bytes())
        manifest=json.loads((root/'Resources/bundle-manifest.json').read_bytes())
        media=root/'Resources/Media'
        verified=0
        for file in list((root/'MacOS').iterdir())+[media/x for x in manifest['runtime_files']]:
            assert os.access(file,os.X_OK),file
            assert sorted(subprocess.check_output([lipo,'-archs',file]).split())==[b'arm64',b'x86_64']
            for arch in ['arm64','x86_64']:
                headers=subprocess.check_output([tool,'-l','-arch',arch,file],text=True)
                assert 'LC_CODE_SIGNATURE' in headers,file
                if file.name=='presenter-media-worker':
                    assert '@executable_path/../Resources/Media/lib' in headers
                deps=subprocess.check_output([tool,'-L','-arch',arch,file],text=True).splitlines()[1:]
                for d in deps:
                    lib=d.split(' (compatibility version')[0].strip()
                    if not lib.startswith(('/usr/lib/','/System/Library/')):
                        assert lib.startswith('@rpath/') and ((media/'lib'/Path(lib).name).exists()or file.name==Path(lib).name),(file,lib)
            verified+=1
        entries=0
        for name,details in rs['files2'].items():
            if 'hash2' in details:
                assert hashlib.sha256((root/name).read_bytes()).digest()==details['hash2'],name
                entries+=1
        print(json.dumps(dict(version=info.get('version'),architecture_pairs=verified,resources_checked=entries,
                         executables=len(list((root/'MacOS').iterdir())),plugins=manifest['plugins'],
                         entries=len(bom),original_matches=bool(original)),indent=2))


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package',type=Path)
    parser.add_argument('--original',type=Path)
    args=parser.parse_args()
    check(args.package,args.original)
