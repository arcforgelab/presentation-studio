import importlib.util
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import time
import unittest

DIRECTORY = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(name, DIRECTORY / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


bundle = load("bundle")
notices = load("collect_notices")


class PackagingTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="presenter packaging ")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.binaries = self.root / "native bins"
        self.binaries.mkdir()
        for name in bundle.BINARIES:
            (self.binaries / name).write_bytes(b"native executable fixture")
            (self.binaries / f"{name}.exe").write_bytes(b"windows executable fixture")

    def test_linux_bundle_preserves_all_three_binaries_and_external_dependency_status(self):
        output = self.root / "output bundle"
        bundle.assemble(self.binaries, output, "linux", "0.1.0")
        self.assertEqual(sorted(path.name for path in (output / "bin").iterdir()), sorted(bundle.BINARIES))
        self.assertIn("external", json.loads((output / "bundle-manifest.json").read_text())["gstreamer"])
        for name in ("DejaVu", "Roboto", "Phosphor"):
            self.assertTrue((output / f"share/licenses/{name}/LICENSE.txt").is_file())

    def test_offline_lessons_installed_next_to_each_platforms_resources(self):
        for target, directory in (("linux","share"), ("windows","resources"),
                                  ("macos","Ekkya Studio.app/Contents/Resources")):
            output=self.root/target
            bundle.assemble(self.binaries,output,target,"0.2.9")
            self.assertIn("Public Domain", (output/directory/"licenses/RUSSYN/SOURCE.md").read_text(encoding="utf-8"))
            for lesson in ("slides.mp4","outputs.mp4"):
                with (output/directory/"lessons"/lesson).open("rb") as file:
                    self.assertEqual(file.read(8)[4:], b"ftyp")

    def test_existing_destination_and_missing_worker_never_destroy_prior_output(self):
        output = self.root / "existing"
        output.mkdir()
        marker = output / "keep.txt"
        marker.write_text("retain")
        with self.assertRaises(FileExistsError):
            bundle.assemble(self.binaries, output, "linux", "0.1.0")
        self.assertEqual(marker.read_text(), "retain")
        (self.binaries / "presenter-media-worker").unlink()
        missing = self.root / "incomplete"
        with self.assertRaises(FileNotFoundError):
            bundle.assemble(self.binaries, missing, "linux", "0.1.0")
        self.assertFalse(missing.exists())

    def test_macos_and_windows_keep_process_binaries_adjacent(self):
        output = self.root / "macos"
        bundle.assemble(self.binaries, output, "macos", "0.2.9")
        contents = output / "Ekkya Studio.app/Contents"
        with (contents / "Info.plist").open("rb") as stream:
            plist = plistlib.load(stream)
        self.assertEqual(plist["CFBundleExecutable"], "presenter")
        self.assertEqual(plist["CFBundleVersion"], "0.2.9")
        self.assertEqual(plist["CFBundleIdentifier"], "ru.ekkya.Studio")
        self.assertTrue((contents / "Resources" / plist["CFBundleIconFile"]).is_file())
        self.assertTrue(all((contents / "MacOS" / name).is_file() for name in bundle.BINARIES))
        windows = self.root / "windows"
        bundle.assemble(self.binaries, windows, "windows", "0.2.9")
        self.assertTrue(all((windows / f"{name}.exe").is_file() for name in bundle.BINARIES))

    @unittest.skipIf(os.name == "nt", "POSIX launcher runs on Linux/macOS")
    def test_bundle_launcher_and_development_launcher_forward_quoted_arguments(self):
        operator = self.binaries / "presenter"
        operator.write_text('#!/usr/bin/env sh\nprintf "%s\\n" "$@"\n')
        output = self.root / "bundle with spaces"
        bundle.assemble(self.binaries, output, "linux", "0.1.0")
        expected = ["--data-dir", "a folder with spaces", "literal $name `token`", ""]
        result = subprocess.check_output([str(output / "launch.sh"), *expected], text=True)
        self.assertEqual(result.splitlines(), expected)
        project = self.root / "development checkout with spaces"
        project.mkdir()
        shutil.copy2(DIRECTORY.parent / "run.sh", project / "run.sh")
        debug = project / "custom target/debug"
        debug.mkdir(parents=True)
        for name in bundle.BINARIES:
            shutil.copy2(output / "bin" / name, debug / name)
        environment = os.environ.copy()
        environment["CARGO_TARGET_DIR"] = "custom target"
        environment.pop("PRESENTER_REBUILD", None)
        environment.pop("PRESENTER_PROFILE", None)
        result = subprocess.check_output(["bash", str(project / "run.sh"), *expected], text=True, env=environment)
        self.assertEqual(result.splitlines(), expected)

    @unittest.skipIf(os.name == "nt", "Per-user desktop installation is Linux-specific")
    def test_linux_user_installer_handles_quoted_paths_and_retains_previous_release(self):
        (self.binaries / "presenter").write_text('#!/usr/bin/env sh\nprintf "%s\\n" "$@"\nif [ -n "${PRESENTER_TEST_LAUNCH_RECORD:-}" ]; then printf launched > "$PRESENTER_TEST_LAUNCH_RECORD"; fi\n')
        output = self.root / "application package"
        bundle.assemble(self.binaries, output, "linux", "0.1.0")
        install_root = self.root / 'installed $literal `token` % "quoted"'
        bin_dir = self.root / 'commands $literal `token` % "quoted"'
        data_home = self.root / "desktop integration"
        desktop_dir = self.root / "Desktop"
        environment = os.environ.copy()
        environment.update(PRESENTER_INSTALL_ROOT=str(install_root), PRESENTER_BIN_DIR=str(bin_dir), PRESENTER_DATA_HOME=str(data_home), PRESENTER_DESKTOP_DIR=str(desktop_dir))
        documents = self.root / "user documents.txt"
        documents.write_text("keep existing documents")
        subprocess.check_call(["bash", str(output / "install.sh")], env=environment, stdout=subprocess.DEVNULL)
        first = (install_root / "current").resolve()
        expected = ["--data-dir", "a folder", "literal $name `token`", ""]
        actual = subprocess.check_output([str(bin_dir / "presentation-studio"), *expected], text=True)
        self.assertEqual(actual.splitlines(), expected)
        menu = data_home / "applications/ru.ekkya.Studio.desktop"
        self.assertTrue(menu.is_file())
        self.assertIn("StartupWMClass=ru.ekkya.Studio", menu.read_text())
        self.assertTrue((desktop_dir / "Ekkya Studio.desktop").is_file())
        self.assertTrue((bin_dir / "ekkya-studio").samefile(bin_dir / "presentation-studio"))
        self.assertTrue((data_home / "icons/hicolor/512x512/apps/ru.ekkya.Studio.png").is_file())
        self.assertTrue((data_home / "icons/hicolor/scalable/apps/ru.ekkya.Studio.svg").is_file())
        if shutil.which("gio"):
            record = self.root / "actual desktop launch.txt"
            launch_environment = environment.copy()
            launch_environment["PRESENTER_TEST_LAUNCH_RECORD"] = str(record)
            subprocess.check_call(["gio", "launch", str(menu)], env=launch_environment, stdout=subprocess.DEVNULL)
            deadline = time.monotonic() + 3
            while not record.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertEqual(record.read_text(), "launched")
        subprocess.check_call(["bash", str(output / "install.sh"), "--no-desktop"], env=environment, stdout=subprocess.DEVNULL)
        self.assertNotEqual((install_root / "current").resolve(), first)
        self.assertEqual((install_root / "previous").resolve(), first)
        self.assertTrue((first / "bin/presenter").is_file())
        self.assertEqual(documents.read_text(), "keep existing documents")
        self.assertTrue(list((install_root / "backups").iterdir()))

    @unittest.skipIf(os.name == "nt", "Per-user desktop installation is Linux-specific")
    def test_linux_installer_refuses_unmanaged_destination_without_deleting_files(self):
        output = self.root / "application package"
        bundle.assemble(self.binaries, output, "linux", "0.1.0")
        unmanaged = self.root / "other program"
        unmanaged.mkdir()
        marker = unmanaged / "keep.txt"
        marker.write_text("unrelated")
        environment = os.environ.copy()
        environment.update(PRESENTER_INSTALL_ROOT=str(unmanaged), PRESENTER_BIN_DIR=str(self.root / "bin"), PRESENTER_DATA_HOME=str(self.root / "share"))
        result = subprocess.run(["bash", str(output / "install.sh"), "--no-desktop"], env=environment, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(marker.read_text(), "unrelated")
        self.assertFalse((self.root / "share").exists())

    def test_notices_copy_licenses_without_leaking_manifest_paths(self):
        crate = self.root / "dependency"
        crate.mkdir()
        (crate / "LICENSE-MIT").write_text("sample license")
        (crate / "Cargo.toml").write_text("[package]")
        outside = self.root / "outside-private.txt"
        outside.write_text("must not be included")
        metadata = {"workspace_members": ["our-project"], "packages": [
            {"id": "our-project", "name": "presenter", "version": "0.1.0"},
            {"id": "dependency-id", "name": "sample", "version": "1.2.3", "manifest_path": str(crate / "Cargo.toml"), "license": "MIT", "license_file": "../outside-private.txt", "source": "registry+https://github.com/rust-lang/crates.io-index", "repository": "https://example.com/sample"}
        ]}
        output = self.root / "notices"
        notices.collect(metadata, output)
        encoded = (output / "THIRD-PARTY-INVENTORY.json").read_text()
        self.assertNotIn(str(self.root), encoded)
        packages = json.loads(encoded)["packages"]
        self.assertEqual(len(packages), 1)
        self.assertEqual(packages[0]["available_license_texts"], ["licenses/sample-1.2.3/LICENSE-MIT"])
        self.assertFalse(any(path.name == outside.name for path in output.rglob("*")))


if __name__ == "__main__":
    unittest.main()
