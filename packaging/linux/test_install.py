"""Exercise the same destination plan as the GTK, terminal and KDialog front ends."""
from pathlib import Path
import json
import os
import subprocess
import tempfile
import unittest
import shutil

HERE=Path(__file__).parent

@unittest.skipUnless(os.name=="posix" and Path("/proc").exists(),"Linux installer")
class InstallPlans(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(prefix="studio installer ")
        self.addCleanup(self.temp.cleanup)
        self.base=Path(self.temp.name)
        self.source=self.base/"bundle"
        self.source.mkdir()
        self.env=dict(os.environ,HOME=str(self.base/"home"),PRESENTER_DATA_HOME=str(self.base/"data"),
                      PRESENTER_BIN_DIR=str(self.base/"cmd"),XDG_DATA_HOME=str(self.base/"data"))
        for key in ("PRESENTER_INSTALL_ROOT","KDE_FULL_SESSION","EKKYA_TEMP_BUNDLE"):
            self.env.pop(key,None)
        self.dest=self.base/"Сборки"/"Показ 1"
        for name in ("bin/presenter","bin/presenter-runtime","bin/presenter-media-worker","launch.sh","share/presentation-studio.svg"):
            file=self.source/name
            file.parent.mkdir(exist_ok=True)
            file.write_text("fixture")
        shutil.copy2(HERE/"install.sh",self.source)
        self.version("0.2.9")

    def version(self,number):
        (self.source/"bundle-manifest.json").write_text(json.dumps({"version":number},indent=2))

    def invoke(self,*args,ok=True):
        proc=subprocess.run(["bash",self.source/"install.sh","--no-desktop",*args],env=self.env,text=True,capture_output=True)
        self.assertEqual(proc.returncode==0,ok,proc.stderr)
        return proc.stdout.strip().splitlines()

    def test_path_and_capacity_readonly_plan_and_version_transitions(self):
        path=str(self.dest)
        plan=self.invoke("--plan","--prefix",path)
        self.assertEqual(plan[0:4],[path,"","0.2.9","install"])
        self.assertGreater(int(plan[4]),0)
        self.assertGreater(int(plan[5]),int(plan[4]))
        self.assertFalse(self.dest.exists())
        self.invoke("--prefix",path)
        self.assertEqual(self.invoke("--default-root"),[path])
        self.assertEqual(self.invoke("--plan")[3],"reinstall")
        self.version("0.2.17")
        plan=self.invoke("--plan")
        self.assertEqual(plan[0:4],[path,"0.2.9","0.2.17","update"])
        before=(self.dest/"current").resolve()
        self.invoke()
        self.assertEqual((self.dest/"previous").resolve(),before)
        now=(self.dest/"current").resolve()
        self.assertNotEqual(before,now)
        self.version("0.2.8")
        self.invoke(ok=False)
        self.assertEqual((self.dest/"current").resolve(),now)

    def test_rejects_an_unowned_folder_links_and_relative_paths(self):
        self.dest.mkdir(parents=True)
        note=self.dest/"keep.txt"; note.write_text("keep")
        self.invoke("--plan","--prefix",self.dest,ok=False)
        self.invoke("--prefix","relative-path",ok=False)
        link=self.base/"redirect"
        link.symlink_to(self.dest, target_is_directory=True)
        self.invoke("--prefix",link,ok=False)
        self.assertEqual(note.read_text(),"keep")
        self.assertEqual(list(self.dest.iterdir()),[note])

    def test_space_failure_does_not_create_destination(self):
        stub=self.base/"fake-stat";stub.mkdir()
        tool=stub/"stat";tool.write_text('#!/bin/sh\nif [ "$1" = -f ]; then echo "0 4096"; else exec /usr/bin/stat "$@"; fi\n')
        tool.chmod(0o700);self.env["PATH"]=str(stub)+os.pathsep+self.env["PATH"]
        self.invoke("--prefix",self.dest,ok=False)
        self.assertFalse(self.dest.exists())

if __name__=="__main__": unittest.main()
