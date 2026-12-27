# Isolated decoder and frame transport

`presenter-media-worker` is a separate GStreamer process. The show process never loads
a codec, and a decoder failure leaves the last accepted frame in the show renderer.

```sh
cargo build -p presenter-media
target/debug/presenter-media-worker --mmap /tmp/example.rgba --file /path/to/background.ogv --loop --mute
target/debug/presenter-media-worker --mmap /tmp/test.rgba --test-pattern
```

The mmap path must not exist. The worker creates it with owner-only permissions on
Unix and refuses to overwrite an existing channel. The supervising runtime removes
the channel after killing and reaping its worker. GStreamer must be installed with
the decoders needed for source builds. The installers include private plugin directories.

## Frame protocol v2

The file has a fixed size of `64 + 2 * (64 + 3840 * 2160 * 4)` bytes. The global
64-byte header begins with ASCII `PRFRAME2`. Byte 8 is an atomic active-slot selector,
0 or 1. Each slot has a 64-byte header followed by packed, row-major planes.

| Slot offset | Field |
|---|---|
| 0..8 | Little-endian u64 sequence number; 0 means not yet published |
| 8..12 | Little-endian u32 width |
| 12..16 | Little-endian u32 height |
| 16..24 | Little-endian u64 presentation timestamp in nanoseconds |
| 24 | 0 = RGBA, 1 = NV12, 2 = I420 |
| 25 | Matrix. 1 for BT.601, 2 for BT.709, 3 for BT.2020 |
| 26 | 1 for full range |
| 64.. | Tightly packed planes, with rounded-up half dimensions for chroma |

The sole producer takes an exclusive OS file lock, writes the **inactive** slot,
publishes its selector with a release atomic store, and releases the lock. Consumers
take a **nonblocking shared lock**, acquire-load the selector, validate metadata,
and copy only a changed complete frame. An unchanged or busy channel returns None.
Readers keep their last accepted frame. A worker killed during a write leaves the
previous published slot intact. Dimensions are bounded to 3840×2160.

The renderer uploads a new frame once per source for the audience windows. A background change can hold one outgoing texture during a dissolve. The shared-memory protocol uses bounded CPU copies. Each reader assigns a process-local stream identifier so a new clip at the same resolution can start a dissolve. This identifier does not change the slot format. Background, announcement and audio channels are independent. See [transport](../../docs/MEDIA-TRANSPORT.md) for controls and limits.

`cargo test -p presenter-media` covers completed frame transport, payload limits,
and an interrupted inactive-slot write.

## Local Arch development plugins

The development host has GStreamer 1.28.8-1 and FFmpeg 9.0.2-2, but initially lacked
`gst-plugins-good` and `gst-libav`. A local bundle can be prepared without administrator
access or changing installed packages:

```sh
python crates/presenter-media/scripts/prepare_arch_plugins.py
target/debug/presenter-runtime --gst-plugin-path "$PWD/.local/runtime/gstreamer-1.0"
```

The script pins the official Arch packages, refuses a different host GStreamer
version, verifies each SHA256 and detached signature against the installed trusted
pacman keyring, then extracts only plugin libraries into the ignored `.local/runtime/`
directory. It records verification in `.local/runtime/packages/verification.json`.
Optional plugins with missing host libraries are excluded from the active path.

| Official package | SHA256 |
|---|---|
| [gst-libav 1.28.8-1](https://archlinux.org/packages/extra/x86_64/gst-libav/) | `92b440cc9cdbcd89523c6b86af75256cbe4c8fcf5257f86bbff0a38dce31b7b0` |
| [gst-plugins-good 1.28.8-1](https://archlinux.org/packages/extra/x86_64/gst-plugins-good/) | `fbd6e5b7e8869764bb71cc74a0f701305c558407b7d756b6afa723f89bdfcc73` |

Both detached signatures verified as Jan Alexander Steffens (heftig), signing key
`83BC8889351B5DEBBB68416EB8AC08600F108CDF`. Official package metadata identifies
LGPL-2.1-or-later. This is a host-specific development setup; redistribution of the
complete runtime, codec dependencies, notices and source obligations remains a release
packaging task. It is not a cross-platform codec installer.

On 2026-10-18, `avdec_h264` and `qtdemux` loaded from this local bundle, and a real
1280×720 H.264/AAC MP4 decoded, looped past EOS, produced a PNG preview and retained
the last complete frame after its worker was killed. DV and WavPack plugins were
excluded because this host lacks `libdv.so.4` and `libwavpack.so.1`.
