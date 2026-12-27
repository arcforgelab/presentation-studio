# Ekkya Studio operator comparison

These two release binaries are isolated benchmark clients. Neither is linked into Ekkya Studio. The public crates used here are GPUI 0.3.0 with its Linux Wayland backend, and eframe/egui 0.36.2 with wgpu. Each client creates one 1500 × 880 window, renders the same six background images in a 20-card slide grid and a matching text list, selects a new card once a second and fetches the same live operator preview at a nominal 10 Hz. The native display engine and GStreamer worker are identical in each paired trial. The GPUI adapter accepts BGRA, so its pixel conversion is included in its process measurements.

Run at the repository root on a Linux machine with Rust, FFmpeg, GStreamer, KWin, a Vulkan driver and Python with Pillow and psutil. Substitute an existing GStreamer plugin directory for the local development path below. Set STUDIO_QA_GPU to intel or nvidia only when the matching Vulkan ICD is installed. The fallback is software rasterization.

```bash
cargo build --release --workspace --bins --locked
CARGO_TARGET_DIR="$PWD/target/operator-benchmark" cargo build --manifest-path benchmarks/operator/Cargo.toml --release --locked --features new,current --jobs 4
bash scripts/make_media_fixtures.sh artifacts/clips
STUDIO_QA_GPU=nvidia STUDIO_QA_WIDTH=3840 STUDIO_QA_HEIGHT=2160 python3 scripts/verify_virtual_displays.py python3 scripts/compare_operators.py --plugins .local/runtime/gstreamer-1.0 --clips artifacts/clips --output artifacts/operators --seconds 12 --rounds 2
STUDIO_QA_GPU=nvidia STUDIO_QA_WIDTH=3840 STUDIO_QA_HEIGHT=2160 python3 scripts/verify_virtual_displays.py python3 scripts/compare_operators.py --plugins .local/runtime/gstreamer-1.0 --clips artifacts/clips --output artifacts/operators-4k --seconds 12 --rounds 2 --cases long-uhd dual --with-audience
```

Each run requires a new output directory. The harness starts its own named runtime at a random loopback port, uses private sample files and avoids system proxies. It alternates framework order and writes each sample, PID, binary SHA-256, window dimensions, received previews, submitted video frames, CPU time and process PSS. A test failure or changed owner aborts the run. The operator frame counter measures framework callbacks. Rates are constrained by the preview polling cadence. Neither counter measures physical display scan-out, and no full GPUI editor is benchmarked.
