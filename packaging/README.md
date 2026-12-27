# Native development builds and packages

For user installers, follow [INSTALLERS.md](INSTALLERS.md). This page also covers developer archives and the CI jobs. Generating an installer leaves the local installation untouched.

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

Install Xcode Command Line Tools, Rust and a matching native GStreamer installation. CI installs the official Universal 2 runtime and development packages so the resulting DMG includes both architectures. Homebrew is useful for local native builds.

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

From the repository root, `./run.sh` or `./run.ps1` builds Studio if any of the three required executables is missing, then starts the operator. All application arguments are forwarded unchanged. Existing executables are reused. To build Studio after source changes, run `cargo build --locked --bins` explicitly. Build the standalone wizard with `cargo build --locked -p ekkya-migrator`. On macOS the two applications use different eframe backends, so build and test them with separate Cargo commands.

`PRESENTER_PROFILE=release` selects release binaries and adds `--release` when a build is needed. The default profile is `debug`. Both launchers honor `CARGO_TARGET_DIR`. They are native development launchers; cross-compiled target directories should be launched on the matching target machine.

## Creating a local bundle

Build on the target OS, then assemble the existing binaries. The packaging tool refuses an existing destination and reports missing binaries before creating a bundle.

```sh
cargo build --locked --bins
python3 packaging/collect_notices.py --output artifacts/dependency-notices
python3 packaging/bundle.py --bin-dir target/debug \
  --notices artifacts/dependency-notices \
  --output artifacts/presentation-studio-dev
```

On Windows, use `python` if that is the registered command. The platform is inferred from the machine; `--platform linux`, `--platform windows` or `--platform macos` can explicitly select the directory structure. Selecting a platform does not compile or convert the binaries.

- Linux: `bin/` contains the three executables; `launch.sh` starts the operator; `install.sh` registers a per-user application and icon. Optional `runtime/` carries the verified media runtime.
- Windows: the three `.exe` files remain together at the bundle root.
- macOS: `Ekkya Studio.app/Contents/MacOS/` contains the three executables and the plist is created from the development template.

All layouts include a manifest, the two offline lessons and notices for the bundled fonts. The desktop installers also carry their own media dependencies. Use `--runtime-dir` on Linux and `native_runtime.py` for Windows and macOS. A bare `bundle.py` invocation creates a development tree which still needs the platform GStreamer installation. Check signing, codec rights, dependency notices and device support before public distribution.

## Continuous integration coverage

The workflow in `.github/workflows/native-builds.yml` prepares:

| Job | Required checks | Artifact status |
|---|---|---|
| Arch Linux x86_64 container | Workspace and packaging tests, isolated media runtime checks, installer integrity and startup | `native-linux` contains the Studio RUN installer |
| Ubuntu 24.04 targeting Windows x64 | MinGW with GStreamer 1.26.10, PE dependency inspection, NSIS packaging | `native-windows` contains the Studio installer, standalone Migrator EXE and ZIP with instructions |
| Windows 2025 | Silent installation of the actual MinGW package, worker startup, Migrator EXE/ZIP comparison, PowerShell syntax and portable MSVC tests | Tests the files from `native-windows` |
| macOS 15 | Native tests, Intel and Apple silicon builds with GStreamer 1.28.9, ad hoc signature checks, verification of mounted DMG | `native-macos` contains the Studio DMG and Migrator ZIP |

Branch pushes, pull requests and manual runs produce build artifacts with a 14-day retention period. The release workflow calls the same build for version tags. Only the release workflow publishes files. The build jobs have read-only repository permissions and do not require the update signing key.

The SDK filenames and SHA-256 checks live in [ci/sdk.sh](ci/sdk.sh). Update both runtime and development packages for a target together. [ci/package.sh](ci/package.sh) uses the same local packaging tools as the manual release process. Studio and Migrator are built separately so their graphics features are resolved independently. CI leaves hardware output, 4K latency, prolonged playback, publisher signatures and Apple notarization to separate checks.

## Dependency inventory

`collect_notices.py` reads locked Cargo metadata for all targets/features and copies available top-level crate license texts. Use `--offline` when the full dependency source set is already cached. The result may include target-specific dependencies absent from a particular executable; it is an engineering inventory rather than a precise linked-binary SBOM or completed legal audit. Native GStreamer plugins, external SDKs and commercial codec rights require a separate inventory. No registry credentials or private filesystem paths are placed in the generated package inventory.

Upstream references:

- [GStreamer Linux installation](https://gstreamer.freedesktop.org/documentation/installing/on-linux.html)
- [GStreamer Windows installation](https://gstreamer.freedesktop.org/documentation/installing/on-windows.html)
- [GStreamer Rust bindings: native installation](https://github.com/GStreamer/gstreamer-rs#installation)
- [Current Homebrew GStreamer formula](https://formulae.brew.sh/formula/gstreamer)
