//! Non-destructive per-cue media settings. Geometry is shared by thumbnails,
//! slide export, the operator preview, windowed outputs and the recorder.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaScale {
    #[default]
    Fit,
    Fill,
    Stretch,
    Blur,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAlignment {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}
impl MediaAlignment {
    fn anchor(self) -> [f32; 2] {
        use MediaAlignment::*;
        let x = match self {
            TopLeft | Left | BottomLeft => 0.,
            TopRight | Right | BottomRight => 1.,
            _ => 0.5,
        };
        let y = match self {
            TopLeft | Top | TopRight => 0.,
            BottomLeft | Bottom | BottomRight => 1.,
            _ => 0.5,
        };
        [x, y]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaRotation {
    #[default]
    R0,
    R90,
    R180,
    R270,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaNext {
    #[default]
    None,
    Next,
    Random,
    First,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaRetrigger {
    #[default]
    Automatic,
    Always,
    Never,
}
impl MediaRetrigger {
    fn automatic(&self) -> bool {
        *self == Self::Automatic
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaEnd {
    #[default]
    Hold,
    Black,
    Clear,
    FadeBlack,
    FadeClear,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaCrop {
    pub top: u32,
    pub left: u32,
    pub right: u32,
    pub bottom: u32,
    /// Native size at edit time. Preview and downsampled decoders must use
    /// the same normalised crop as an unscaled source.
    pub source_width: u32,
    pub source_height: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaEffects {
    pub brightness: i16,
    pub contrast: i16,
    pub saturation: i16,
    pub invert: bool,
}

impl MediaEffects {
    /// sRGB controls in percent, matching the output shader. Alpha is untouched.
    pub fn apply(self, rgb: [u8; 3]) -> [u8; 3] {
        let rgb = rgb.map(|v| f32::from(v) / 255.);
        let luma = rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
        rgb.map(|c| {
            let saturated = c + (c - luma) * f32::from(self.saturation.clamp(-100, 100)) * 0.01;
            let c = (saturated - 0.5) * (1.0 + f32::from(self.contrast.clamp(-100, 100)) * 0.01)
                + 0.5
                + f32::from(self.brightness.clamp(-100, 100)) * 0.01;
            ((if self.invert { 1. - c } else { c }).clamp(0., 1.) * 255.).round() as u8
        })
    }
}

/// Routes one file channel to zero or more internal channels. Output bit
/// zero is channel 1. A cleared row is an intentional silent route.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaAudioChannel {
    pub gain_db: i16,
    pub outputs: u8,
    pub muted: bool,
    pub solo: bool,
}

/// A clip never owns a physical device. Its matrix feeds the selected output
/// mix, so a stored cue can be played with a different device on another host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaAudio {
    pub ramp_in_ms: u32,
    pub ramp_out_ms: u32,
    /// An explicit 1:1 assignment can differ from the automatic downmix.
    pub manual_mapping: bool,
    pub channels: [MediaAudioChannel; 8],
}
impl Default for MediaAudio {
    fn default() -> Self {
        Self {
            ramp_in_ms: 0,
            ramp_out_ms: 0,
            manual_mapping: false,
            channels: std::array::from_fn(|i| MediaAudioChannel {
                outputs: 1 << i,
                ..Default::default()
            }),
        }
    }
}
impl MediaAudio {
    pub fn has_custom_channels(&self) -> bool {
        self.manual_mapping || self.channels != Self::default().channels
    }
    pub fn automatic_mapping(&self) -> bool {
        !self.manual_mapping
            && self
                .channels
                .iter()
                .enumerate()
                .all(|(i, c)| c.outputs == (1 << i))
    }
    /// Display and edit the mono/stereo fallback actually heard with automatic
    /// mixing. Editing a single crosspoint freezes the rest of that mapping.
    pub fn output_mask(&self, input: usize, inputs: usize, outputs: usize) -> u8 {
        if input >= inputs || input >= self.channels.len() {
            return 0;
        }
        if self.automatic_mapping() {
            match (inputs, outputs) {
                (1, 2) => return 3,
                (2, 1) => return 1,
                _ => {}
            }
        }
        self.channels[input].outputs
    }
    pub fn map_channel(&mut self, input: usize, output: usize, inputs: usize, outputs: usize) {
        if input >= inputs.min(8) || output >= outputs.min(8) {
            return;
        }
        if self.automatic_mapping() {
            let auto = *self;
            for (i, channel) in self.channels.iter_mut().take(inputs).enumerate() {
                channel.outputs = auto.output_mask(i, inputs, outputs);
            }
        }
        self.manual_mapping = true;
        self.channels[input].outputs ^= 1 << output;
    }
    pub fn reset_mapping(&mut self, automatic: bool) {
        self.manual_mapping = !automatic;
        for (index, channel) in self.channels.iter_mut().enumerate() {
            channel.outputs = if automatic { 1 << index } else { 0 };
        }
    }
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.ramp_in_ms > 60_000
            || self.ramp_out_ms > 60_000
            || self
                .channels
                .iter()
                .any(|source| !(-60..=12).contains(&source.gain_db))
        {
            return Err("Invalid media channel level or fade time".into());
        }
        Ok(())
    }
    /// Linear amplitudes indexed as [internal output][file input]. A saved
    /// solo on a channel absent from the replacement file must not silence it.
    pub fn coefficients(self, inputs: usize, outputs: usize) -> Vec<Vec<f32>> {
        let channels = &self.channels[..inputs.min(self.channels.len())];
        let solo = channels.iter().any(|channel| channel.solo);
        let scale = if self.automatic_mapping() && (inputs, outputs) == (2, 1) {
            0.5
        } else {
            1.0
        };
        (0..outputs.min(8))
            .map(|out| {
                channels
                    .iter()
                    .enumerate()
                    .map(|(input, channel)| {
                        if channel.muted
                            || (solo && !channel.solo)
                            || self.output_mask(input, inputs, outputs) & (1 << out) == 0
                        {
                            0.
                        } else {
                            scale * 10_f32.powf(f32::from(channel.gain_db.clamp(-60, 12)) / 20.)
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaPresentation {
    pub scale: MediaScale,
    pub align: MediaAlignment,
    pub flip_x: bool,
    pub flip_y: bool,
    pub rotation: MediaRotation,
    pub crop: Option<MediaCrop>,
    pub effects: MediaEffects,
    pub foreground: bool,
    /// None inherits the current media transition. Some(0) forces a cut.
    pub transition_ms: Option<u32>,
    pub duration_ms: u32,
    pub delay_ms: u32,
    pub next: MediaNext,
    #[serde(skip_serializing_if = "MediaRetrigger::automatic")]
    pub retrigger: MediaRetrigger,
    pub end: MediaEnd,
    pub in_ms: u32,
    pub out_ms: Option<u32>,
    pub rate_percent: u16,
    /// Applied in addition to the selected routing mix.
    pub gain_db: i16,
    #[serde(skip_serializing_if = "MediaAudio::is_default")]
    pub audio: MediaAudio,
    /// Optional thumbnail position on the source clock. Playback and image
    /// exports always start at in_ms, even when a custom poster is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster_ms: Option<u32>,
}
impl Default for MediaPresentation {
    fn default() -> Self {
        Self {
            scale: MediaScale::Fit,
            align: MediaAlignment::Center,
            flip_x: false,
            flip_y: false,
            rotation: MediaRotation::R0,
            crop: None,
            effects: Default::default(),
            foreground: false,
            transition_ms: None,
            duration_ms: 0,
            delay_ms: 0,
            next: MediaNext::None,
            retrigger: MediaRetrigger::Automatic,
            end: MediaEnd::Hold,
            in_ms: 0,
            out_ms: None,
            rate_percent: 100,
            gain_db: 0,
            audio: MediaAudio::default(),
            poster_ms: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaLayout {
    /// Left, top, right and bottom relative to the top left of the destination.
    pub rect: [f32; 4],
    /// Source coordinates for the top left, top right, bottom right, bottom left.
    pub uv: [[f32; 2]; 4],
}

/// Markers stay anchored to the original source when a trim or rate changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackMarker {
    pub id: String,
    pub name: String,
    pub color: crate::Color,
    pub source_ms: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<crate::SlideAction>,
}
impl crate::MediaAsset {
    pub fn validate_playback(&self) -> Result<(), String> {
        self.presentation.validate()?;
        if self.markers.is_empty() {
            return Ok(());
        }
        if self.kind == crate::MediaKind::Image || self.markers.len() > 1024 {
            return Err("Invalid media marker count or source".into());
        }
        let mut unique = std::collections::HashSet::new();
        for marker in &self.markers {
            if marker.id.is_empty()
                || marker.id.len() > 256
                || marker.name.len() > 1024
                || !unique.insert(&marker.id)
                || marker.actions.len() > 32
                || !marker.actions.iter().all(crate::SlideAction::valid)
            {
                return Err("Invalid media marker or action".into());
            }
        }
        Ok(())
    }
}

impl crate::MediaImportOptions {
    /// Resolve the import preset once. Reopening a document must never change
    /// a randomly assigned still duration or old cues when preferences change.
    pub fn presentation(self, kind: &crate::MediaKind, random: u32) -> MediaPresentation {
        use crate::MediaKind;
        if *kind == MediaKind::Audio {
            return MediaPresentation {
                next: if self.audio_playback == 2 {
                    MediaNext::Next
                } else {
                    MediaNext::None
                },
                ..Default::default()
            };
        }
        let i = usize::from(*kind == MediaKind::Video);
        let foreground = self.foreground[i];
        // Scaling preferences are indexed by layer (foreground first), not kind.
        let scale = match self.scaling[usize::from(!foreground)] {
            1 => MediaScale::Fill,
            2 => MediaScale::Stretch,
            3 => MediaScale::Blur,
            _ => MediaScale::Fit,
        };
        let duration_ms = if *kind == MediaKind::Image {
            let [start, end] = self.duration_seconds.map(|n| n.clamp(1, 86400));
            match self.duration_mode {
                1 => start * 1000,
                2 => (start.min(end) + random % (start.abs_diff(end) + 1)) * 1000,
                _ => 0,
            }
        } else {
            0
        };
        let next = if self.loops(kind) || (*kind == MediaKind::Image && duration_ms == 0) {
            MediaNext::None
        } else {
            match self.next[i] {
                1 => MediaNext::Next,
                2 => MediaNext::Random,
                _ => MediaNext::None,
            }
        };
        let end = if *kind == MediaKind::Video {
            match self.video_end {
                1 => MediaEnd::Black,
                2 => MediaEnd::Clear,
                3 => MediaEnd::FadeBlack,
                4 => MediaEnd::FadeClear,
                _ => MediaEnd::Hold,
            }
        } else {
            MediaEnd::Hold
        };
        MediaPresentation {
            foreground,
            scale,
            duration_ms,
            next,
            end,
            ..Default::default()
        }
    }
}

impl MediaPresentation {
    pub fn source_ms(self, seconds: f64) -> u32 {
        let offset =
            (seconds.max(0.) * 10. * f64::from(self.rate_percent.clamp(25, 400))).round() as u32;
        self.in_ms
            .saturating_add(offset)
            .min(self.out_ms.unwrap_or(u32::MAX).max(self.in_ms))
    }
    pub fn elapsed_seconds(self, source_ms: u32) -> f64 {
        f64::from(source_ms.saturating_sub(self.in_ms))
            / (10. * f64::from(self.rate_percent.clamp(25, 400)))
    }
    pub fn contains_time(self, source_ms: u32) -> bool {
        source_ms >= self.in_ms && self.out_ms.is_none_or(|end| source_ms < end)
    }
    pub fn validate(&self) -> Result<(), String> {
        self.audio.validate()?;
        if !(-60..=12).contains(&self.gain_db)
            || !(25..=400).contains(&self.rate_percent)
            || self.out_ms.is_some_and(|out| out <= self.in_ms)
            || self.transition_ms.is_some_and(|ms| ms > 60_000)
            || self.delay_ms > 86_400_000
            || self.duration_ms > 86_400_000
        {
            return Err("Invalid media playback range, rate or timing".into());
        }
        if [
            self.effects.brightness,
            self.effects.contrast,
            self.effects.saturation,
        ]
        .into_iter()
        .any(|v| !(-100..=100).contains(&v))
        {
            return Err("Invalid media effect value".into());
        }
        if let Some(c) = self.crop {
            for (source, a, b) in [
                (c.source_width, c.left, c.right),
                (c.source_height, c.top, c.bottom),
            ] {
                if source > 65_536
                    || a.checked_add(b)
                        .is_none_or(|v| v >= if source == 0 { 65_536 } else { source })
                {
                    return Err("Media crop must retain at least one pixel".into());
                }
            }
        }
        Ok(())
    }
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Crop in source pixels, rotate clockwise, then mirror and align in
    /// screen coordinates. Fill clips UVs, never the viewport of another layer.
    pub fn layout(self, source: [u32; 2], target: [f32; 2]) -> MediaLayout {
        let [sw, sh] = source.map(|v| v.max(1) as f32);
        let [tw, th] = target.map(|v| if v.is_finite() { v.max(0.001) } else { 1. });
        let crop = self.crop.unwrap_or_default();
        let axis = |dimension: u32, fallback: f32, before: u32, after: u32| {
            let n = if dimension == 0 {
                fallback
            } else {
                dimension as f32
            }
            .clamp(1., 65_536.);
            let start = (before as f32).min(n - 1.);
            let end = (n - after as f32).max(start + 1.);
            [start / n, (end - start) / n]
        };
        let [u, du] = axis(crop.source_width, sw, crop.left, crop.right);
        let [v, dv] = axis(crop.source_height, sh, crop.top, crop.bottom);
        let (w, h) = match self.rotation {
            MediaRotation::R0 | MediaRotation::R180 => (du * sw, dv * sh),
            _ => (dv * sh, du * sw),
        };
        let [ax, ay] = self.align.anchor();
        let mut rect = [0., 0., tw, th];
        let (mut left, mut top, mut width, mut height) = (0., 0., 1., 1.);
        match self.scale {
            MediaScale::Fit | MediaScale::Blur => {
                let k = (tw / w).min(th / h);
                let (x, y) = ((tw - w * k).max(0.) * ax, (th - h * k).max(0.) * ay);
                rect = [x, y, (x + w * k).min(tw), (y + h * k).min(th)];
            }
            MediaScale::Fill => {
                let k = (tw / w).max(th / h);
                width = (tw / (k * w)).min(1.);
                height = (th / (k * h)).min(1.);
                left = (1. - width) * ax;
                top = (1. - height) * ay;
            }
            MediaScale::Stretch => {}
        }
        let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[x, y]| {
            let x = left + x * width;
            let y = top + y * height;
            let x = if self.flip_x { 1. - x } else { x };
            let y = if self.flip_y { 1. - y } else { y };
            let (a, b) = match self.rotation {
                MediaRotation::R0 => (x, y),
                MediaRotation::R90 => (y, 1. - x),
                MediaRotation::R180 => (1. - x, 1. - y),
                MediaRotation::R270 => (1. - y, x),
            };
            [(u + a * du).clamp(0., 1.), (v + b * dv).clamp(0., 1.)]
        });
        MediaLayout { rect, uv }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_settings_apply_by_kind_and_layer_and_keep_random_time_stable() {
        use crate::{MediaImportOptions, MediaKind::*};
        let settings = MediaImportOptions {
            scaling: [3, 1],
            foreground: [false, true],
            duration_mode: 2,
            duration_seconds: [5, 8],
            next: [2, 1],
            video_loop: false,
            video_end: 4,
            audio_playback: 2,
        };
        let photo = settings.presentation(&Image, 6);
        let clip = settings.presentation(&Video, 0);
        assert_eq!(
            (photo.scale, photo.next, photo.duration_ms),
            (MediaScale::Fill, MediaNext::Random, 7000)
        );
        assert_eq!(
            (clip.foreground, clip.scale, clip.next, clip.end),
            (true, MediaScale::Blur, MediaNext::Next, MediaEnd::FadeClear)
        );
        assert_eq!(settings.presentation(&Audio, 0).next, MediaNext::Next);
        assert_eq!(
            serde_json::from_str::<MediaPresentation>(&serde_json::to_string(&photo).unwrap())
                .unwrap(),
            photo
        );
    }
    #[test]
    fn invalid_clip_and_crop_are_rejected_on_import_and_before_cueing() {
        use crate::{Command, LiveState, MediaAsset, MediaKind, Workspace};
        let mut asset = MediaAsset {
            markers: Vec::new(),
            id: "A".into(),
            name: "Clip".into(),
            kind: MediaKind::Video,
            path: "video.mp4".into(),
            muted: false,
            looping: false,
            presentation: Default::default(),
        };
        for presentation in [
            MediaPresentation {
                rate_percent: 0,
                ..Default::default()
            },
            MediaPresentation {
                in_ms: 1000,
                out_ms: Some(500),
                ..Default::default()
            },
            MediaPresentation {
                crop: Some(MediaCrop {
                    left: 100,
                    right: 20,
                    source_width: 120,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MediaPresentation {
                effects: MediaEffects {
                    contrast: -101,
                    ..Default::default()
                },
                ..Default::default()
            },
        ] {
            asset.presentation = presentation;
            let workspace = Workspace {
                media: vec![asset.clone()],
                ..Default::default()
            };
            assert!(workspace.validate().is_err());
            let mut live = LiveState::default();
            assert!(
                live.apply(Command::SetMedia {
                    media: Some(asset.clone())
                })
                .is_err()
            );
            assert!(live.media.is_none());
            assert_eq!(live.revision, 0);
        }
    }
    #[test]
    fn old_media_documents_keep_their_bytes_and_settings_round_trip() {
        let json =
            r#"{"id":"a","name":"A","path":"a.mov","kind":"video","looping":false,"muted":false}"#;
        let mut asset: crate::MediaAsset = serde_json::from_str(json).unwrap();
        assert!(asset.presentation.is_default());
        assert_eq!(serde_json::to_string(&asset).unwrap(), json);
        asset.presentation.scale = MediaScale::Fill;
        asset.presentation.transition_ms = Some(0);
        asset.presentation.rotation = MediaRotation::R270;
        asset.presentation.effects.invert = true;
        asset.presentation.retrigger = MediaRetrigger::Never;
        asset.presentation.audio.ramp_in_ms = 250;
        asset.presentation.audio.ramp_out_ms = 2100;
        asset.presentation.audio.channels[0].gain_db = -9;
        asset.presentation.audio.map_channel(0, 1, 2, 2);
        let encoded = serde_json::to_vec(&asset).unwrap();
        assert_eq!(
            serde_json::from_slice::<crate::MediaAsset>(&encoded).unwrap(),
            asset
        );
    }

    #[test]
    fn media_channel_levels_map_inputs_to_outputs_and_respect_muting() {
        let mut audio = MediaAudio::default();
        assert!(!audio.has_custom_channels());
        assert_eq!(audio.coefficients(1, 2), vec![vec![1.], vec![1.]]);
        assert_eq!(audio.coefficients(2, 1), vec![vec![0.5, 0.5]]);
        audio.channels[0].gain_db = 6;
        let value = audio.coefficients(1, 2);
        assert_eq!(value[0], value[1]);
        assert!((value[0][0] - 1.99526).abs() < 0.0001);
        audio.map_channel(0, 1, 1, 2);
        assert_eq!(audio.coefficients(1, 2)[1], vec![0.]);
        assert!(!audio.automatic_mapping());
        audio.reset_mapping(false);
        assert_eq!(audio.coefficients(2, 2), vec![vec![0.; 2]; 2]);
        audio.map_channel(0, 1, 2, 2);
        audio.map_channel(1, 0, 2, 2);
        audio.channels[1].solo = true;
        assert_eq!(audio.coefficients(2, 2), vec![vec![0., 1.], vec![0., 0.]]);
        audio.channels[1].muted = true;
        assert_eq!(audio.coefficients(2, 2), vec![vec![0.; 2]; 2]);
        assert_eq!(audio.coefficients(1, 2)[1], value[1]);
        audio.reset_mapping(true);
        assert_eq!(audio.coefficients(1, 2), value);
        assert_eq!(audio.channels[0].gain_db, 6);
        let unchanged = audio;
        audio.map_channel(8, 0, 9, 2);
        audio.map_channel(0, 3, 8, 2);
        assert_eq!(audio, unchanged);
    }

    #[test]
    fn channel_gains_and_fade_lengths_are_checked_at_the_asset_boundary() {
        let mut clip = MediaPresentation::default();
        clip.audio.ramp_in_ms = 60001;
        assert!(clip.validate().is_err());
        clip.audio.ramp_in_ms = 0;
        clip.audio.ramp_out_ms = 60001;
        assert!(clip.validate().is_err());
        clip.audio.ramp_out_ms = 60000;
        for db in [-61, 13] {
            clip.audio.channels[7].gain_db = db;
            assert!(clip.validate().is_err());
        }
        clip.audio.channels[7].gain_db = 12;
        assert!(clip.validate().is_ok());
    }

    #[test]
    fn fitting_and_filling_obey_alignment_without_leaving_the_canvas() {
        let mut p = MediaPresentation::default();
        let target = [160., 90.];
        assert_eq!(p.layout([100, 100], target).rect, [35., 0., 125., 90.]);
        p.align = MediaAlignment::BottomRight;
        assert_eq!(p.layout([100, 100], target).rect, [70., 0., 160., 90.]);
        p.scale = MediaScale::Fill;
        let layout = p.layout([100, 100], target);
        assert_eq!(layout.rect, [0., 0., 160., 90.]);
        assert_eq!(layout.uv, [[0., 0.4375], [1., 0.4375], [1., 1.], [0., 1.]]);
        p.scale = MediaScale::Stretch;
        assert_eq!(p.layout([100, 100], target).uv[0], [0., 0.]);
    }

    #[test]
    fn clockwise_rotation_and_mirroring_keep_crop_in_native_pixels() {
        let mut p = MediaPresentation {
            rotation: MediaRotation::R90,
            crop: Some(MediaCrop {
                left: 100,
                top: 50,
                source_width: 400,
                source_height: 200,
                ..Default::default()
            }),
            ..Default::default()
        };
        let layout = p.layout([400, 200], [100., 100.]);
        assert_eq!(layout.rect, [25., 0., 75., 100.]);
        assert_eq!(layout.uv, [[0.25, 1.], [0.25, 0.25], [1., 0.25], [1., 1.]]);
        assert_eq!(layout, p.layout([40, 20], [100., 100.]));
        p.flip_x = true;
        assert_eq!(p.layout([400, 200], [100., 100.]).uv[0], [0.25, 0.25]);
        p.crop = Some(MediaCrop {
            left: u32::MAX,
            right: u32::MAX,
            ..Default::default()
        });
        let layout = p.layout([0, 0], [0., 0.]);
        assert!(layout.uv.iter().flatten().all(|u| (0.0..=1.0).contains(u)));
        assert!(layout.rect.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn colour_controls_are_bounded_and_saturation_can_remove_colour() {
        let mut effects = MediaEffects {
            saturation: -100,
            ..Default::default()
        };
        assert_eq!(effects.apply([255, 0, 0]), [54; 3]);
        effects.invert = true;
        assert_eq!(effects.apply([255, 0, 0]), [201; 3]);
        effects.brightness = 101;
        assert_eq!(effects.apply([255, 0, 0]), [0; 3]);
    }
}
