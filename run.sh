#!/usr/bin/env bash
set -euo pipefail

# Development launcher. GStreamer and platform libraries remain external dependencies.
presenter_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd -- "$presenter_root"
if [[ -z "${PRESENTER_GST_PLUGIN_PATH:-}" && -d "$presenter_root/.local/runtime/gstreamer-1.0" ]]; then
    export PRESENTER_GST_PLUGIN_PATH="$presenter_root/.local/runtime/gstreamer-1.0"
fi
presenter_target_dir="${CARGO_TARGET_DIR:-$presenter_root/target}"
if [[ "$presenter_target_dir" != /* ]]; then
    presenter_target_dir="$presenter_root/$presenter_target_dir"
fi
presenter_profile="${PRESENTER_PROFILE:-debug}"
case "$presenter_profile" in
    debug) presenter_cargo_profile=() ;;
    release) presenter_cargo_profile=(--release) ;;
    *) printf '%s\n' 'PRESENTER_PROFILE must be debug or release.' >&2; exit 2 ;;
esac
presenter_bin_dir="$presenter_target_dir/$presenter_profile"
presenter_missing=false
for presenter_binary in presenter presenter-runtime presenter-media-worker; do
    if [[ ! -x "$presenter_bin_dir/$presenter_binary" ]]; then
        presenter_missing=true
    fi
done
if [[ "$presenter_missing" == true || "${PRESENTER_REBUILD:-0}" == 1 ]]; then
    if ! command -v cargo >/dev/null 2>&1; then
        printf '%s\n' 'Rust/Cargo is required to build missing binaries. See packaging/README.md.' >&2
        exit 1
    fi
    cargo build --locked --workspace --bins "${presenter_cargo_profile[@]}"
fi
for presenter_binary in presenter presenter-runtime presenter-media-worker; do
    if [[ ! -x "$presenter_bin_dir/$presenter_binary" ]]; then
        printf 'Missing executable: %s\n' "$presenter_bin_dir/$presenter_binary" >&2
        exit 1
    fi
done
exec "$presenter_bin_dir/presenter" "$@"
