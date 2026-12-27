//! Capture settings exchanged only over the local process pipes. Never save
//! connection details or stream keys in the show catalog or operator layouts.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    #[default]
    H264,
    H265,
    Proxy,
    Lt,
    Standard,
    Hq,
    Hap,
    HapAlpha,
    HapQ,
}
impl Codec {
    pub const ALL: [Codec; 9] = [
        Self::Proxy,
        Self::Lt,
        Self::Standard,
        Self::Hq,
        Self::H264,
        Self::H265,
        Self::Hap,
        Self::HapAlpha,
        Self::HapQ,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::H265 => "H.265",
            Self::Proxy => "Apple 422 · apco",
            Self::Lt => "Apple 422 LT · apcs",
            Self::Standard => "Apple 422 · apcn",
            Self::Hq => "Apple 422 HQ · apch",
            Self::Hap => "HAP",
            Self::HapAlpha => "HAP Alpha",
            Self::HapQ => "HAP Q",
        }
    }
    pub fn supported(self) -> bool {
        !matches!(self, Self::Hap | Self::HapAlpha | Self::HapQ)
    }
    pub fn extension(self) -> &'static str {
        if matches!(self, Self::H264 | Self::H265) {
            "mp4"
        } else {
            "mov"
        }
    }
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    #[default]
    Disk,
    Rtmp,
    Resi,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CaptureSpec {
    pub source: String,
    pub directory: PathBuf,
    pub codec: Codec,
    pub target: Destination,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
    pub local_copy: bool,
    pub audio: [[bool; 2]; 2],
}
impl Default for CaptureSpec {
    fn default() -> Self {
        Self {
            source: String::new(),
            directory: PathBuf::new(),
            codec: Codec::H264,
            target: Destination::Disk,
            width: 1280,
            height: 720,
            fps: 30,
            kbps: 10000,
            local_copy: false,
            audio: [[true, false], [false, true]],
        }
    }
}
#[derive(Serialize, Deserialize)]
pub struct CaptureRequest {
    pub spec: CaptureSpec,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub key: String,
}
impl CaptureRequest {
    pub fn validate(&self) -> anyhow::Result<()> {
        use anyhow::ensure;
        let s = &self.spec;
        ensure!(
            !s.source.is_empty() && s.source.len() <= 256,
            "Select a source screen"
        );
        ensure!(
            (160..=3840).contains(&s.width)
                && (90..=2160).contains(&s.height)
                && s.width.is_multiple_of(2)
                && s.height.is_multiple_of(2)
                && (1..=60).contains(&s.fps)
                && (128..=120000).contains(&s.kbps),
            "Invalid capture resolution, frame rate or bitrate"
        );
        ensure!(s.codec.supported(), "Encoder unavailable in this build");
        ensure!(s.target != Destination::Resi, "Resi connector unavailable");
        if s.target == Destination::Rtmp {
            ensure!(s.codec == Codec::H264, "RTMP requires H.264");
            let url = self
                .address
                .strip_prefix("rtmps://")
                .or_else(|| self.address.strip_prefix("rtmp://"))
                .unwrap_or_default();
            ensure!(
                url.split_once('/')
                    .is_some_and(|(host, path)| !host.is_empty()
                        && !host.contains('@')
                        && !path.trim_matches('/').is_empty())
                    && self.address.len() <= 2048
                    && !self
                        .address
                        .chars()
                        .any(|c| c.is_whitespace() || c.is_control())
                    && !self.key.is_empty()
                    && self.key.len() <= 2048
                    && !self
                        .key
                        .chars()
                        .any(|c| c.is_control() || c.is_whitespace()),
                "Enter a valid RTMP application URL and stream key"
            );
        }
        if s.target == Destination::Disk || s.local_copy {
            ensure!(
                s.directory.is_absolute() && s.directory.is_dir(),
                "Choose an existing recording directory"
            );
        }
        Ok(())
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureStatus {
    pub running: bool,
    pub finishing: bool,
    pub frames: u64,
    pub repeated: u64,
    pub error: Option<String>,
    pub path: Option<PathBuf>,
    pub source: String,
    pub streamed: bool,
}
pub const AUDIO_HZ: usize = 48000;
/// Single-byte response on the private --encode-ready pipe. Only sent after
/// the child has loaded its plugins and accepted the capture configuration.
pub const ENCODER_READY: u8 = b'R';
/// Each packet carries the newest image (or an explicit repeat) and one
/// frame's worth of interleaved stereo F32LE, bounded by the capture rate.
pub fn samples(n: u64, fps: u32) -> usize {
    let i = n % (fps as u64);
    ((i + 1) * AUDIO_HZ as u64 / fps as u64 - i * AUDIO_HZ as u64 / fps as u64) as usize
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_audio_alignment_even_at_non_divisor_frame_rates() {
        for fps in 1..=60 {
            assert_eq!(
                (0..u64::from(fps)).map(|n| samples(n, fps)).sum::<usize>(),
                AUDIO_HZ
            );
        }
    }
    #[test]
    fn validate_capture_before_any_output_is_created() {
        let mut req = CaptureRequest {
            spec: CaptureSpec {
                source: "screen".into(),
                target: Destination::Rtmp,
                ..Default::default()
            },
            address: "file:///tmp/a".into(),
            key: "test".into(),
        };
        assert!(req.validate().is_err());
        req.address = "rtmps://127.0.0.1/app".into();
        req.validate().unwrap();
        req.spec.width = 3841;
        assert!(req.validate().is_err());
        req.spec.width = 3840;
        req.spec.target = Destination::Resi;
        assert!(req.validate().is_err());
    }
}
