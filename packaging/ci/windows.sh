#!/usr/bin/env bash
# Match the MinGW-w64/UCRT toolchain used for the verified installers. Using
# Ubuntu's older msvcrt toolchain here also produces PE files but their pseudo
# relocations can overflow when the Windows loader maps dependent DLLs.
set -euo pipefail
: "${CARGO_HOME:=$HOME/.cargo}"
rust=$(rustc --print sysroot)
export CARGO_HOME
# Cargo resolves build scripts and metadata for the host as well as the target.
cargo fetch --locked
docker run --rm \
    --mount "type=bind,src=$GITHUB_WORKSPACE,dst=$GITHUB_WORKSPACE" \
    --mount "type=bind,src=$RUNNER_TEMP/studio-gstreamer,dst=$RUNNER_TEMP/studio-gstreamer,readonly" \
    --mount "type=bind,src=$rust,dst=/opt/rust,readonly" \
    --mount "type=bind,src=$CARGO_HOME/registry,dst=/tmp/cargo/registry" \
    -w "$GITHUB_WORKSPACE" -e CARGO_HOME=/tmp/cargo -e CARGO_PROFILE_RELEASE_LTO=false \
    -e PKG_CONFIG_ALLOW_CROSS -e PKG_CONFIG_LIBDIR_x86_64_pc_windows_gnu \
    -e CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER -e CARGO_NET_OFFLINE=true \
    -e "BUILD_USER=$(id -u):$(id -g)" archlinux:base bash -euc '
        pacman -Syu --needed --noconfirm base-devel mingw-w64-gcc git
        export PATH=/opt/rust/bin:$PATH
        x86_64-w64-mingw32-gcc --version
        rustc --version
        cargo build --offline --locked --release --bins --target x86_64-pc-windows-gnu
        CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --offline --locked --release -p ekkya-migrator --target x86_64-pc-windows-gnu
        chown -R "$BUILD_USER" /tmp/cargo/registry target
    '
bash packaging/ci/package.sh windows
