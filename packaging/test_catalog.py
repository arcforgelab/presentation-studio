import json
import tempfile
import unittest
from pathlib import Path

import catalog
import github_release


class ArchiveTests(unittest.TestCase):
    def test_history_links_and_checksums(self):
        records=catalog.history()
        with tempfile.TemporaryDirectory() as base:
            root=Path(base)/"releases"
            catalog.render(root,records,"0.2.19","0.2.20")
            for release in records:
                v=release["version"]
                self.assertIn(f'href="/releases/{v}/"',(root/"index.html").read_text())
                self.assertEqual(json.loads((root/v/"release.json").read_bytes()),release)
                page=(root/v/"index.html").read_text()
                self.assertIn(release["title"],page)
                for f in release["files"]:
                    self.assertIn(catalog.link(v,f["file"]),page)
                    self.assertIn(f["sha256"],page)
                    self.assertIn(f["sha256"]+"  "+f["file"],(root/v/"SHA256SUMS.txt").read_text())

    def test_reject_bad_version_missing_asset_or_unknown_path(self):
        r=catalog.history()[0]
        for v in ["../1.1.0","01.0.0","1.0", "1.2.3-beta", "1.2.3/"]:
            with self.assertRaises(ValueError):
                catalog.validate(dict(r,version=v))
        for files in [r["files"][1:],r["files"]*2,[dict(r["files"][0],file="../private")],
                      [dict(f,sha256="test") for f in r["files"]]]:
            with self.assertRaises(ValueError):
                catalog.validate(dict(r,files=files))
        with self.assertRaises(ValueError):
            github_release.prepare(None,"v1.0.0","1.0.1","x"*40)

    def test_notes_are_escaped_and_versions_sorted_numerically(self):
        a=catalog.history()[0]
        b=dict(a,version="0.2.9",title="<script>",changes=["<svg>"])
        b["files"]=[dict(f,file=f["file"].replace(a["version"],b["version"])) for f in a["files"]]
        with tempfile.TemporaryDirectory() as base:
            root=Path(base)/"releases"
            catalog.render(root,[b,a],a["version"],None)
            page=(root/"index.html").read_text()
            self.assertLess(page.index(a["version"]),page.index(b["version"]))
            self.assertNotIn("<svg>",page)
            self.assertIn("&lt;script&gt;",(root/b["version"]/"index.html").read_text())
