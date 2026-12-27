"""Consistency between the Studio pages, installer files and signed feeds."""
import base64
import hashlib
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from unittest import TestCase, mock, skipUnless
from urllib.parse import urlsplit

import publish


class Links(HTMLParser):
    def __init__(self, page):
        super().__init__()
        self.ids, self.links, self.topics, self.modes = [], [], [], []
        self.feed(page.read_text(encoding="utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        item = dict(attrs)
        if item.get("id"):
            self.ids.append(item["id"])
        for key in ("href", "src"):
            if key in item:
                self.links.append(item[key])
        if item.get("data-topic"):
            self.topics.append(item["data-topic"])
            self.modes.append(item["data-view"])


class SiteTests(TestCase):
    def test_site_links_targets_and_gallery_files(self):
        www = publish.ROOT / "website"
        home, features = (Links(www / name) for name in ("index.html", "features/index.html"))
        for page in (home, features, Links(www / "connect/index.html")):
            self.assertEqual(len(page.ids), len(set(page.ids)))
            for link in page.links:
                path = urlsplit(link)
                if path.path.startswith("/assets/"):
                    self.assertIn(path.path[1:], publish.SITE_FILES)
                if not path.path and path.fragment:
                    self.assertIn(path.fragment, page.ids)
                if path.path == "/features/" and path.fragment:
                    self.assertIn(path.fragment, features.ids)
        self.assertGreaterEqual(len(home.modes), 8)
        self.assertTrue(set(home.topics) <= set(features.ids))
        for mode in home.modes:
            self.assertIn(f"{mode}.webp", publish.ASSETS)
        for path in publish.SITE_FILES:
            self.assertTrue((www / path).is_file(), path)

    @skipUnless(os.name == "posix" and shutil.which("openssl"),
                "Release signing checks POSIX owner-only permissions and requires OpenSSL")
    def test_publish_binds_every_link_to_its_platform_and_signs_both_feeds(self):
        # Only an ephemeral signer and synthetic package headers are used.
        algorithms = subprocess.run(["openssl", "list", "-public-key-algorithms"],
                                    capture_output=True, check=False)
        if b"ED25519" not in algorithms.stdout.upper():
            self.skipTest("The system OpenSSL does not provide Ed25519")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            private = root / "temporary.pem"
            public = root / "apps/presenter/assets/release-public.bin"
            public.parent.mkdir(parents=True)
            subprocess.run(["openssl", "genpkey", "-algorithm", "ED25519", "-out", private], check=True)
            private.chmod(0o600)
            pub = subprocess.check_output(["openssl", "pkey", "-in", private, "-pubout", "-outform", "DER"])
            public.write_bytes(pub[-32:])
            shutil.copytree(publish.ROOT / "website", root / "website")
            (root / "website/assets/testing.png").write_bytes(b"private fixture")
            for osname, suffix in publish.PLATFORMS.items():
                data = bytearray(1_111_111)
                if osname == "macos":
                    data[-512:-508] = b"koly"
                else:
                    data[:2] = b"MZ" if osname == "windows" else b"#!"
                (root / f"Ekkya-Studio-{publish.VERSION}-{suffix}").write_bytes(data)
            dest = root / "release"
            with mock.patch.object(publish, "ROOT", root), mock.patch("builtins.print"):
                publish.build(root, dest, private)
                with self.assertRaises(FileExistsError):
                    publish.build(root, dest, private)
            www = dest / "current"
            self.assertFalse((www / "assets/testing.png").exists())
            page = (www / "index.html").read_text()
            catalog = (www / "features/index.html").read_text()
            self.assertNotIn("{{", page + catalog)
            self.assertIn(publish.VERSION, page)
            self.assertFalse(list(dest.rglob("*.pem")))
            (root / "public.der").write_bytes(pub)
            for name, channel in (("latest", "stable"), ("beta", "beta")):
                doc = json.loads((www / f"api/v1/updates/{name}.json").read_text())
                release = doc["release"]
                self.assertEqual(release["channel"], channel)
                self.assertEqual(release["version"], publish.VERSION)
                self.assertEqual(len(release["packages"]), len(publish.PLATFORMS))
                (root / "data").write_text(json.dumps(release, separators=(",", ":")))
                (root / "signature").write_bytes(base64.b64decode(doc["signature"], validate=True))
                subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey",
                                "public.der", "-keyform", "DER", "-in", "data", "-sigfile", "signature"],
                               check=True, cwd=root, stdout=subprocess.DEVNULL)
                for pkg in release["packages"]:
                    f = dest / "downloads" / publish.VERSION / pkg["file"]
                    self.assertTrue(pkg["file"].endswith(publish.PLATFORMS[pkg["platform"]]))
                    self.assertEqual(pkg["sha256"], hashlib.sha256(f.read_bytes()).hexdigest())
                    self.assertEqual(pkg["bytes"], f.stat().st_size)
                    self.assertIn('href="' + pkg["url"] + '"', page)
                    self.assertIn(f'data-{pkg["platform"]}="{pkg["url"]}"', catalog)
