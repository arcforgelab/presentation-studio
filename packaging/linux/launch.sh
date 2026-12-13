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
exec "$presenter_bundle_dir/bin/presenter" "$@"
