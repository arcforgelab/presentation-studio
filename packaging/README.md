# Native development builds and packages

These files prepare **unsigned builds** of Presentation Studio. Assembly does not change the user's installation. The Linux package includes an explicitly invoked per-user installer with menu and desktop integration. Linux, Windows and macOS are source targets; their acceptance status depends on a successful native build and actual output tests on each OS. Adding a CI job does not establish that the job has run successfully.

The operator (`presenter`), independent output process (`presenter-runtime`) and decoder (`presenter-media-worker`) must remain together. Closing the operator intentionally leaves the output process running.

## Native prerequisites

Use the current Rust stable and a native C/C++ toolchain. The workspace and its packages declare Rust 1.96, matching the locked GStreamer dependency chain (`kstring 2.0.5`). The complete current build is verified locally on Rust 1.99.1. The minimum toolchain itself has not been tested. Python **3.11 or newer** is needed only for the packaging tools. Cargo's first dependency download and system dependency installation need internet access; the built application uses local content offline.

### Linux

For Debian/Ubuntu, install the native development libraries and GStreamer plugins before building:

```sh
sudo apt-get install build-essential pkg-config libfontconfig1-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libxkbcommon-dev \
  libwayland-dev libudev-dev libasound2-dev libdbus-1-dev \
  libegl1-mesa-dev libvulkan1 mesa-vulkan-drivers \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  gstreamer1.0-tools gstreamer1.0-plugins-base \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
  gstreamer1.0-plugins-ugly gstreamer1.0-libav
```

For Arch Linux, the corresponding starting set is `base-devel`, `pkgconf`, `fontconfig`, `libxkbcommon`, `wayland`, `alsa-lib`, `vulkan-icd-loader`, a Vulkan driver matching the GPU, `gstreamer`, `gst-plugins-base`, `gst-plugins-good`, `gst-plugins-bad`, `gst-plugins-ugly` and `gst-libav`. Install the packages through the distribution's normal package management workflow.

Check the installed GStreamer environment:

```sh
pkg-config --modversion gstreamer-1.0 gstreamer-app-1.0 gstreamer-video-1.0
gst-inspect-1.0 videotestsrc
gst-inspect-1.0 appsink
gst-inspect-1.0 libav
./run.sh --demo
```

A completed Linux package can be started through `launch.sh` or installed with `./install.sh`. The installer places program releases under `~/.local/opt/presentation-studio`, registers `~/.local/bin/presentation-studio`, installs the application icon and menu entry, and adds a desktop shortcut when a desktop directory is configured. It needs no administrator privileges and preserves application data and the previous program release. The launcher supports paths containing spaces and forwards arguments without a shell re-evaluation.

For a host-matched package that also carries the media libraries and codecs:

```sh
python3 packaging/linux/collect_runtime.py \
  --worker target/release/presenter-media-worker \
  --output artifacts/linux-media-runtime
python3 packaging/bundle.py --bin-dir target/release \
  --runtime-dir artifacts/linux-media-runtime \
  --output artifacts/presentation-studio-linux
```

The collector inspects trusted local binaries/plugins, copies their native dependency closure and available license texts, and checks 11 required elements using only the copied plugins. It refuses missing required dependencies. This qualifies the current Linux x86_64 host ABI; glibc, graphics drivers and the desktop/audio services remain external. It is not a universal AppImage. The media library search path is applied only to the decoder and plugin scanner, preserving the operator's host graphics/font environment.

### Windows

Install the native Rust **MSVC** toolchain and Visual Studio C++ Build Tools with the Desktop development with C++ workload and Windows SDK. Select the official GStreamer **MSVC x86_64** installer for an x64 Rust build. GStreamer 1.28 and newer use one installer: select **Runtime and development headers** (installation type `devel`) and the plugins needed for your media. Older installers use separate Runtime and Development packages; install both at the same version and architecture. A runtime-only installation is insufficient to build the media worker.

In a new development PowerShell session, point discovery at the actual SDK location shown by the installer. Current installers default to a folder under `%LOCALAPPDATA%\Programs` or `%ProgramFiles%`; the following explicitly chosen path is an example, not an automatic default:

```powershell
$presenterGst = 'C:\gstreamer\1.0\msvc_x86_64'
$env:Path = "$presenterGst\bin;$env:Path"
$env:PKG_CONFIG_PATH = "$presenterGst\lib\pkgconfig"
pkg-config --modversion gstreamer-1.0 gstreamer-app-1.0 gstreamer-video-1.0
gst-inspect-1.0 videotestsrc
gst-inspect-1.0 appsink
.\run.ps1 --demo
```

Use the SDK's matching `pkg-config` rather than a MinGW tool reporting incompatible paths. If `pkg-config` cannot find all three libraries, correct the SDK and shell environment before building. The launcher neither installs GStreamer nor changes PowerShell execution policy.

### macOS

Install Xcode Command Line Tools, Rust and a matching native GStreamer installation. The GStreamer Rust bindings document both the official runtime/development `.pkg` SDK and Homebrew. The official SDK is their recommended starting point; the Homebrew route used by CI must still pass the required checks.

For the official framework SDK, start from a terminal with its tools first:

```sh
export PATH="/Library/Frameworks/GStreamer.framework/Versions/1.0/bin:$PATH"
export PKG_CONFIG_PATH="/Library/Frameworks/GStreamer.framework/Versions/1.0/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
pkg-config --modversion gstreamer-1.0 gstreamer-app-1.0 gstreamer-video-1.0
./run.sh --demo
```

For a Homebrew development environment:

```sh
brew install gstreamer pkgconf
pkg-config --modversion gstreamer-1.0 gstreamer-app-1.0 gstreamer-video-1.0
gst-inspect-1.0 videotestsrc
./run.sh --demo
```

Homebrew's current `gstreamer` formula includes the previously separate plugin formulae. Do not mix an official-framework `pkg-config` with Homebrew native libraries in the same build environment.

## Launching and rebuilding

From the repository root, `./run.sh` or `./run.ps1` builds all workspace binaries if any of the three required executables is missing, then starts the operator. All application arguments are forwarded unchanged. Existing executables are reused; after source changes, set `PRESENTER_REBUILD=1` or run `cargo build --locked --workspace --bins` explicitly.

`PRESENTER_PROFILE=release` selects release binaries and adds `--release` when a build is needed. The default profile is `debug`. Both launchers honor `CARGO_TARGET_DIR`. They are native development launchers; cross-compiled target directories should be launched on the matching target machine.

## Creating a local bundle

Build on the target OS, then assemble the existing binaries. The packaging tool refuses an existing destination and reports missing binaries before creating a bundle.

```sh
cargo build --locked --workspace --bins
python3 packaging/collect_notices.py --output artifacts/dependency-notices
python3 packaging/bundle.py --bin-dir target/debug \
  --notices artifacts/dependency-notices \
  --output artifacts/presentation-studio-dev
```

On Windows, use `python` if that is the registered command. The platform is inferred from the machine; `--platform linux`, `--platform windows` or `--platform macos` can explicitly select the directory structure. Selecting a platform does not compile or convert the binaries.

- Linux: `bin/` contains the three executables; `launch.sh` starts the operator; `install.sh` registers a per-user application and icon. Optional `runtime/` carries the verified media runtime.
- Windows: the three `.exe` files remain together at the bundle root.
- macOS: `Presentation Studio Dev.app/Contents/MacOS/` contains the three executables and the plist is created from the development template.

All variants include a bundle manifest, development-status notice and the DejaVu, Roboto and Phosphor font/icon licenses. A dependency notice directory is included when supplied. The `.app` is unsigned and unnotarized. Linux includes a media runtime only when `--runtime-dir` is supplied. Other variants retain external GStreamer dependencies. Notarization credentials and signing identities are never copied. Remaining host dependencies and native library references still require a compatible system; inspect both bundle and runtime manifests.

Before a commercial release, implement and verify native library deployment, codec/plugin selection, complete license notices, platform signing/notarization, clean-machine installation, rollback and the requested output/performance matrix. The development archive does not satisfy those release gates.

## Continuous integration coverage

The workflow in `.github/workflows/native-builds.yml` prepares:

| Job | Required checks | Artifact status |
|---|---|---|
| Ubuntu 24.04 | Full workspace tests/build, GStreamer base/good/bad/ugly/libav availability | Dependency-dependent development archive |
| macOS 15 | Full native workspace tests/build with Homebrew GStreamer | Unsigned development `.app` wrapper; external native dependencies |
| Windows 2025 MSVC | Workspace tests excluding GStreamer-enabled media package; portable media-transport tests; operator/runtime build | Explicitly partial operator/runtime artifact without the media worker |

The Windows partial job does **not** qualify video playback or produce a complete distribution. The Windows native instructions above cover the intended full local build; a required full-worker CI job still needs a verified pinned SDK provisioning process. CI does not establish hardware-output behavior, 4K latency, four-hour stability, or user-visible compatibility with ProPresenter.

## Dependency inventory

`collect_notices.py` reads locked Cargo metadata for all targets/features and copies available top-level crate license texts. Use `--offline` when the full dependency source set is already cached. The result may include target-specific dependencies absent from a particular executable; it is an engineering inventory rather than a precise linked-binary SBOM or completed legal audit. Native GStreamer plugins, external SDKs and commercial codec rights require a separate inventory. No registry credentials or private filesystem paths are placed in the generated package inventory.

Upstream references:

- [GStreamer Linux installation](https://gstreamer.freedesktop.org/documentation/installing/on-linux.html)
- [GStreamer Windows installation](https://gstreamer.freedesktop.org/documentation/installing/on-windows.html)
- [GStreamer Rust bindings: native installation](https://github.com/GStreamer/gstreamer-rs#installation)
- [Current Homebrew GStreamer formula](https://formulae.brew.sh/formula/gstreamer)
