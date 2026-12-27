#!/usr/bin/env python3
"""Stage the public Studio release. Never traverse the operator's library or QA tree."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT=Path(__file__).resolve().parents[1]
SITE="https://studio.ekkya.ru"
ID="ru.ekkya.Studio"
VERSION=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
PLATFORMS={"windows":"Windows-x64.exe","macos":"macOS-Universal.dmg","linux":"Linux-x86_64.run"}
ASSETS=(
    "studio.css","studio.js","connect.js","profile.js","download.js","features.css","features.js",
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


def build(artifacts,output,key):
    if output.exists():
        raise FileExistsError(output)
    if not key.is_file() or key.is_symlink() or (key.stat().st_mode&0o077):
        raise ValueError("Provide a private, owner-only release key")
    output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        root=Path(temp)/"stage"
        public=root/"current"
        updates=public/"api/v1/updates"
        packages=root/"downloads"/VERSION
        for folder in (updates,packages,public/"assets",public/"connect",public/"features"):
            folder.mkdir(parents=True)
        src=ROOT/"website"
        values={"VERSION":VERSION, "MIGRATOR":"0.2.20","MIGRATOR_EXE":"27,2 МиБ",
                "MIGRATOR_WIN":"11,5 МиБ","MIGRATOR_MAC":"10,8 МиБ"}
        checksums=[]
        files=[]
        for os,suffix in PLATFORMS.items():
            name=f"Ekkya-Studio-{VERSION}-{suffix}"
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
            url=f"{SITE}/api/v1/updates/download/{VERSION}/{name}"
            n=(packages/name).stat().st_size
            files.append(dict(platform=os,file=name,url=url,bytes=n,sha256=checksum))
            checksums.append(f"{checksum}  {name}")
            values["URL_"+os.upper()]=url
            values["SIZE_"+os.upper()]=f"{n/1048576:.1f} МиБ".replace('.',',')
        for channel,filename in (("stable","latest.json"),("beta","beta.json")):
            envelope=sign(key,dict(product=ID,version=VERSION,channel=channel,packages=files))
            (updates/filename).write_text(json.dumps(envelope,ensure_ascii=False,indent=2)+"\n")
        (updates/"SHA256SUMS.txt").write_text("\n".join(checksums)+"\n")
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
        root.rename(output)
        print(*checksums,sep="\n")

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--key",type=Path,required=True)
    args=parser.parse_args()
    build(args.artifacts,args.output,args.key)
