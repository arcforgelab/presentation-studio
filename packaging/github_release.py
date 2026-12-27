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


def prepare(folder,tag,version,sha):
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
    record = catalog.validate(dict(version=version, date=datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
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
        result=prepare(args.folder,args.tag,version,os.environ["GITHUB_SHA"])
        with open(os.environ["GITHUB_OUTPUT"],"a") as f:
            print("record="+result,file=f)
