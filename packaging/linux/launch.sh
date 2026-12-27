#!/usr/bin/env sh
set -eu
presenter_bundle_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
if [ -d "$presenter_bundle_dir/runtime/gstreamer-1.0" ]; then
    : "${PRESENTER_GST_PLUGIN_PATH:=$presenter_bundle_dir/runtime/gstreamer-1.0}"
    export PRESENTER_GST_PLUGIN_PATH
fi
if [ -d "$presenter_bundle_dir/runtime/lib" ]; then
    : "${PRESENTER_MEDIA_LIBRARY_PATH:=$presenter_bundle_dir/runtime/lib}"
    export PRESENTER_MEDIA_LIBRARY_PATH
fi
if [ -x "$presenter_bundle_dir/runtime/gst-plugin-scanner" ]; then
    : "${PRESENTER_GST_PLUGIN_SCANNER:=$presenter_bundle_dir/runtime/gst-plugin-scanner}"
    export PRESENTER_GST_PLUGIN_SCANNER
fi
# On hybrid notebooks with an external card, round-tripping every frame
# through the removable PCIe link can be slower than using the internal GPU.
# This affects only this launch. Preserve explicit driver and decoder choices.
presenter_integrated=false
presenter_external=false
for presenter_card in /sys/class/drm/card[0-9]*/device; do
    [ -r "$presenter_card/vendor" ] || continue
    [ -r "$presenter_card/boot_vga" ] || continue
    if [ "$(cat "$presenter_card/vendor")" = 0x8086 ] && [ "$(cat "$presenter_card/boot_vga")" = 1 ]; then
        presenter_integrated=true
    fi
    if [ -r "$presenter_card/removable" ] && [ "$(cat "$presenter_card/removable")" = removable ]; then
        presenter_external=true
    fi
done
if "$presenter_integrated" && "$presenter_external" && [ -z "${WGPU_POWER_PREF:-}${VK_DRIVER_FILES:-}${VK_ICD_FILENAMES:-}${DRI_PRIME:-}" ]; then
    export WGPU_POWER_PREF=low
    if [ -f "${PRESENTER_GST_PLUGIN_PATH:-/nonexistent}/libgstva.so" ] && [ -z "${GST_PLUGIN_FEATURE_RANK:-}" ]; then
        export GST_PLUGIN_FEATURE_RANK="vah264dec:MAX,vah265dec:MAX"
        : "${EKKYA_VA_SCALE:=auto}"
        export EKKYA_VA_SCALE
    fi
fi
exec "$presenter_bundle_dir/bin/presenter" "$@"
