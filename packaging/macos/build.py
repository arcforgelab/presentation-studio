#!/usr/bin/env python3
"""Create a flat Installer package from an already signed universal Ekkya app.

On macOS use Apple's pkgbuild. On Linux the alternative assembler uses
bomutils, cpio and the standard flat XAR format. No installer scripts run.
"""
from pathlib import Path
import argparse
import gzip
import hashlib
import os
import platform
import plistlib
import shutil
import struct
import subprocess
import tempfile
from xml.etree import ElementTree as ET
import zlib

APP_NAME="Ekkya Studio.app"
PACKAGE_ID="ru.ekkya.Studio.pkg"


def child(parent,name,value,**attrs):
    node=ET.SubElement(parent,name,attrs)
    node.text=str(value)
    return node


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream,'sha1').hexdigest()


def write_xar(items,destination):
    """Use stored heap entries. The cpio payload already carries gzip encoding."""
    root=ET.Element("xar")
    toc=ET.SubElement(root,"toc")
    checksum=ET.SubElement(toc,"checksum",style="sha1")
    child(checksum,"offset",0)
    child(checksum,"size",20)
    offset=20
    for index,src in enumerate(items,1):
        entry=ET.SubElement(toc,"file",id=str(index))
        child(entry,"name",src.name)
        child(entry,"type","file")
        child(entry,"mode","0644")
        child(entry,"uid","0")
        child(entry,"gid","0")
        child(entry,"user","root")
        child(entry,"group","wheel")
        block=ET.SubElement(entry,"data")
        size=src.stat().st_size
        child(block,"length",size)
        child(block,"offset",offset)
        child(block,"size",size)
        ET.SubElement(block,"encoding",style="application/octet-stream")
        value=digest(src)
        child(block,"archived-checksum",value,style="sha1")
        child(block,"extracted-checksum",value,style="sha1")
        offset+=size
    xml=ET.tostring(root,encoding="utf-8",xml_declaration=True)
    compressed=zlib.compress(xml,9)
    with destination.open("xb") as file:
        file.write(struct.pack(">4sHHQQI",b"xar!",28,1,len(compressed),len(xml),1))
        file.write(compressed)
        file.write(hashlib.sha1(compressed).digest())
        for source in items:
            with source.open('rb') as stream:shutil.copyfileobj(stream,file,1024*1024)


def component(root,info,staging,destination):
    paths=[Path("."),*(p.relative_to(root) for p in sorted(root.rglob('*')))]
    if any((root/p).is_symlink() or '\n' in str(p) for p in paths):
        raise ValueError("Only regular files and directories are accepted")
    app_id=info["CFBundleIdentifier"]
    version=info["CFBundleVersion"]
    package=ET.Element("pkg-info",{
        "format-version":"2","identifier":PACKAGE_ID,"version":version,
        "install-location":"/Applications","auth":"root","relocatable":"false",
        "overwrite-permissions":"true","postinstall-action":"none",
        "minimumSystemVersion":info['LSMinimumSystemVersion']})
    size=sum((root/p).stat().st_size for p in paths if (root/p).is_file())
    ET.SubElement(package,"payload",numberOfFiles=str(len(paths)),installKBytes=str((size+1023)//1024))
    details={"id":app_id,"path":"./"+APP_NAME,"CFBundleIdentifier":app_id,
             "CFBundleShortVersionString":info["CFBundleShortVersionString"],
             "CFBundleVersion":version}
    ET.SubElement(ET.SubElement(package,"bundle-version"),"bundle",details)
    ET.SubElement(ET.SubElement(package,"upgrade-bundle"),"bundle",id=app_id)
    for tag in ("update-bundle","atomic-update-bundle","strict-identifier","relocate"):
        ET.SubElement(package,tag)
    metadata=staging/"PackageInfo"
    metadata.write_bytes(ET.tostring(package,encoding="utf-8",xml_declaration=True))
    bom=staging/"Bom"
    subprocess.run(["mkbom","-u","0","-g","80",root,bom],check=True)
    payload=staging/"Payload"
    filelist=staging/"paths"
    filelist.write_bytes(b".\0"+b"".join(b"./"+os.fsencode(p)+b"\0" for p in paths[1:]))
    with payload.open("xb") as file, filelist.open('rb') as paths_input:
        generator=subprocess.Popen(["cpio","-o","-0","--quiet","--format=odc","--owner=0:80",
                                    "--reproducible"],cwd=root,stdin=paths_input,stdout=subprocess.PIPE)
        with gzip.GzipFile(fileobj=file,mode='wb',mtime=0,compresslevel=6) as compressed:
            shutil.copyfileobj(generator.stdout,compressed,1024*1024)
        if generator.wait()!=0:raise RuntimeError("Cannot assemble the payload")
    write_xar([metadata,bom,payload], destination)


def build(source,output):
    output=output.absolute()
    application=source.resolve(strict=True)/APP_NAME
    with (application/"Contents/Info.plist").open("rb")as stream:
        info=plistlib.load(stream)
    if info.get("CFBundleIdentifier")!="ru.ekkya.Studio":
        raise ValueError("Unexpected application identifier")
    if not (application/"Contents/_CodeSignature/CodeResources").is_file():
        raise FileNotFoundError("Sign the application first")
    for file in ("MacOS/presenter","MacOS/presenter-runtime","MacOS/presenter-media-worker",
                 "Resources/Ekkya.icns","Resources/Media/libexec/gstreamer-1.0/gst-plugin-scanner",
                 "Resources/Media/lib/gstreamer-1.0/libgstlibav.dylib"):
        if not (application/"Contents"/file).is_file():raise FileNotFoundError(file)
    if output.exists() or output.is_relative_to(application):
        raise FileExistsError(output)
    output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent)as folder:
        work=Path(folder)
        root=work/"root"
        root.mkdir()
        shutil.copytree(application,root/APP_NAME)
        dest=work/"Ekkya.pkg"
        if platform.system()=="Darwin":
            subprocess.run(["pkgbuild","--root",root,"--install-location","/Applications",
                            "--version",info['CFBundleVersion'],"--identifier",PACKAGE_ID,
                            "--ownership","recommended",dest],check=True)
        else:
            component(root,info,work,dest)
        dest.rename(output)
    return output


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    opts=parser.parse_args()
    print(build(opts.source,opts.output))
