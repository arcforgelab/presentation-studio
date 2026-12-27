#!/usr/bin/env python3
"""Stage the public Studio release. Never traverse the operator's library or QA tree."""
import argparse
import datetime
import sys
import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"packaging"))
import catalog
SITE=catalog.SITE
ID="ru.ekkya.Studio"
VERSION=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
PLATFORMS=catalog.PLATFORMS
ASSETS=(
    "releases.css","releases.js","studio.css","studio.js","connect.js","profile.js","download.js","features.css","features.js",
    "forum-operator.webp","forum-audience.webp","forum-stage.webp",
    "daybreak.jpg","tide.jpg","aurora.jpg","logo.svg","wave.webp","inter-latin.woff2","inter-cyrillic.woff2","inter-license.txt",
    "show.webp","bible.webp","style.webp","stage.webp","edit.webp","song.webp",
    "automation.webp","capture.webp","looks.webp","screens.webp","timers.webp",
)
SITE_FILES=(*("assets/"+n for n in ASSETS),"robots.txt","connect/index.html","features/index.html")

def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()


def sign(key,release):
    # The wire format uses the field order of studio_updates::Release and
    # studio_updates::Package, ASCII strings and no JSON whitespace.
    data=json.dumps(release,separators=(',',':'),ensure_ascii=False).encode()
    der=subprocess.check_output(["openssl","pkey","-in",key,"-pubout","-outform","DER"])
    if der[-32:]!=(ROOT/"apps/presenter/assets/release-public.bin").read_bytes():
        raise ValueError("This key is not the Studio release signer")
    with tempfile.TemporaryDirectory() as d:
        source=Path(d)/"release"
        source.write_bytes(data)
        sig=subprocess.check_output(["openssl","pkeyutl","-sign","-inkey",key,"-rawin","-in",source])
    if len(sig)!=64:
        raise ValueError("Expected Ed25519 signature")
    return {"release":release,"signature":base64.b64encode(sig).decode("ascii")}


def render_website(public,existing,version):
    src=ROOT/"website"
    for folder in ("assets","connect","features"):
        (public/folder).mkdir(parents=True)
    values={"VERSION":version}
    current=next(r for r in existing if r["version"]==version)
    sizes={f["file"]:catalog.size(f["bytes"]) for f in current["files"]}
    for platform,name in zip(PLATFORMS,catalog.names(version)):
        values["URL_"+platform.upper()]=SITE+catalog.link(version,name)
        values["SIZE_"+platform.upper()]=sizes[name]
    latest=max((r for r in existing if any(catalog.identity(f["file"])=="Migrator" for f in r["files"])),
               key=lambda r:catalog.semver(r["version"]))
    values["MIGRATOR"]=latest["version"]
    sizes={f["file"]:catalog.size(f["bytes"]) for f in latest["files"]}
    for field,name in zip(("EXE","WIN","MAC"),catalog.names(latest["version"],"Migrator")):
        values["MIGRATOR_"+field]=sizes[name]
    catalog.render(public/"releases",existing,version,latest["version"])
    for name in ("index.html", *SITE_FILES):
        resource=src/name
        if resource.is_symlink() or resource.resolve()!=resource or not resource.is_file() or not resource.stat().st_size:raise ValueError(name)
        if resource.suffix==".html":
            html=resource.read_text()
            for field,value in values.items():
                html=html.replace("{{"+field+"}}",value)
            if "{{" in html or "}}" in html:raise ValueError("Unresolved release fields in "+name)
            (public/name).write_text(html)
        else:
            shutil.copyfile(resource,public/name)


def build(artifacts,output,key,*,record=None,previous=None):
    version=record["version"] if record else VERSION
    existing=catalog.history(previous)
    if any(catalog.semver(item["version"]) >= catalog.semver(version) for item in existing):
        raise ValueError("An existing release cannot be replaced")
    if output.exists():
        raise FileExistsError(output)
    if not key.is_file() or key.is_symlink() or (key.stat().st_mode&0o077):
        raise ValueError("Provide a private, owner-only release key")
    output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        root=Path(temp)/"stage"
        public=root/"current"
        updates=public/"api/v1/updates"
        packages=root/"downloads"/version
        for folder in (updates,packages):
            folder.mkdir(parents=True)
        checksums=[]
        files=[]
        for os,suffix in PLATFORMS.items():
            name=f"Ekkya-Studio-{version}-{suffix}"
            item=artifacts/name
            if item.is_symlink() or not item.is_file() or item.stat().st_size<1_000_000:
                raise ValueError(f"Missing final installer {item.name}")
            with item.open('rb') as f:
                if os=="windows" and f.read(2)!=b"MZ":raise ValueError(name)
                if os=="linux" and f.read(2)!=b"#!":raise ValueError(name)
                if os=="macos":
                    f.seek(-512,2)
                    if f.read(4)!=b"koly":raise ValueError(name)
            shutil.copyfile(item,packages/name)
            checksum=digest(packages/name)
            url=f"{SITE}/api/v1/updates/download/{version}/{name}"
            n=(packages/name).stat().st_size
            files.append(dict(platform=os,file=name,url=url,bytes=n,sha256=checksum))
            checksums.append(f"{checksum}  {name}")
        listed=[{k:item[k] for k in ("file","sha256","bytes")} for item in files]
        more=catalog.names(version,"Migrator")
        if any((artifacts/name).exists() for name in more):
            target=root/"migrator"/version
            target.mkdir(parents=True)
            for name in more:
                listed.append(catalog.info(artifacts/name))
                shutil.copyfile(artifacts/name,target/name)
            (target/"SHA256SUMS.txt").write_text(catalog.sums(listed[-3:]))
        source=f"Ekkya-Studio-{version}-Source.zip"
        if (artifacts/source).exists():
            listed.append(catalog.info(artifacts/source))
            shutil.copyfile(artifacts/source,packages/source)
        if record is None:
            record=dict(version=version,date=datetime.date.today().isoformat(),files=listed,**catalog.notes(version))
        if record["files"]!=listed:
            raise ValueError("Release record does not match the downloaded files")
        existing.append(catalog.validate(record))
        for channel,filename in (("stable","latest.json"),("beta","beta.json")):
            envelope=sign(key,dict(product=ID,version=version,channel=channel,packages=files))
            (updates/filename).write_text(json.dumps(envelope,ensure_ascii=False,indent=2)+"\n")
        (updates/"SHA256SUMS.txt").write_text("\n".join(checksums)+"\n")
        render_website(public, existing, version)
        root.rename(output)
        print(*checksums,sep="\n")

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--key",type=Path,required=True)
    parser.add_argument("--history",type=Path,help="Archived release records exported by the previous publication")
    args=parser.parse_args()
    build(args.artifacts,args.output,args.key,previous=args.history)
