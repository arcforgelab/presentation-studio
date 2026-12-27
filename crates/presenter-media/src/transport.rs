//! Small bounded messages shared by the decoder and its supervisor.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Channel {
    #[default]
    Background,
    Announcements,
    Audio,
}
impl Channel {
    pub const ALL: [Self; 3] = [Self::Background, Self::Announcements, Self::Audio];
    pub fn transport(self) -> &'static str {
        match self {
            Self::Background => "/media/transport",
            Self::Audio => "/audio/transport",
            Self::Announcements => "/announcements/transport",
        }
    }
}

pub const MAX_TRANSPORT_LINE: usize = 8192;
pub const TRANSPORT_QUEUE_CAPACITY: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TransportStatus {
    pub media_id: Option<String>,
    pub available: bool,
    pub playing: bool,
    #[serde(default)]
    pub has_audio: bool,
    pub ended: bool,
    pub position_seconds: f64,
    pub duration_seconds: Option<f64>,
    /// Real GStreamer level-element readings. Empty means unavailable, never silence.
    pub audio_peak_db: Vec<f64>,
    pub audio_rms_db: Vec<f64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransportAction {
    Play,
    Pause,
    Seek { seconds: f64 },
    SeekRelative { seconds: f64 },
    GoToEnd { seconds_before: f64 },
}

impl TransportAction {
    pub fn validate(&self) -> Result<(), String> {
        let seconds = match self {
            Self::Play | Self::Pause => return Ok(()),
            Self::Seek { seconds } | Self::SeekRelative { seconds } => *seconds,
            Self::GoToEnd { seconds_before } => *seconds_before,
        };
        if !seconds.is_finite() || seconds.abs() > 31_536_000.0 {
            return Err("Transport time must be finite and within one year".into());
        }
        if matches!(self, Self::Seek { .. } | Self::GoToEnd { .. }) && seconds < 0.0 {
            return Err("Absolute position and remaining duration cannot be negative".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportRequest {
    pub media_id: String,
    #[serde(flatten)]
    pub action: TransportAction,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_nonfinite_and_unbounded_seeks() {
        for seconds in [f64::NAN, f64::INFINITY, -1.0, 31_536_001.0] {
            assert!(TransportAction::Seek { seconds }.validate().is_err());
        }
        assert!(
            TransportAction::SeekRelative { seconds: -15.0 }
                .validate()
                .is_ok()
        );
        assert!(
            TransportAction::GoToEnd {
                seconds_before: 10.0
            }
            .validate()
            .is_ok()
        );
    }
    #[test]
    fn control_request_has_explicit_asset_identity() {
        let request: TransportRequest =
            serde_json::from_str(r#"{"media_id":"clip","action":"seek_relative","seconds":-15}"#)
                .unwrap();
        assert_eq!(request.media_id, "clip");
        assert!(matches!(
            request.action,
            TransportAction::SeekRelative { seconds: -15.0 }
        ));
        assert!(serde_json::from_str::<TransportRequest>(r#"{"action":"pause"}"#).is_err());
    }
}
