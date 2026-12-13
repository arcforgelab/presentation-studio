import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("collect_runtime", Path(__file__).with_name("collect_runtime.py"))
runtime = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(runtime)


class RuntimeCollectionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="presenter runtime with spaces ")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.plugins = self.root / "plugins"
        self.plugins.mkdir()
        self.worker = self.root / "worker"
        self.scanner = self.root / "scanner"
        self.library = self.root / "host libexample.so.3.2"
        for file in (self.worker, self.scanner, self.library):
            file.write_bytes(b"trusted native test fixture " + file.name.encode())
        for key in runtime.REQUIRED_PLUGINS:
            (self.plugins / f"libgst{key}.so").write_bytes(key.encode())
        self.dependencies = {}

    def runner(self, arguments, **kwargs):
        self.assertEqual(arguments[0], "ldd")
        return self.dependencies.get(str(Path(arguments[1]).resolve()), "linux-vdso.so.1 (0x1234)\n")

    def collect(self, output=None):
        return runtime.collect_runtime(output or self.root / "output", self.worker, [self.plugins], self.scanner,
                                       runner=self.runner, verify=False, licenses=False)

    def test_loader_parser_preserves_whitespace_paths_and_rejects_missing_dependencies(self):
        parsed = runtime.parse_ldd(" libsample.so.2 => /a folder/lib sample.so.2 (0x1234)\n /lib64/ld-linux-x86-64.so.2 (0x1337)\n linux-vdso.so.1 (0x2345)\n")
        self.assertEqual(parsed, [("libsample.so.2", Path("/a folder/lib sample.so.2")),
                                  ("ld-linux-x86-64.so.2", Path("/lib64/ld-linux-x86-64.so.2"))])
        with self.assertRaisesRegex(ValueError, "libmissing.so.1"):
            runtime.parse_ldd("libmissing.so.1 => not found\n")
        with self.assertRaises(ValueError):
            runtime.parse_ldd("unrecognized output")

    def test_closure_copies_loader_alias_and_host_components_stay_external(self):
        self.dependencies[str(self.worker)] = f"libexample.so.3 => {self.library} (0x1234)\nlibc.so.6 => /usr/lib/libc.so.6 (0x1234)\nlibvulkan.so.1 => /host/driver.so (0x1234)\n/lib64/ld-linux-x86-64.so.2 => /usr/lib/ld-linux-x86-64.so.2 (0x1337)\n"
        manifest = self.collect()
        destination = self.root / "output"
        self.assertEqual((destination / "lib/libexample.so.3").read_bytes(), self.library.read_bytes())
        self.assertFalse((destination / "lib/libc.so.6").exists())
        self.assertFalse((destination / "lib/libvulkan.so.1").exists())
        self.assertEqual(manifest["host_dependencies"], ["ld-linux-x86-64.so.2", "libc.so.6", "libvulkan.so.1"])
        self.assertEqual(len(manifest["plugins"]), len(runtime.REQUIRED_PLUGINS))
        self.assertNotIn(str(self.root), (destination / "runtime-manifest.json").read_text())
        for entry in manifest["libraries"]:
            self.assertEqual(entry["sha256"], runtime.digest(destination / "lib" / entry["file"]))

    def test_missing_required_plugin_or_library_never_publishes_partial_output(self):
        missing = self.plugins / "libgstlibav.so"
        payload = missing.read_bytes()
        missing.unlink()
        with self.assertRaises(FileNotFoundError):
            self.collect()
        self.assertFalse((self.root / "output").exists())
        missing.write_bytes(payload)
        self.dependencies[str(missing)] = "libcodec.so.1 => not found\n"
        with self.assertRaisesRegex(ValueError, "libcodec.so.1"):
            self.collect()
        self.assertFalse((self.root / "output").exists())

    def test_optional_missing_dependency_is_reported_and_prior_output_is_untouched(self):
        plugin = self.plugins / "libgstogg.so"
        plugin.write_bytes(b"optional")
        self.dependencies[str(plugin)] = "liboptional.so.1 => not found\n"
        manifest = self.collect()
        self.assertIn("libgstogg.so", manifest["skipped_optional_plugins"])
        self.assertFalse((self.root / "output/gstreamer-1.0/libgstogg.so").exists())
        marker = self.root / "output/keep"
        marker.write_text("retain")
        with self.assertRaises(FileExistsError):
            self.collect()
        self.assertEqual(marker.read_text(), "retain")

    def test_conflicting_sonames_refuse_silent_overwrite(self):
        different = self.root / "different.so"
        different.write_bytes(b"different ABI contents")
        self.dependencies[str(self.worker)] = f"libsame.so.1 => {self.library} (0x1234)\n"
        self.dependencies[str(self.scanner)] = f"libsame.so.1 => {different} (0x1234)\n"
        with self.assertRaisesRegex(ValueError, "Conflicting runtime libraries"):
            self.collect()
        self.assertFalse((self.root / "output").exists())

    def test_bundle_verification_disables_system_plugins_and_uses_private_registry(self):
        seen = []
        def inspect(arguments, *, env):
            seen.append((arguments, env))
            self.assertEqual(env["GST_PLUGIN_SYSTEM_PATH"], "")
            self.assertEqual(env["GST_PLUGIN_SYSTEM_PATH_1_0"], "")
            self.assertEqual(env["GST_PLUGIN_PATH_1_0"], str(self.root / "gstreamer-1.0"))
            self.assertEqual(env["GST_PLUGIN_SCANNER"], str(self.root / "gst-plugin-scanner"))
            self.assertEqual(env["GST_PLUGIN_SCANNER_1_0"], env["GST_PLUGIN_SCANNER"])
            self.assertTrue(env["GST_REGISTRY"].endswith("registry.bin"))
            self.assertEqual(env["GST_REGISTRY_1_0"], env["GST_REGISTRY"])
            self.assertIn(str(self.root / "lib"), env["LD_LIBRARY_PATH"])
            return f"Filename {self.root}/gstreamer-1.0/libfixture.so\n"
        with patch.dict("os.environ", {"LD_LIBRARY_PATH": "/user/provided path", "GST_PLUGIN_PATH_1_0": "/unrelated user plugins", "GST_REGISTRY_1_0": "/user registry.bin"}):
            checks = runtime.verify_runtime(self.root, runner=inspect)
        self.assertEqual(len(checks), len(runtime.REQUIRED_ELEMENTS))
        self.assertTrue(seen[0][1]["LD_LIBRARY_PATH"].endswith(":/user/provided path"))


if __name__ == "__main__":
    unittest.main()
