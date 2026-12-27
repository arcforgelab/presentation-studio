#!/usr/bin/env bash
# Provision matching runtime/development SDKs in ephemeral Actions runners.
set -euo pipefail
cd "${RUNNER_TEMP:?}"
mkdir -p studio-gstreamer
cd studio-gstreamer

fetch() {
    local file=${1##*/}
    if [[ -f "$file" ]] && printf '%s  %s\n' "$2" "$file" | shasum -a 256 -c -; then
        return
    fi
    curl --http1.1 --fail --location --silent --show-error --retry 4 --retry-all-errors --connect-timeout 30 \
        --proto '=https' --proto-redir '=https' "https://gstreamer.freedesktop.org/data/pkg/$1" -o "$file"
    printf '%s  %s\n' "$2" "$file" | shasum -a 256 -c -
}

case "$1" in
    windows)
        # MinGW x64 is the same ABI as Rust's x86_64-pc-windows-gnu target.
        base=windows/1.26.10/mingw
        runtime=gstreamer-1.0-mingw-x86_64-1.26.10.msi
        devel=gstreamer-1.0-devel-mingw-x86_64-1.26.10.msi
        fetch "$base/$runtime" 709408361169e1f2a644ada0c5bf58625236e9d740e9ddf1afb5272fcce485ad
        fetch "$base/$devel" 73ec18a7e16d243e92b38eb1c3d9216f937da7f79dc729f93f85109208f40865
        mkdir runtime devel
        msiextract -C runtime "$runtime" > runtime.log
        msiextract -C devel "$devel" > devel.log
        prefix=$(find "$PWD/runtime" -type d -name mingw_x86_64 -print -quit)
        sdk=$(find "$PWD/devel" -type d -name mingw_x86_64 -print -quit)
        test -f "$prefix/bin/libgstreamer-1.0-0.dll"
        test -f "$sdk/lib/libgstreamer-1.0.dll.a"
        export PKG_CONFIG_LIBDIR="$sdk/lib/pkgconfig"
        {
            echo "GST_PREFIX=$prefix"
            echo "GST_LICENSES=$sdk/share/licenses"
            echo "PKG_CONFIG_LIBDIR_x86_64_pc_windows_gnu=$PKG_CONFIG_LIBDIR"
            echo "CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc"
        } >> "$GITHUB_ENV"
        ;;
    macos)
        base=osx/1.28.9
        runtime=gstreamer-1.0-1.28.9-universal.pkg
        devel=gstreamer-1.0-devel-1.28.9-universal.pkg
        fetch "$base/$runtime" 05d27c8e9b4374bbcf1788cf1604bb4b1a4bdcbdc13bc37b67d3a225c8aa86a6
        fetch "$base/$devel" 54e27ccc9af096f7f12cff32b6111b7f1b867d968cb8888e80719ad46a97c777
        sudo installer -pkg "$runtime" -target /
        sudo installer -pkg "$devel" -target /
        prefix=/Library/Frameworks/GStreamer.framework/Versions/1.0
        lipo "$prefix/lib/libgstreamer-1.0.dylib" -verify_arch arm64 x86_64
        export PATH="$prefix/bin:$PATH" PKG_CONFIG_PATH="$prefix/lib/pkgconfig"
        echo "$prefix/bin" >> "$GITHUB_PATH"
        {
            echo "GST_PREFIX=$prefix"
            echo "GST_LICENSES=$prefix/share/licenses"
            echo "PKG_CONFIG_PATH=$PKG_CONFIG_PATH"
        } >> "$GITHUB_ENV"
        ;;
    *) exit 2 ;;
esac
echo 'PKG_CONFIG_ALLOW_CROSS=1' >> "$GITHUB_ENV"
pkg-config --modversion gstreamer-1.0 gstreamer-video-1.0 gstreamer-app-1.0
