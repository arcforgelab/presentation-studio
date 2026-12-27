//! Bounded, local, process-independent RGBA, NV12 and I420 frame transport.
//!
//! One decoder owns the write mapping. Readers take a nonblocking shared file lock,
//! so a decoder crash cannot expose a partial frame or stall an output window.
//! There is no per-frame serialization, allocation on the producer, or file reopening.
pub mod capture;
pub mod pcm;
pub mod transport;

use anyhow::{Context, Result, bail};
use fs2::FileExt;
use memmap2::{Mmap, MmapMut};
use std::{
    fs::{File, OpenOptions},
    io::ErrorKind,
    path::Path,
    sync::atomic::{AtomicU8, Ordering},
};

/// Apply the bundled GStreamer environment only in a child media process.
pub fn configure_decoder(
    command: &mut std::process::Command,
    plugin_path: Option<&Path>,
) -> Result<()> {
    // Resolve only the media tree that belongs to this executable. GStreamer
    // runs in a child, so no application-wide environment edits are necessary.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    if let Some(bin) = Path::new(command.get_program())
        .parent()
        .map(Path::to_owned)
    {
        #[cfg(target_os = "windows")]
        let root = bin.to_owned();
        #[cfg(target_os = "macos")]
        let root = bin.join("../Resources/Media");
        let plugins = root.join("lib/gstreamer-1.0");
        let scanner = root.join("libexec/gstreamer-1.0").join(if cfg!(windows) {
            "gst-plugin-scanner.exe"
        } else {
            "gst-plugin-scanner"
        });
        if scanner.is_file() && plugins.is_dir() {
            command
                .env("GST_PLUGIN_SCANNER_1_0", scanner)
                .env("GST_PLUGIN_SYSTEM_PATH_1_0", &plugins)
                .env("GST_PLUGIN_PATH_1_0", "")
                .env("GIO_MODULE_DIR", root.join("lib/gio/modules"));
            #[cfg(target_os = "windows")]
            {
                // Keep discovery of the bundled plugin set independent from
                // any system GStreamer installation. Respect explicit test
                // registries and never put a writable cache in Program Files.
                if std::env::var_os("GST_REGISTRY_1_0").is_none()
                    && std::env::var_os("GST_REGISTRY").is_none()
                    && let Some(local) = std::env::var_os("LOCALAPPDATA")
                {
                    let cache = Path::new(&local).join("Ekkya Studio").join("Cache");
                    if cache.is_absolute() && std::fs::create_dir_all(&cache).is_ok() {
                        command.env("GST_REGISTRY_1_0", cache.join("gstreamer-x64.bin"));
                    }
                }
                let mut paths = vec![bin.to_owned()];
                if let Some(current) = std::env::var_os("PATH") {
                    paths.extend(std::env::split_paths(&current));
                }
                command.env("PATH", std::env::join_paths(paths)?);
            }
        }
    }
    // Only the decoder and its plugin scanner need bundled media libraries.
    // The operator and renderer keep the host graphics/font stack unchanged.
    #[cfg(target_os = "linux")]
    if let Some(libraries) = std::env::var_os("PRESENTER_MEDIA_LIBRARY_PATH") {
        let mut paths = std::env::split_paths(&libraries).collect::<Vec<_>>();
        if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        command.env("LD_LIBRARY_PATH", std::env::join_paths(paths)?);
    }
    if let Some(scanner) = std::env::var_os("PRESENTER_GST_PLUGIN_SCANNER") {
        command
            .env("GST_PLUGIN_SCANNER", &scanner)
            .env("GST_PLUGIN_SCANNER_1_0", &scanner);
    }
    if let Some(path) = plugin_path {
        let mut paths = vec![path.to_owned()];
        if let Some(existing) = std::env::var_os("GST_PLUGIN_PATH_1_0") {
            paths.extend(std::env::split_paths(&existing));
        }
        command.env("GST_PLUGIN_PATH_1_0", std::env::join_paths(paths)?);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    Ok(())
}

const MAGIC: &[u8; 8] = b"PRFRAME2";
const HEADER: usize = 64;
pub const MAX_WIDTH: u32 = 3840;
pub const MAX_HEIGHT: u32 = 2160;
pub const CAPACITY: usize = MAX_WIDTH as usize * MAX_HEIGHT as usize * 4;
const SLOT: usize = HEADER + CAPACITY;
const FILE_SIZE: usize = HEADER + 2 * SLOT;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Rgba = 0,
    Nv12 = 1,
    I420 = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Format {
    pub layout: Layout,
    pub full: bool,
    pub matrix: u8,
}
impl Format {
    fn planes(self, width: u32, height: u32) -> [(usize, usize); 3] {
        let w = width as usize;
        let h = height as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        match self.layout {
            Layout::Rgba => [(w * 4, h), (0, 0), (0, 0)],
            Layout::Nv12 => [(w, h), (cw * 2, ch), (0, 0)],
            Layout::I420 => [(w, h), (cw, ch), (cw, ch)],
        }
    }
    pub fn length(self, w: u32, h: u32) -> Result<usize> {
        checked_length(w, h)?;
        Ok(self.planes(w, h).iter().map(|(row, rows)| row * rows).sum())
    }
    /// Luma coefficients for BT.601, BT.709 and BT.2020 non-constant luminance.
    pub fn coefficients(self) -> [f32; 2] {
        match self.matrix {
            1 => [0.299, 0.114],
            3 => [0.2627, 0.0593],
            _ => [0.2126, 0.0722],
        }
    }
}
#[derive(Debug, Clone)]
pub struct Frame {
    /// Process-local decoder identity. Not part of the shared channel format.
    pub stream_id: u64,
    pub format: Format,
    pub sequence: u64,
    pub width: u32,
    pub height: u32,
    pub timestamp_ns: u64,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new_stream_id() -> u64 {
        use std::sync::atomic::AtomicU64;
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        COUNTER.fetch_add(1, Ordering::Relaxed)
    }

    pub fn rgba_at(&self, x: u32, y: u32) -> [u8; 4] {
        let (w, h) = (self.width as usize, self.height as usize);
        let (x, y) = (x as usize, y as usize);
        let offset = y * w + x;
        if self.format.layout == Layout::Rgba {
            return self.data[offset * 4..offset * 4 + 4].try_into().unwrap();
        }
        let cw = w.div_ceil(2);
        let c = y / 2 * cw + x / 2;
        let (u, v) = if self.format.layout == Layout::Nv12 {
            (self.data[w * h + c * 2], self.data[w * h + c * 2 + 1])
        } else {
            (
                self.data[w * h + c],
                self.data[w * h + cw * h.div_ceil(2) + c],
            )
        };
        let full = self.format.full;
        let luma = (f32::from(self.data[offset]) - if full { 0. } else { 16. })
            / if full { 255. } else { 219. };
        let uv = |n: u8| (f32::from(n) - 128.) / if full { 255. } else { 224. };
        let [kr, kb] = self.format.coefficients();
        let red = luma + (2. - 2. * kr) * uv(v);
        let blue = luma + (2. - 2. * kb) * uv(u);
        let green = (luma - kr * red - kb * blue) / (1. - kr - kb);
        let byte = |n: f32| (255. * n).round().clamp(0., 255.) as u8;
        [byte(red), byte(green), byte(blue), 255]
    }
    /// Sample directly into the small operator image. Never allocate an
    /// intermediate full-frame RGBA buffer or downscale the whole source twice.
    pub fn preview(&self, w: u32, h: u32) -> Vec<u8> {
        let mut result = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            let sy = ((y as u64 * 2 + 1) * self.height as u64 / (2 * h as u64)) as u32;
            for x in 0..w {
                let sx = ((x as u64 * 2 + 1) * self.width as u64 / (2 * w as u64)) as u32;
                result.extend_from_slice(&self.rgba_at(sx, sy));
            }
        }
        result
    }
}

pub struct FrameWriter {
    file: File,
    map: MmapMut,
    sequence: u64,
}
pub struct FrameReader {
    stream_id: u64,
    file: File,
    map: Mmap,
    sequence: u64,
}

impl FrameWriter {
    /// Creates a new private channel. Refuses to overwrite another active channel.
    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(path).context("create frame channel")?;
        file.set_len(FILE_SIZE as u64)?;
        // The file has a fixed length for its entire lifetime. Every access to shared
        // data is protected by the OS lock, including across decoder processes.
        let mut map = unsafe { MmapMut::map_mut(&file)? };
        map[..8].copy_from_slice(MAGIC);
        Ok(Self {
            file,
            map,
            sequence: 0,
        })
    }

    pub fn write(
        &mut self,
        width: u32,
        height: u32,
        timestamp_ns: u64,
        rgba: &[u8],
    ) -> Result<u64> {
        let length = checked_length(width, height)?;
        if rgba.len() != length {
            bail!("RGBA payload length does not match dimensions");
        }
        self.write_strided(width, height, timestamp_ns, width as usize * 4, rgba)
    }

    /// Copies row-padded decoder memory directly into the inactive shared slot.
    pub fn write_strided(
        &mut self,
        width: u32,
        height: u32,
        timestamp_ns: u64,
        stride: usize,
        rgba: &[u8],
    ) -> Result<u64> {
        self.write_planes(
            width,
            height,
            timestamp_ns,
            Format::default(),
            &[(rgba, stride)],
        )
    }
    pub fn write_planes(
        &mut self,
        width: u32,
        height: u32,
        timestamp_ns: u64,
        format: Format,
        planes: &[(&[u8], usize)],
    ) -> Result<u64> {
        let length = format.length(width, height)?;
        let spec = format.planes(width, height);
        if planes.len() != spec.iter().filter(|(w, _)| *w > 0).count() || format.matrix > 3 {
            bail!("Invalid frame layout");
        }
        for ((data, stride), (row, rows)) in planes.iter().zip(spec) {
            if *stride < row
                || stride
                    .checked_mul(rows - 1)
                    .and_then(|n| n.checked_add(row))
                    .is_none_or(|n| n > data.len())
            {
                bail!("Invalid plane stride or incomplete frame");
            }
        }
        FileExt::lock_exclusive(&self.file)?;
        self.sequence = self.sequence.wrapping_add(1).max(1);
        // Write the inactive slot in full before publishing it. An abrupt process
        // exit releases the OS lock and leaves the previous active slot untouched.
        let active =
            unsafe { AtomicU8::from_ptr(self.map.as_mut_ptr().add(8)) }.load(Ordering::Acquire);
        let next = 1 - active.min(1);
        let offset = HEADER + next as usize * SLOT;
        self.map[offset..offset + 8].copy_from_slice(&self.sequence.to_le_bytes());
        self.map[offset + 8..offset + 12].copy_from_slice(&width.to_le_bytes());
        self.map[offset + 12..offset + 16].copy_from_slice(&height.to_le_bytes());
        self.map[offset + 16..offset + 24].copy_from_slice(&timestamp_ns.to_le_bytes());
        self.map[offset + 24] = format.layout as u8;
        self.map[offset + 25] = format.matrix;
        self.map[offset + 26] = u8::from(format.full);
        let payload = &mut self.map[offset + HEADER..offset + HEADER + length];
        let mut start = 0;
        for ((data, stride), (row, rows)) in planes.iter().zip(spec) {
            let dest = &mut payload[start..start + row * rows];
            if *stride == row {
                dest.copy_from_slice(&data[..row * rows]);
            } else {
                for y in 0..rows {
                    dest[y * row..(y + 1) * row]
                        .copy_from_slice(&data[y * stride..y * stride + row]);
                }
            }
            start += row * rows;
        }
        // Publish only after the complete payload. AtomicU8 is lock-free on the
        // supported desktop platforms, aligned at byte 8, and shared across processes.
        unsafe { AtomicU8::from_ptr(self.map.as_mut_ptr().add(8)) }.store(next, Ordering::Release);
        FileExt::unlock(&self.file)?;
        Ok(self.sequence)
    }
}

impl FrameReader {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = OpenOptions::new().read(true).open(path)?;
        if file.metadata()?.len() != FILE_SIZE as u64 {
            bail!("invalid frame channel size");
        }
        let map = unsafe { Mmap::map(&file)? };
        if &map[..8] != MAGIC {
            bail!("unsupported frame channel version");
        }
        Ok(Self {
            stream_id: Frame::new_stream_id(),
            file,
            map,
            sequence: 0,
        })
    }

    /// Returns a completed new frame; a busy or unchanged channel returns `None`.
    /// Keep the previously returned frame when the worker exits or this returns None.
    pub fn latest(&mut self) -> Result<Option<Frame>> {
        self.latest_reusing(&mut Vec::new())
    }
    pub fn latest_reusing(&mut self, spare: &mut Vec<u8>) -> Result<Option<Frame>> {
        match FileExt::try_lock_shared(&self.file) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        let result = (|| {
            let active = unsafe { AtomicU8::from_ptr(self.map.as_ptr().add(8).cast_mut()) }
                .load(Ordering::Acquire);
            if active > 1 {
                bail!("invalid frame slot");
            }
            let offset = HEADER + active as usize * SLOT;
            let sequence = u64::from_le_bytes(self.map[offset..offset + 8].try_into()?);
            if sequence == 0 || sequence == self.sequence {
                return Ok(None);
            }
            let width = u32::from_le_bytes(self.map[offset + 8..offset + 12].try_into()?);
            let height = u32::from_le_bytes(self.map[offset + 12..offset + 16].try_into()?);
            let timestamp_ns = u64::from_le_bytes(self.map[offset + 16..offset + 24].try_into()?);
            let layout = match self.map[offset + 24] {
                0 => Layout::Rgba,
                1 => Layout::Nv12,
                2 => Layout::I420,
                _ => bail!("unknown frame format"),
            };
            let format = Format {
                layout,
                full: self.map[offset + 26] != 0,
                matrix: self.map[offset + 25],
            };
            if format.matrix > 3 {
                bail!("unknown YUV matrix");
            }
            let length = format.length(width, height)?;
            spare.clear();
            spare.extend_from_slice(&self.map[offset + HEADER..offset + HEADER + length]);
            let frame = Frame {
                stream_id: self.stream_id,
                format,
                sequence,
                width,
                height,
                timestamp_ns,
                data: std::mem::take(spare),
            };
            self.sequence = sequence;
            Ok(Some(frame))
        })();
        FileExt::unlock(&self.file)?;
        result
    }
}

fn checked_length(width: u32, height: u32) -> Result<usize> {
    if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT {
        bail!("frame dimensions must be between 1×1 and {MAX_WIDTH}×{MAX_HEIGHT}");
    }
    Ok(width as usize * height as usize * 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    fn path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "presenter-frame-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    #[test]
    fn planar_odd_width_strides_invalid_rows_and_color_levels() {
        for layout in [Layout::Nv12, Layout::I420] {
            let file = path();
            let mut writer = FrameWriter::create(&file).unwrap();
            let mut reader = FrameReader::open(&file).unwrap();
            let format = Format {
                layout,
                full: false,
                matrix: 2,
            };
            let y = [16, 235, 16, 1, 16, 16, 16, 2, 16, 16, 235, 3];
            let chroma = [128; 8];
            let mut planes: Vec<(&[u8], usize)> = vec![(&y, 4)];
            assert!(writer.write_planes(3, 3, 10, format, &planes).is_err());
            if layout == Layout::Nv12 {
                planes.push((&chroma, 4));
            } else {
                planes.push((&chroma, 3));
                planes.push((&chroma, 3));
            }
            writer.write_planes(3, 3, 10, format, &planes).unwrap();
            let mut spare = Vec::with_capacity(64);
            let original = spare.as_ptr();
            let frame = reader.latest_reusing(&mut spare).unwrap().unwrap();
            assert_eq!(frame.data.as_ptr(), original);
            assert_eq!(frame.data.len(), 17);
            assert_eq!(frame.rgba_at(0, 0), [0, 0, 0, 255]);
            assert_eq!(frame.rgba_at(2, 2), [255; 4]);
            assert_eq!(frame.preview(3, 3)[4..8], [255; 4]);
            drop(reader);
            drop(writer);
            std::fs::remove_file(file).unwrap();
        }
    }
    #[test]
    fn bounded_frames_survive_producer_exit_and_unchanged_reads() {
        let path = path();
        let mut writer = FrameWriter::create(&path).unwrap();
        let mut reader = FrameReader::open(&path).unwrap();
        assert!(reader.latest().unwrap().is_none());
        writer.write(2, 1, 123, &[7; 8]).unwrap();
        drop(writer);
        let frame = reader.latest().unwrap().unwrap();
        assert_eq!((frame.width, frame.height, frame.timestamp_ns), (2, 1, 123));
        assert_eq!(frame.data, [7; 8]);
        assert!(reader.latest().unwrap().is_none());
        drop(reader);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn rejects_oversized_and_incomplete_payloads() {
        let path = path();
        let mut writer = FrameWriter::create(&path).unwrap();
        assert!(writer.write(MAX_WIDTH + 1, 1, 0, &[]).is_err());
        assert!(writer.write(2, 2, 0, &[1; 4]).is_err());
        drop(writer);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn incomplete_inactive_slot_never_replaces_published_frame() {
        let path = path();
        let mut writer = FrameWriter::create(&path).unwrap();
        writer.write(1, 1, 1, &[8; 4]).unwrap();
        let mut reader = FrameReader::open(&path).unwrap();
        let inactive = 1 - writer.map[8];
        let offset = HEADER + inactive as usize * SLOT;
        writer.map[offset..offset + 24].fill(255);
        drop(writer); // Represents a decoder exiting before publication.
        assert_eq!(reader.latest().unwrap().unwrap().data, [8; 4]);
        drop(reader);
        std::fs::remove_file(path).unwrap();
    }
}
