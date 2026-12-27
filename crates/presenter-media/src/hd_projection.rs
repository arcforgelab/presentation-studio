//! Optional fast path for a 16:9 4K AVC file displayed on 1080p outputs.
//! Read small fixed ISO BMFF headers only. Skip the entire mdat using seeks,
//! including large-size atoms, and fall back to native decoding on uncertainty.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

struct Boxes<R> {
    reader: R,
    remaining: usize,
}
#[derive(Clone, Copy)]
struct Block {
    start: u64,
    end: u64,
}
impl<R: Read + Seek> Boxes<R> {
    fn read<const N: usize>(&mut self, block: Block, off: u64) -> Option<[u8; N]> {
        let pos = block.start.checked_add(off)?;
        if pos.checked_add(N as u64)? > block.end {
            return None;
        }
        let mut buf = [0; N];
        self.reader.seek(SeekFrom::Start(pos)).ok()?;
        self.reader.read_exact(&mut buf).ok()?;
        Some(buf)
    }
    fn next(&mut self, parent: &mut Block) -> Option<([u8; 4], Block)> {
        self.remaining = self.remaining.checked_sub(1)?;
        let size = u32::from_be_bytes(self.read(*parent, 0)?);
        let kind = self.read(*parent, 4)?;
        let (header, length) = match size {
            0 => (8, parent.end - parent.start),
            1 => (16, u64::from_be_bytes(self.read(*parent, 8)?)),
            _ => (8, u64::from(size)),
        };
        let end = parent.start.checked_add(length)?;
        if length < header || end > parent.end {
            return None;
        }
        let child = Block {
            start: parent.start + header,
            end,
        };
        parent.start = end;
        Some((kind, child))
    }
    fn find(&mut self, mut parent: Block, name: &[u8; 4]) -> Option<Block> {
        while parent.start < parent.end {
            let (kind, b) = self.next(&mut parent)?;
            if kind == *name {
                return Some(b);
            }
        }
        None
    }
    fn probe(&mut self, bytes: u64) -> Option<bool> {
        let mut moov = self.find(
            Block {
                start: 0,
                end: bytes,
            },
            b"moov",
        )?;
        let mut video = false;
        while moov.start < moov.end {
            let (kind, track) = self.next(&mut moov)?;
            if kind != *b"trak" {
                continue;
            }
            let media = self.find(track, b"mdia")?;
            let handler = self.find(media, b"hdlr")?;
            if self.read::<4>(handler, 8)? != *b"vide" {
                continue;
            }
            if video {
                return Some(false);
            }
            let header = self.find(track, b"tkhd")?;
            let matrix = match self.read::<1>(header, 0)?[0] {
                0 => 40,
                1 => 52,
                _ => return None,
            };
            for (i, value) in [
                65536u32,
                0,
                0,
                0,
                65536,
                0,
                0,
                0,
                1 << 30,
                3840 << 16,
                2160 << 16,
            ]
            .iter()
            .enumerate()
            {
                if u32::from_be_bytes(self.read(header, matrix + i as u64 * 4)?) != *value {
                    return Some(false);
                }
            }
            let minf = self.find(media, b"minf")?;
            let stbl = self.find(minf, b"stbl")?;
            let mut stsd = self.find(stbl, b"stsd")?;
            if u32::from_be_bytes(self.read(stsd, 4)?) != 1 {
                return None;
            }
            stsd.start += 8;
            let (codec, description) = self.next(&mut stsd)?;
            if !matches!(&codec, b"avc1" | b"avc3")
                || u16::from_be_bytes(self.read(description, 24)?) != 3840
                || u16::from_be_bytes(self.read(description, 26)?) != 2160
            {
                return Some(false);
            }
            video = true;
        }
        Some(video)
    }
}
pub fn candidate(path: &Path) -> bool {
    let Ok(reader) = File::open(path) else {
        return false;
    };
    let Ok(info) = reader.metadata() else {
        return false;
    };
    if !info.is_file() {
        return false;
    }
    Boxes {
        reader,
        remaining: 1024,
    }
    .probe(info.len())
        == Some(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    fn atom(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [
            ((data.len() + 8) as u32).to_be_bytes().as_slice(),
            kind,
            data,
        ]
        .concat()
    }
    fn fixture(width: u32, rotated: bool) -> Vec<u8> {
        let mut header = vec![0u8; 84];
        for (i, v) in [
            if rotated { 0 } else { 65536u32 },
            0,
            0,
            0,
            65536,
            0,
            0,
            0,
            1 << 30,
            width << 16,
            2160 << 16,
        ]
        .iter()
        .enumerate()
        {
            header[40 + 4 * i..44 + 4 * i].copy_from_slice(&v.to_be_bytes());
        }
        let mut desc = vec![0u8; 28];
        desc[24..26].copy_from_slice(&3840u16.to_be_bytes());
        desc[26..28].copy_from_slice(&2160u16.to_be_bytes());
        let details = atom(
            b"stsd",
            &[vec![0, 0, 0, 0, 0, 0, 0, 1], atom(b"avc1", &desc)].concat(),
        );
        let hdlr = atom(b"hdlr", &[b"\0\0\0\0\0\0\0\0".as_slice(), b"vide"].concat());
        let media = atom(
            b"mdia",
            &[hdlr, atom(b"minf", &atom(b"stbl", &details))].concat(),
        );
        atom(
            b"moov",
            &atom(b"trak", &[atom(b"tkhd", &header), media].concat()),
        )
    }
    fn probe(bytes: &[u8]) -> Option<bool> {
        Boxes {
            reader: Cursor::new(bytes),
            remaining: 1024,
        }
        .probe(bytes.len() as u64)
    }
    #[test]
    fn only_plain_single_track_uhd_and_safe_boxes() {
        let original = fixture(3840, false);
        assert_eq!(probe(&original), Some(true));
        assert_eq!(probe(&fixture(1920, false)), Some(false));
        assert_eq!(probe(&fixture(3840, true)), Some(false));
        for i in 0..original.len() {
            assert_ne!(probe(&original[..i]), Some(true));
        }
        assert_eq!(
            probe(b"\0\0\0\x01moov\xff\xff\xff\xff\xff\xff\xff\xff"),
            None
        );
        assert_eq!(probe(b"\0\0\0\x04moov"), None);
    }
}
