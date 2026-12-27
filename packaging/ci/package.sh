#!/usr/bin/env bash
# Run from the workspace root, after cargo build --release. Keep intermediates
# and the files exported by Actions separate, including per-tool checksums.
set -euo pipefail
platform=${1:?Expected linux, windows or macos}
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
target=${CARGO_TARGET_DIR:-target}
work=artifacts/package
out=artifacts/native
mkdir -p artifacts
mkdir "$work" "$out"
studio="$out/Ekkya-Studio-$version"

case "$platform" in
    linux)
        bins="$target/release"
        test "$("$bins/presenter" --version)" = "Ekkya Studio $version"
        python3 packaging/collect_notices.py --target x86_64-unknown-linux-gnu --output "$work/notices"
        python3 packaging/linux/collect_runtime.py --worker "$bins/presenter-media-worker" \
            --output "$work/runtime"
        python3 packaging/bundle.py --platform linux --bin-dir "$bins" --notices "$work/notices" \
            --runtime-dir "$work/runtime" --output "$work/app"
        python3 packaging/linux/build.py --source "$work/app" --output "$studio-Linux-x86_64.run"
        "$studio-Linux-x86_64.run" --check
        exit 0
        ;;
    windows)
        bins="$target/x86_64-pc-windows-gnu/release"
        python3 packaging/collect_notices.py --target x86_64-pc-windows-gnu --output "$work/notices"
        python3 packaging/native_runtime.py --platform windows --bin-dir "$bins" --prefix "$GST_PREFIX" \
            --notices "$work/notices" --licenses "$GST_LICENSES" --strip-windows --output "$work/app"
        python3 packaging/windows/build.py --source "$work/app" --output "$studio-Windows-x64.exe"
        python3 packaging/migrator.py --windows "$bins/ekkya-migrator.exe" --output "$work/migrator"
        ;;
    macos)
        bins="$work/universal"
        mkdir "$bins"
        for name in presenter presenter-runtime presenter-media-worker; do
            lipo -create "$target/x86_64-apple-darwin/release/$name" \
                "$target/aarch64-apple-darwin/release/$name" -output "$bins/$name"
            chmod +x "$bins/$name"
        done
        python3 packaging/collect_notices.py --target x86_64-apple-darwin --target aarch64-apple-darwin \
            --output "$work/notices"
        python3 packaging/native_runtime.py --platform macos --bin-dir "$bins" --prefix "$GST_PREFIX" \
            --notices "$work/notices" --licenses "$GST_LICENSES" --output "$work/app"
        python3 packaging/macos/dmg.py --source "$work/app" --output "$studio-macOS-Universal.dmg"
        python3 packaging/migrator.py --mac-target "$target" --output "$work/migrator"
        ;;
    *) exit 2 ;;
esac
(cd "$work/migrator" && shasum -a 256 -c SHA256SUMS.txt)
mv "$work"/migrator/Ekkya-Migrator-* "$out/"
