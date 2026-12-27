"""Assemble exactly the tested files and the audited source ZIP for a GitHub release."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import zipfile
import catalog

ROOT = catalog.ROOT


# These files were issued by the signing workstation before the switch to Actions.
# Do not silently replace their bytes with a second build of the same version.
ISSUED = {"0.2.21": "c4be641b1ca61dd404166de71306b4c1bb89b731618e2a1ed739d3a72f458f09"}


def recover(folder,version):
    url=f"{catalog.SITE}/releases/{version}/release.json"
    options=["curl","--fail","--silent","--show-error","--retry","4","--connect-timeout","15","--max-time","600"]
    data=subprocess.check_output([*options,"--max-filesize","50000",url])
    if hashlib.sha256(data).hexdigest()!=ISSUED[version]:
        raise ValueError("Published manifest differs from the pinned record")
    original=catalog.validate(json.loads(data))
    if original["version"]!=version or [f["file"] for f in original["files"]]!=catalog.distribution(version):
        raise ValueError("Wrong files in the archived release")
    folder.mkdir(parents=True)
    for item in original["files"]:
        name=item["file"]
        path=folder/name
        subprocess.run([*options,"--max-filesize",str(item["bytes"]),"-o",path,
                        catalog.SITE+catalog.link(version,name)],check=True)
        if catalog.info(path)!=item:
            raise ValueError(f"Unexpected content for {name}")
    return original["date"]


def prepare(folder,tag,version,sha,issued_date=None):
    if tag != "v"+version:
        raise ValueError("Tag does not match Cargo.toml")
    changes = catalog.notes(version)
    expected = catalog.distribution(version)
    if sorted(p.name for p in folder.iterdir()) != sorted(expected):
        raise ValueError("Exactly three installers, three migration tools and a source ZIP are required")
    files = [catalog.info(folder/name) for name in expected]
    for name in expected:
        path = folder/name
        if path.suffix == ".zip":
            with zipfile.ZipFile(path) as archive:
                if not archive.namelist() or archive.testzip():
                    raise ValueError("Corrupted ZIP")
        else:
            with path.open("rb") as stream:
                marker = {".exe": b"MZ",".run":b"#!",".dmg":b"koly"}[path.suffix]
                if path.suffix == ".dmg":
                    stream.seek(-512,2)
                if stream.read(len(marker))!=marker:
                    raise ValueError("Unexpected installer header")
    record = catalog.validate(dict(version=version, date=issued_date or datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
                                   github=True, commit=sha, files=files, **changes))
    (folder/"SHA256SUMS.txt").write_text(catalog.sums(files))
    (folder/"release.json").write_text(json.dumps(record,ensure_ascii=False,indent=2)+"\n")
    (folder.parent/"notes.md").write_text(catalog.github_body(record))
    return hashlib.sha256((folder/"release.json").read_bytes()).hexdigest()


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("--folder",type=Path)
    args=parser.parse_args()
    import publish
    version=publish.VERSION
    if args.tag!="v"+version:
        raise SystemExit(f"Expected v{version}, got {args.tag}")
    catalog.notes(version)
    if args.folder:
        date=recover(args.folder,version) if version in ISSUED else None
        result=prepare(args.folder,args.tag,version,os.environ["GITHUB_SHA"],date)
        with open(os.environ["GITHUB_OUTPUT"],"a") as f:
            print("record="+result,file=f)
    elif os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"],"a") as f:
            print("issued="+str(version in ISSUED).lower(),file=f)
