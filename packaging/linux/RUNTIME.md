# Linux media runtime collection

`collect_runtime.py` assembles a media runtime from trusted files already present
on the build machine. It neither downloads nor installs packages. Its supported
assembly profile is the current Linux x86_64 host ABI; the resulting directory is
not a universal Linux distribution or an AppImage.

After assembling all three native application binaries:

```sh
python packaging/linux/collect_runtime.py \
  --worker /absolute/path/PresentationStudio/bin/presenter-media-worker \
  --output /absolute/path/PresentationStudio/runtime
```

The default search order is the project's `.local/runtime/gstreamer-1.0` directory
(previously verified host-matched Arch plugins), then `/usr/lib/gstreamer-1.0`.
Use repeated `--plugin-dir` arguments to explicitly replace this search order.
The scanner defaults to `/usr/lib/gstreamer-1.0/gst-plugin-scanner`; override it
with `--scanner` when the host layout differs.

The collector includes the required MP4/H.264/AAC, playback, conversion, level,
appsink, auto-audio/Pulse and test-source plugins, plus available common media
plugins. It follows the worker, scanner and selected plugins' shared-library
dependencies, preserves each loader name, and refuses unresolved dependencies or
conflicting libraries. An unavailable optional plugin is recorded and excluded.
The destination is published atomically only after all required elements load
from the bundled plugin directory with system plugins disabled. Existing output
directories are never overwritten.

The result contains:

- `lib/`: transitive shared libraries;
- `gstreamer-1.0/`: selected plugins;
- `gst-plugin-scanner`: the host-matched scanner;
- `licenses/`: available package and SPDX license texts;
- `runtime-manifest.json`: hashes, sizes, package/license metadata, required
  element checks, skipped optional plugins and external requirements.

The launcher passes `PRESENTER_MEDIA_LIBRARY_PATH` and
`PRESENTER_GST_PLUGIN_PATH` to the application. The media supervisor applies the
library path to the media worker alone, preserving an existing library search
path; the operator and output renderer retain the host's GUI/graphics libraries.
The worker also uses the bundled plugin scanner when configured by the launcher.
A plugin-directory load check proves registration; real media playback is a
separate acceptance check.

The host's compatible glibc/ELF loader, graphics drivers and running audio server
remain required. Available license texts and metadata are an inventory; codec
redistribution/patent and source-offer requirements remain part of release review.
Rebuild this runtime on the intended platform after native dependencies change.
