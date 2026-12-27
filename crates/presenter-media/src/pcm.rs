//! Single-producer stereo ring for recording the program mix. A busy recorder
//! drops samples, never blocks a decoder. The reader can join mid-playback.
use fs2::FileExt;
use memmap2::{Mmap, MmapMut};
use std::{
    fs::{File, OpenOptions},
    io::Result,
    path::Path,
};
const CAPACITY: usize = super::capture::AUDIO_HZ * 8 / 2;
const OFFSET: usize = 64;
pub struct Writer {
    file: File,
    map: MmapMut,
}
pub struct Reader {
    file: File,
    map: Mmap,
    position: Option<u64>,
}
impl Reader {
    pub fn create(path: &Path) -> Result<Self> {
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true).read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let file = opts.open(path)?;
        file.set_len((OFFSET + CAPACITY) as u64)?;
        // The fixed-size file is private to the session. Both mappings access
        // the payload and cursor only while holding the corresponding OS lock.
        let map = unsafe { Mmap::map(&file)? };
        Ok(Self {
            file,
            map,
            position: None,
        })
    }
    pub fn drain(&mut self) -> Vec<f32> {
        if FileExt::try_lock_shared(&self.file).is_err() {
            return vec![];
        }
        let end = u64::from_le_bytes(self.map[..8].try_into().unwrap()) / 8 * 8;
        let mut start = self
            .position
            .unwrap_or(end)
            .min(end)
            .max(end.saturating_sub(CAPACITY as u64));
        let mut out = Vec::with_capacity(((end - start) / 4) as usize);
        while start < end {
            let pos = OFFSET + (start % CAPACITY as u64) as usize;
            let sample = f32::from_le_bytes(self.map[pos..pos + 4].try_into().unwrap());
            out.push(if sample.is_finite() {
                sample.clamp(-1., 1.)
            } else {
                0.
            });
            start += 4;
        }
        self.position = Some(end);
        let _ = FileExt::unlock(&self.file);
        out
    }
}
impl Writer {
    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        if file.metadata()?.len() != (OFFSET + CAPACITY) as u64 {
            return Err(std::io::Error::other("Invalid audio ring size"));
        }
        // Created by Reader, never resized during the session.
        let map = unsafe { MmapMut::map_mut(&file)? };
        Ok(Self { file, map })
    }
    pub fn write(&mut self, data: &[u8]) {
        if !data.len().is_multiple_of(8) || FileExt::try_lock_exclusive(&self.file).is_err() {
            return;
        }
        let mut position = u64::from_le_bytes(self.map[..8].try_into().unwrap());
        let mut data = &data[data.len().saturating_sub(CAPACITY)..];
        while !data.is_empty() {
            let pos = (position % CAPACITY as u64) as usize;
            let n = (CAPACITY - pos).min(data.len());
            self.map[OFFSET + pos..OFFSET + pos + n].copy_from_slice(&data[..n]);
            position = position.wrapping_add(n as u64);
            data = &data[n..];
        }
        self.map[..8].copy_from_slice(&position.to_le_bytes());
        let _ = FileExt::unlock(&self.file);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_ring_wraps_and_skips_previous_session() {
        let d = std::env::temp_dir().join(format!("studio-pcm-{}", std::process::id()));
        let mut reader = Reader::create(&d).unwrap();
        let mut writer = Writer::open(&d).unwrap();
        let samples = [0.25f32, -0.5].map(f32::to_le_bytes).concat();
        writer.write(&samples);
        assert!(reader.drain().is_empty());
        writer.write(&samples.repeat(CAPACITY / 8 + 10));
        let read = reader.drain();
        assert_eq!(read.len(), CAPACITY / 4);
        assert_eq!(&read[read.len() - 2..], &[0.25, -0.5]);
        assert!(reader.drain().is_empty());
        drop(reader);
        drop(writer);
        std::fs::remove_file(d).unwrap();
    }
}
