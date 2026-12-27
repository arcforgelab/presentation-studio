#!/usr/bin/env python3
"""Verify a Studio release over HTTPS against the local, final installers.

This is a read-only acceptance test. It never installs a program, launches a
downloaded file, starts a login flow or reads a user's Studio profile.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tempfile
from urllib.parse import urlencode
from urllib.request import HTTPRedirectHandler, Request, build_opener

ROOT = Path(__file__).resolve().parents[1]
CONFIG = runpy.run_path(str(ROOT / "packaging/publish.py"))
VERSION, SITE, PLATFORMS = (CONFIG[k] for k in ("VERSION", "SITE", "PLATFORMS"))


class NoRedirects(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


http = build_opener(NoRedirects())


def checked(condition, what):
    if not condition:
        raise ValueError(what)


def fetch(path, **kwargs):
    return http.open(Request(SITE + path, **kwargs), timeout=90)


def read(path):
    with fetch(path) as response:
        checked(response.status == 200, path)
        return response.read(1_000_000)


def verify_feed(doc, channel):
    body = doc["release"]
    checked(set(doc) == {"release", "signature"}, "Unexpected envelope")
    checked(body["version"] == VERSION and body["product"] == CONFIG["ID"], "Wrong release")
    checked(body["channel"] == channel, "Wrong channel")
    checked(sorted(p["platform"] for p in body["packages"]) == sorted(PLATFORMS), "Package list")
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        key = (ROOT / "apps/presenter/assets/release-public.bin").read_bytes()
        checked(len(key) == 32, "Expected an Ed25519 public key")
        # RFC 8410 Ed25519 SubjectPublicKeyInfo header followed by the raw public key.
        (folder / "signer.der").write_bytes(bytes.fromhex("302a300506032b6570032100") + key)
        (folder / "signature").write_bytes(base64.b64decode(doc["signature"], validate=True))
        (folder / "release").write_text(json.dumps(body, separators=(",", ":"), ensure_ascii=False))
        subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey",
                        "signer.der", "-keyform", "DER", "-in", "release", "-sigfile", "signature"],
                       cwd=folder, check=True, stdout=subprocess.DEVNULL)
    print(channel, VERSION, "signature OK", flush=True)
    return body["packages"]


def verify(artifacts, previous, full):
    homepage, catalog = (read(path).decode() for path in ("/", "/features/"))
    checked(VERSION in homepage and "{{" not in homepage + catalog, "Unrendered website")
    checked('id="query"' in catalog and 'id="bible"' in catalog, "Incorrect feature catalog")
    sums = read("/api/v1/updates/SHA256SUMS.txt").decode().splitlines()
    for channel, doc in (("stable", "latest"), ("beta", "beta")):
        packages = verify_feed(json.loads(read(f"/api/v1/updates/{doc}.json")), channel)
        for pkg in packages:
            platform = pkg["platform"]
            name = f"Ekkya-Studio-{VERSION}-{PLATFORMS[platform]}"
            path = f"/api/v1/updates/download/{VERSION}/{name}"
            url = SITE + path
            checked(pkg["file"] == name and pkg["url"] == url, "Unexpected package path")
            checked(url in homepage and url in catalog, "Incorrect website download link")
            checked(f'{pkg["sha256"]}  {name}' in sums, "Checksum listing mismatch")
            size = (artifacts / name).stat().st_size
            checked(size == pkg["bytes"], "Unexpected package size")
            for version, expected in ((previous, True), (VERSION, False), ("999999.0.0", False)):
                query = urlencode(dict(platform=platform, version=version, channel=channel))
                item = json.loads(read("/api/v1/updates/check?" + query))
                checked(item["available"] is expected and item["latest"] == VERSION, "Version mismatch")
                checked(item["download"] == url and item["sha256"] == pkg["sha256"]
                        and item["bytes"] == size and item["channel"] == channel, "API mismatch")
            if channel != "stable":
                continue
            with (artifacts / name).open("rb") as local:
                checked(hashlib.file_digest(local, "sha256").hexdigest() == pkg["sha256"], name)
                local.seek(0)
                with fetch(path, headers={"Range": "bytes=0-127"}) as sample:
                    checked(sample.status == 206 and sample.read(129) == local.read(128), name)
            with fetch(path, method="HEAD") as headers:
                checked(int(headers.headers["Content-Length"]) == size, "Length mismatch")
                checked(name in headers.headers["Content-Disposition"], "Attachment mismatch")
            if full:
                with fetch(path) as response:
                    checked(response.status == 200, name)
                    hasher = hashlib.sha256()
                    count = 0
                    while chunk := response.read(512 * 1024):
                        count += len(chunk)
                        checked(count <= size, "Oversize download")
                        hasher.update(chunk)
                    checked(count == size and hasher.hexdigest() == pkg["sha256"], name)
            print(name, size, "bytes", "full SHA-256 OK" if full else "headers and range OK", flush=True)
    print("Landing page, catalog, manifests, API and downloads verified")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, default=ROOT / "artifacts")
    parser.add_argument("--previous", required=True, help="A version older than the expected release")
    parser.add_argument("--full", action="store_true", help="Also hash every byte over the public connection")
    options = parser.parse_args()
    verify(options.artifacts, options.previous, options.full)
