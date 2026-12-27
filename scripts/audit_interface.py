#!/usr/bin/env python3
"""Check native UI evidence and packaged product labels. Never write OCR text to disk."""
import argparse
import collections
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import unicodedata

# File extensions, user filenames and internal migration keys are not product labels.
LABELS = ("ProPresenter", "ProContent", "ProDisplay", "ProRes", "ProRemote",
          "ProVideo", "ProScreen", "ProServer", "ProLicense", "ProPlus",
          "Renewed Vision", "Presentation Studio")
NORMALIZE = str.maketrans("асеіорхуАСЕІОРХУ", "aceiopxyACEIOPXY")
NEEDLES = [label.lower().replace(" ", "") for label in LABELS]


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_screen(args):
    name, image = args
    result = subprocess.run(
        ["tesseract", str(image), "stdout", "-l", "eng+rus", "--psm", "11"],
        env=dict(os.environ, OMP_THREAD_LIMIT="1"), check=True, text=True,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    normalized = unicodedata.normalize("NFKC", result.stdout).translate(NORMALIZE).lower()
    joined = re.sub(r"\s+", "", normalized)
    return name, len(normalized.strip()), any(word in joined for word in NEEDLES)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("states", type=Path)
    parser.add_argument("--binary-dir", type=Path, action="append", default=[])
    parser.add_argument("--extra", type=Path, action="append", default=[])
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=2)
    args = parser.parse_args()
    states = json.loads((args.states / "metadata.json").read_text())
    cases = states["cases"]
    if not cases or states.get("failed") != 0 or states.get("passed") != len(cases):
        parser.error("Use a completed, successful collection")
    images = []
    for entry in cases:
        path = args.states / entry["screenshot"]
        if (entry["status"] != "passed" or digest(path) != entry["screenshot_sha256"]
                or entry["actual_size"] != entry["requested_size"]):
            parser.error("Evidence mismatch for " + entry["name"])
        images.append((entry["name"], path))
    images.extend((path.stem, path) for path in args.extra)
    result = {"languages": dict(collections.Counter(c["language"] for c in cases)),
              "cases": len(cases), "images": len(images), "executables": [],
              "review": [], "no_text_recognized": []}
    for folder in args.binary_dir:
        for stem in ("presenter", "presenter-runtime", "presenter-media-worker"):
            path = folder / stem
            if not path.is_file():
                path = path.with_suffix(".exe")
            data = path.read_bytes()
            matches = [label for label in LABELS if any(
                label.encode(charset) in data for charset in ("utf-8", "utf-16le"))]
            if matches:
                result["review"].append(path.name)
            result["executables"].append({"file": path.name, "sha256": digest(path)})
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
        for index, (name, length, found) in enumerate(pool.map(read_screen, images), 1):
            if not length:
                result["no_text_recognized"].append(name)
            if found:
                result["review"].append(name)
            if index % 10 == 0:
                print("Checked", index, flush=True)
    args.output.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    print({k: v for k, v in result.items() if k != "executables"})
    if result["review"]:
        raise SystemExit("Review matched labels")


if __name__ == "__main__":
    main()
