//! Bounded, local, process-independent RGBA frame transport.
//!
//! One decoder owns the write mapping. Readers take a nonblocking shared file lock,
//! so a decoder crash cannot expose a partial frame or stall an output window.
//! There is no per-frame serialization, allocation on the producer, or file reopening.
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

const MAGIC: &[u8; 8] = b"PRFRAME1";
const HEADER: usize = 64;
pub const MAX_WIDTH: u32 = 3840;
pub const MAX_HEIGHT: u32 = 2160;
pub const CAPACITY: usize = MAX_WIDTH as usize * MAX_HEIGHT as usize * 4;
const SLOT: usize = HEADER + CAPACITY;
const FILE_SIZE: usize = HEADER + 2 * SLOT;

#[derive(Debug, Clone)]
pub struct Frame {
    pub sequence: u64,
    pub width: u32,
    pub height: u32,
    pub timestamp_ns: u64,
    pub rgba: Vec<u8>,
}

pub struct FrameWriter {
    file: File,
    map: MmapMut,
    sequence: u64,
}
pub struct FrameReader {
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
        let length = checked_length(width, height)?;
        let row = width as usize * 4;
        let required = stride
            .checked_mul(height.saturating_sub(1) as usize)
            .and_then(|n| n.checked_add(row));
        if stride < row || required.is_none_or(|n| n > rgba.len()) {
            bail!("Invalid RGBA stride or incomplete payload");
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
        let payload = &mut self.map[offset + HEADER..offset + HEADER + length];
        for y in 0..height as usize {
            payload[y * row..(y + 1) * row].copy_from_slice(&rgba[y * stride..y * stride + row]);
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
            file,
            map,
            sequence: 0,
        })
    }

    /// Returns a completed new frame; a busy or unchanged channel returns `None`.
    /// Keep the previously returned frame when the worker exits or this returns None.
    pub fn latest(&mut self) -> Result<Option<Frame>> {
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
            let length = checked_length(width, height)?;
            let frame = Frame {
                sequence,
                width,
                height,
                timestamp_ns,
                rgba: self.map[offset + HEADER..offset + HEADER + length].to_vec(),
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
    fn bounded_frames_survive_producer_exit_and_unchanged_reads() {
        let path = path();
        let mut writer = FrameWriter::create(&path).unwrap();
        let mut reader = FrameReader::open(&path).unwrap();
        assert!(reader.latest().unwrap().is_none());
        writer.write(2, 1, 123, &[7; 8]).unwrap();
        drop(writer);
        let frame = reader.latest().unwrap().unwrap();
        assert_eq!((frame.width, frame.height, frame.timestamp_ns), (2, 1, 123));
        assert_eq!(frame.rgba, [7; 8]);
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
        assert_eq!(reader.latest().unwrap().unwrap().rgba, [8; 4]);
        drop(reader);
        std::fs::remove_file(path).unwrap();
    }
}
