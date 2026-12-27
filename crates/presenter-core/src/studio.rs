//! Optional workspace preferences introduced in Studio 0.2. Older packages use
//! the explicit defaults below. No external service credentials are stored.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Swatch {
    pub name: String,
    pub color: Color,
    #[serde(default)]
    pub key: String,
}
fn palette() -> Vec<Swatch> {
    let mut colors = vec![];
    for (name, hex, key) in [
        ("Verse", 0x0075c4, "A"),
        ("Verse 1", 0x0075c4, "A"),
        ("Verse 2", 0x005b9d, "S"),
        ("Verse 3", 0x003e70, "D"),
        ("Verse 4", 0x0066ad, "F"),
        ("Verse 5", 0x00497f, "G"),
        ("Verse 6", 0x002d4e, "H"),
        ("Chorus", 0xcb0052, "C"),
        ("Chorus 1", 0xcb0052, "C"),
        ("Chorus 2", 0x93003b, "X"),
        ("Chorus 3", 0x600026, "Z"),
        ("Chorus 4", 0xb10044, ""),
        ("Bridge", 0x7500c4, "B"),
        ("Bridge 1", 0x7500c4, "B"),
        ("Bridge 2", 0x530090, "N"),
        ("Bridge 3", 0x34005c, ""),
        ("PreChorus", 0xc52a80, ""),
        ("Tag", 0xcb2b26, ""),
        ("Intro", 0xb4a722, ""),
        ("Ending", 0x978e20, ""),
        ("Outro", 0x80771c, ""),
        ("Interlude", 0x23b352, ""),
        ("Vamp", 0x23b352, ""),
        ("Turnaround", 0x23b352, ""),
        ("Blank", 0x000000, ""),
    ] {
        colors.push(Swatch {
            name: name.into(),
            color: [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255],
            key: key.into(),
        });
    }
    colors
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioPolicy {
    #[default]
    Keep,
    Clear,
    ClearIfAudible,
    Pause,
    PauseIfAudible,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioMix {
    pub channels: usize,
    /// Audio-bin transition, applied to music without fading embedded video audio.
    #[serde(default, skip_serializing_if = "no_fade")]
    pub fade_ms: u32,
    pub gain_db: f32,
    pub delay_ms: u32,
    pub matrix: Vec<Vec<bool>>,
    pub mute: Vec<bool>,
    pub solo: Vec<bool>,
    pub device: Option<String>,
}
fn no_fade(ms: &u32) -> bool {
    *ms == 0
}
impl Default for AudioMix {
    fn default() -> Self {
        Self {
            channels: 2,
            fade_ms: 0,
            gain_db: 0.,
            delay_ms: 0,
            matrix: vec![vec![true, false], vec![false, true]],
            mute: vec![false; 2],
            solo: vec![false; 2],
            device: None,
        }
    }
}
impl AudioMix {
    pub fn resize(&mut self, n: usize) {
        let n = n.clamp(1, 8);
        let old = self.channels;
        self.channels = n;
        self.mute.resize(n, false);
        self.solo.resize(n, false);
        self.matrix.resize_with(n, Vec::new);
        for (i, row) in self.matrix.iter_mut().enumerate() {
            row.resize(n, false);
            if i >= old {
                row[i] = true;
            }
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=8).contains(&self.channels)
            || self.fade_ms > 60000
            || !self.gain_db.is_finite()
            || !(-80.0..=12.).contains(&self.gain_db)
            || self.delay_ms > 10000
            || self.matrix.len() != self.channels
            || self.matrix.iter().any(|r| r.len() != self.channels)
            || self.mute.len() != self.channels
            || self.solo.len() != self.channels
            || self
                .device
                .as_ref()
                .is_some_and(|s| s.len() > 512 || s.contains('\0'))
        {
            return Err("Invalid audio channel map or level".into());
        }
        Ok(())
    }
    pub fn coefficients(&self) -> Vec<Vec<f32>> {
        let soloed = self.solo.iter().any(|s| *s);
        (0..self.channels)
            .map(|output| {
                (0..self.channels)
                    .map(|input| {
                        if self.matrix[input][output]
                            && !self.mute[input]
                            && (!soloed || self.solo[input])
                        {
                            1.
                        } else {
                            0.
                        }
                    })
                    .collect()
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InputSlot {
    pub name: String,
    pub device: Option<String>,
    pub audio: Option<String>,
    pub mode: u8,
    pub mix: AudioMix,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MidiDevice {
    pub name: String,
    pub reconnect: bool,
    pub source: Option<String>,
    pub target: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaImportOptions {
    pub scaling: [u8; 2],
    pub foreground: [bool; 2],
    pub duration_mode: u8,
    pub duration_seconds: [u32; 2],
    pub next: [u8; 2],
    pub video_loop: bool,
    pub video_end: u8,
    pub audio_playback: u8,
}
impl Default for MediaImportOptions {
    fn default() -> Self {
        Self {
            scaling: [0, 0],
            foreground: [false, false],
            duration_mode: 0,
            duration_seconds: [1, 1],
            next: [0, 0],
            video_loop: true,
            video_end: 0,
            audio_playback: 2,
        }
    }
}
impl MediaImportOptions {
    pub fn valid(&self) -> bool {
        self.scaling.iter().all(|i| *i < 4)
            && self.duration_mode < 3
            && self
                .duration_seconds
                .iter()
                .all(|v| (1..=86400).contains(v))
            && self.next.iter().all(|i| *i < 3)
            && self.video_end < 5
            && self.audio_playback < 3
    }
    pub fn loops(&self, kind: &MediaKind) -> bool {
        match kind {
            MediaKind::Video => self.video_loop,
            MediaKind::Audio => self.audio_playback == 1,
            MediaKind::Image => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioSettings {
    #[serde(skip_serializing_if = "ControlCollections::empty")]
    pub prop_collections: ControlCollections,
    pub media_import: MediaImportOptions,
    pub looks: Vec<AudienceLook>,
    pub active_look: String,
    pub messages: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub message_presets: Vec<MessagePreset>,
    pub cues: std::collections::BTreeMap<String, Vec<SlideAction>>,
    pub church_tools: bool,
    pub copyright: bool,
    pub copyright_text: String,
    pub beta_updates: bool,
    pub notify_updates: bool,
    pub auto_screens: bool,
    pub starter_timers: bool,
    pub stats: bool,
    pub ignore_background: bool,
    pub manage_assets: bool,
    pub alt_pause: bool,
    pub foreground: [AudioPolicy; 2],
    pub groups: Vec<Swatch>,
    pub labels: Vec<Swatch>,
    pub main_audio: AudioMix,
    pub inspector_audio: AudioMix,
    pub video_inputs: Vec<InputSlot>,
    pub audio_inputs: Vec<InputSlot>,
    pub input_fade: f32,
    pub ndi_local: bool,
    pub ndi_groups: String,
    pub ndi_lookup: String,
    pub midi: Vec<MidiDevice>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub midi_notes: Vec<u8>,
    pub remote_name: String,
    pub remote_port: u16,
    pub fallback_port: bool,
    pub import_empty_lines: bool,
    pub import_lines: u8,
}
impl Default for StudioSettings {
    fn default() -> Self {
        Self {
            prop_collections: Default::default(),
            media_import: Default::default(),
            looks: vec![],
            active_look: String::new(),
            messages: vec![],
            message_presets: Vec::new(),
            cues: Default::default(),
            church_tools: true,
            copyright: false,
            copyright_text: String::new(),
            beta_updates: false,
            notify_updates: true,
            auto_screens: false,
            starter_timers: false,
            stats: false,
            ignore_background: false,
            manage_assets: true,
            alt_pause: false,
            foreground: [AudioPolicy::Keep; 2],
            groups: palette(),
            labels: ["Blank Slide", "Instrumental", "Repeat", "Spoken Word"]
                .into_iter()
                .map(|label| Swatch {
                    name: label.into(),
                    color: [0; 4],
                    key: String::new(),
                })
                .collect(),
            main_audio: Default::default(),
            inspector_audio: Default::default(),
            video_inputs: vec![],
            audio_inputs: vec![],
            input_fade: 1.,
            ndi_local: true,
            ndi_groups: String::new(),
            ndi_lookup: String::new(),
            midi: vec![],
            midi_notes: vec![],
            remote_name: "Ekkya Studio".into(),
            remote_port: 52273,
            fallback_port: true,
            import_empty_lines: true,
            import_lines: 0,
        }
    }
}
impl StudioSettings {
    pub fn validate(&self) -> Result<(), String> {
        self.prop_collections.validate()?;
        if self.message_presets.len() > 256 {
            return Err("Too many message presets".into());
        }
        let mut ids = std::collections::HashSet::new();
        for preset in &self.message_presets {
            preset.validate()?;
            if !ids.insert(&preset.id) {
                return Err("Duplicate message identifier".into());
            }
        }
        if !self.media_import.valid() {
            return Err("Invalid media import options".into());
        }
        if self.looks.len() > 128
            || self.messages.len() > 256
            || self.messages.iter().any(|s| s.len() > 65536)
            || self.cues.len() > 4096
            || self
                .cues
                .iter()
                .any(|(id, c)| id.len() > 256 || c.len() > 32 || c.iter().any(|a| !a.valid()))
        {
            return Err("Invalid look, message or action count".into());
        }
        let mut names = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for look in &self.looks {
            look.validate()?;
            if !ids.insert(&look.id) || !names.insert(look.name.trim().to_lowercase()) {
                return Err("Duplicate audience look".into());
            }
        }
        if !self.active_look.is_empty() && !ids.contains(&self.active_look) {
            return Err("Unknown active look".into());
        }
        self.main_audio.validate()?;
        self.inspector_audio.validate()?;
        if self.video_inputs.len() > 32
            || self.audio_inputs.len() > 32
            || self.midi.len() > 32
            || !self.midi_notes.is_empty() && self.midi_notes.len() != 32
            || self.midi_notes.iter().any(|&n| n > 127)
            || !self.input_fade.is_finite()
            || !(0.0..=10.).contains(&self.input_fade)
            || self.import_lines > 64
        {
            return Err("Invalid input count, duration or import setting".into());
        }
        for slot in self.video_inputs.iter().chain(&self.audio_inputs) {
            if slot.mode > 3 || slot.name.len() > 512 {
                return Err("Invalid input name or mode".into());
            }
            slot.mix.validate()?;
        }
        for palette in [&self.groups, &self.labels] {
            let mut names = std::collections::HashSet::new();
            if palette.len() > 512
                || palette.iter().any(|s| {
                    s.name.trim().is_empty()
                        || s.name.len() > 320
                        || !names.insert(s.name.trim().to_lowercase())
                        || s.key.len() > 16
                        || s.key.chars().any(char::is_control)
                })
            {
                return Err("Group and label names must be unique and non-empty".into());
            }
        }
        Ok(())
    }
    pub fn group(&self, name: &str) -> Option<&Swatch> {
        let lower = name.trim().to_lowercase();
        let alias = lower
            .replace("куплет", "verse")
            .replace("припев", "chorus")
            .replace("бридж", "bridge")
            .replace("вступление", "intro")
            .replace("конец", "ending");
        self.groups
            .iter()
            .find(|g| g.name.eq_ignore_ascii_case(name.trim()))
            .or_else(|| {
                self.groups
                    .iter()
                    .find(|g| g.name.eq_ignore_ascii_case(&alias))
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitMode {
    #[default]
    Single,
    Mirror,
    Grouped,
    EdgeBlend,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlphaMode {
    #[default]
    None,
    Straight,
    Premultiplied,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calibration {
    pub rgb: [f32; 3],
    pub gamma: f32,
    pub black: f32,
    pub pin: bool,
    pub offsets: [[i32; 2]; 4],
    pub target: Option<[u32; 4]>,
    pub delay_frames: u8,
    pub background: Option<Color>,
    pub mode: SplitMode,
    pub blend: u32,
    pub alpha: AlphaMode,
    pub refresh_millihertz: u32,
}
impl Calibration {
    pub fn validate(&self) -> Result<(), String> {
        if self
            .rgb
            .into_iter()
            .chain([self.gamma, self.black])
            .any(|v| !v.is_finite() || !(-100.0..=100.).contains(&v))
            || self
                .offsets
                .iter()
                .flatten()
                .any(|v| v.unsigned_abs() > 16384)
            || self.target.is_some_and(|[x, y, w, h]| {
                x > 16384 || y > 16384 || w == 0 || h == 0 || w > 16384 || h > 16384
            })
            || self.delay_frames > 30
            || self.blend > 8192
            || self.refresh_millihertz > 240000
        {
            return Err("Invalid output correction, delay or crop".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mix_routes_stereo_and_rejects_broken_input_rows() {
        let mut mix = AudioMix::default();
        mix.matrix[0][1] = true;
        assert_eq!(mix.coefficients(), vec![vec![1., 0.], vec![1., 1.]]);
        mix.solo[1] = true;
        assert_eq!(mix.coefficients()[1], vec![0., 1.]);
        mix.mute[1] = true;
        assert_eq!(mix.coefficients()[1], vec![0., 0.]);
        mix.resize(8);
        mix.validate().unwrap();
        assert_eq!(mix.matrix[7].len(), 8);
        mix.matrix[1].clear();
        assert!(mix.validate().is_err());
    }
    #[test]
    fn default_palette_and_localized_shortcuts_match_the_workspace() {
        let s = StudioSettings::default();
        s.validate().unwrap();
        assert_eq!(s.groups.len(), 25);
        assert_eq!(s.group("Куплет 2").unwrap().key, "S");
        assert_eq!(s.group("Припев").unwrap().key, "C");
        assert_eq!(s.labels.len(), 4);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    Sync,
    #[default]
    Grid,
    Bars,
    Focus,
    Grayscale,
    Lines,
    Bounce,
    Radar,
    White,
    Black,
}
impl CardKind {
    pub const ALL: [Self; 10] = [
        Self::Sync,
        Self::Grid,
        Self::Bars,
        Self::Focus,
        Self::Grayscale,
        Self::Lines,
        Self::Bounce,
        Self::Radar,
        Self::White,
        Self::Black,
    ];
    pub fn label(self, ru: bool) -> &'static str {
        let (en, rus) = match self {
            Self::Sync => ("Sync marker", "Синхронизация аудио и видео"),
            Self::Grid => ("Blend grid", "Сетка смешения"),
            Self::Bars => ("Color bars", "Цветные полосы"),
            Self::Focus => ("Focus", "Фокус"),
            Self::Grayscale => ("Grayscale", "Оттенки серого"),
            Self::Lines => ("Lines", "Линии"),
            Self::Bounce => ("Bouncing logo", "Отскакивающий логотип"),
            Self::Radar => ("Radar", "Радар"),
            Self::White => ("White", "Белый"),
            Self::Black => ("Black", "Чёрный"),
        };
        if ru { rus } else { en }
    }
    pub fn animated(self) -> bool {
        matches!(self, Self::Sync | Self::Bounce | Self::Radar | Self::Lines)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenTest {
    pub pattern: CardKind,
    pub shown: bool,
    pub identify: bool,
    pub target: String,
    pub grid: bool,
    pub diagonals: bool,
    pub circles: bool,
    pub spacing: u32,
    pub invert: bool,
    pub logo: Option<String>,
}
impl Default for ScreenTest {
    fn default() -> Self {
        Self {
            pattern: CardKind::Grid,
            shown: false,
            identify: false,
            target: String::new(),
            grid: true,
            diagonals: true,
            circles: true,
            spacing: 40,
            invert: false,
            logo: None,
        }
    }
}
impl ScreenTest {
    pub fn matches(&self, output: &OutputConfig) -> bool {
        self.target.is_empty()
            || self.target == output.id
            || output
                .projection
                .as_ref()
                .is_some_and(|p| p.owner == self.target)
            || matches!(
                (self.target.as_str(), output.role),
                ("@audience", ScreenRole::Audience) | ("@stage", ScreenRole::Stage)
            )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CopyrightInfo {
    pub display: bool,
    pub title: String,
    pub artist: String,
    pub author: String,
    pub album: String,
    pub publisher: String,
    pub year: u32,
    pub song_number: u32,
}
impl CopyrightInfo {
    fn notice(&self, license: &str) -> String {
        let mut parts = Vec::new();
        for line in [&self.title, &self.artist, &self.author] {
            if !line.trim().is_empty() {
                parts.push(line.clone());
            }
        }
        let mut rights = self.publisher.clone();
        if self.year != 0 {
            rights = format!("{rights} © {}", self.year).trim().to_owned();
        }
        if !rights.is_empty() {
            parts.push(rights);
        }
        if self.song_number != 0 {
            parts.push(format!("CCLI #{}", self.song_number));
        }
        if !license.trim().is_empty() {
            parts.push(license.to_owned());
        }
        parts.join("\n")
    }
}
/// The first text box is linked to the presentation. Sample text belongs to
/// the editor and must never reach an output or a recording.
pub fn copyright_template() -> Slide {
    let mut slide = Slide::text(
        "CCLI",
        "Title\nArtist\nPublisher © Copyright Year\nLicense Number",
        "",
    );
    slide.transition_ms = 0;
    let object = &mut slide.objects[0];
    object.name = "CCLI".into();
    object.rect = Rect {
        x: 860.,
        y: 680.,
        width: 1050.,
        height: 370.,
    };
    if let ObjectContent::Text { text } = &mut object.content {
        text.font_family = "Arial".into();
        text.font_size = 45.;
        text.align = TextAlign::Right;
        text.color = [255; 4];
        text.fit = TextFit::Down;
    }
    slide
}
pub fn themed_slide(source: &Slide, template: &Slide, media: bool) -> Slide {
    apply_template(source, template, media, new_id)
}

// The editor needs fresh object ids when it materializes a theme. A temporary
// output projection must be identical on each frame, including decorations.
fn apply_template(
    source: &Slide,
    template: &Slide,
    media: bool,
    mut make_id: impl FnMut() -> String,
) -> Slide {
    let mut result = source.clone();
    let contents: Vec<_> = source
        .objects
        .iter()
        .filter_map(|o| match &o.content {
            ObjectContent::Text { text } => Some((o.id.clone(), text.text.clone())),
            _ => None,
        })
        .collect();
    let count = template
        .objects
        .iter()
        .filter(|o| matches!(o.content, ObjectContent::Text { .. }))
        .count();
    let mut text_index = 0;
    result.background = template.background;
    result.objects = template
        .objects
        .iter()
        .cloned()
        .map(|mut object| {
            object.id = make_id();
            object.rect.x *= source.width / template.width;
            object.rect.width *= source.width / template.width;
            object.rect.y *= source.height / template.height;
            object.rect.height *= source.height / template.height;
            if let ObjectContent::Text { text } = &mut object.content {
                text.text = if count == 1 {
                    contents
                        .iter()
                        .map(|(_, text)| text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                } else if text_index + 1 == count {
                    contents
                        .iter()
                        .skip(text_index)
                        .map(|(_, text)| text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    contents
                        .get(text_index)
                        .map(|(_, text)| text.clone())
                        .unwrap_or_default()
                };
                if let Some((id, _)) = contents.get(text_index) {
                    object.id = id.clone();
                }
                text.spans.clear();
                text.font_size *= source.height / template.height;
                text_index += 1;
            }
            object
        })
        .collect();
    // Theme typography may replace text boxes; slide artwork is content. Keep
    // original images/shapes below the new text, and avoid duplicating unchanged
    // theme decorations when the same theme is applied again.
    let artwork: Vec<_> = source
        .objects
        .iter()
        .filter(|object| !matches!(object.content, ObjectContent::Text { .. }))
        .filter(|object| {
            !result.objects.iter().any(|candidate| {
                let mut candidate = candidate.clone();
                candidate.id.clone_from(&object.id);
                candidate == **object
            })
        })
        .cloned()
        .collect();
    let insertion = result
        .objects
        .iter()
        .position(|object| matches!(object.content, ObjectContent::Text { .. }))
        .unwrap_or(result.objects.len());
    result.objects.splice(insertion..insertion, artwork);
    if count == 0 {
        result.objects.extend(
            source
                .objects
                .iter()
                .filter(|object| matches!(object.content, ObjectContent::Text { .. }))
                .cloned(),
        );
    }
    if media {
        result.media = template.media.clone();
    }
    result
}

/// A preset stores only layer routing and references. Switching a look never
/// moves a window, selects another device or turns an output on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ScreenLook {
    #[serde(default)]
    pub layers: BTreeMap<Layer, bool>,
    #[serde(default)]
    pub mask: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudienceLook {
    pub id: String,
    pub name: String,
    pub screens: BTreeMap<String, ScreenLook>,
    #[serde(default)]
    pub transition_ms: u32,
}
impl AudienceLook {
    pub fn from_outputs(outputs: &[OutputConfig]) -> Self {
        Self {
            id: "default".into(),
            name: "Default".into(),
            transition_ms: 0,
            screens: outputs
                .iter()
                .filter(|o| o.role == ScreenRole::Audience)
                .map(|o| {
                    (
                        o.id.clone(),
                        ScreenLook {
                            layers: o.layers.clone(),
                            mask: o.mask.clone(),
                            theme: o.theme.clone(),
                        },
                    )
                })
                .collect(),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 256
            || self.name.trim().is_empty()
            || self.name.len() > 512
            || self.transition_ms > 60000
            || self.screens.len() > 64
            || self.screens.iter().any(|(id, entry)| {
                id.len() > 256
                    || [&entry.mask, &entry.theme]
                        .into_iter()
                        .flatten()
                        .any(|s| s.len() > 256)
            })
        {
            return Err("Invalid audience look".into());
        }
        Ok(())
    }
    pub fn apply(&self, outputs: &mut [OutputConfig]) {
        for o in outputs
            .iter_mut()
            .filter(|o| o.role == ScreenRole::Audience)
        {
            if let Some(target) = self.screens.get(&o.id) {
                o.layers.clone_from(&target.layers);
                o.mask.clone_from(&target.mask);
                o.theme.clone_from(&target.theme);
                o.look_transition_ms = self.transition_ms;
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SlideAction {
    Clear { layer: Option<Layer> },
    ClearAudio,
    Media { id: String },
    Message { text: String },
    Timer { id: String },
    Overlay { id: String },
    Stage { layout: String },
    Look { id: String },
    Macro { id: String },
    Group { layers: Vec<Layer>, audio: bool },
}
impl SlideAction {
    pub fn valid(&self) -> bool {
        match self {
            Self::Media { id }
            | Self::Timer { id }
            | Self::Overlay { id }
            | Self::Stage { layout: id }
            | Self::Look { id }
            | Self::Macro { id } => !id.is_empty() && id.len() <= 256,
            Self::Message { text } => text.len() <= 65536,
            Self::Group { layers, .. } => layers.len() <= 8,
            _ => true,
        }
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;
    #[test]
    fn output_projection_is_stable_across_redraws() {
        let mut ws = Workspace::demo();
        let original = ws.presentations[0].slides[0].clone();
        let theme = &mut ws.presentations[1];
        theme.category = "Theme".into();
        let template = &mut theme.slides[0];
        let mut extra = template.objects[0].clone();
        extra.id = new_id();
        template.objects.push(extra);
        let mut output = ws.outputs[0].clone();
        output.theme = Some(template.id.clone());
        let mut state = LiveState {
            current: Some(original.clone()),
            ..Default::default()
        };
        let mut next = state.clone();
        ws.compose_look(&mut state, &output);
        ws.compose_look(&mut next, &output);
        assert_eq!(state.current, next.current);
        assert_eq!(state.current.unwrap().objects.len(), 2);
        assert_eq!(ws.presentations[0].slides[0], original);
    }
    #[test]
    fn preset_isolated_from_hardware_and_stage() {
        let mut ws = Workspace::default();
        let original = ws.outputs.clone();
        let mut look = AudienceLook::from_outputs(&ws.outputs);
        let dest = look.screens.get_mut(&ws.outputs[0].id).unwrap();
        dest.layers.insert(Layer::Media, false);
        assert_eq!(ws.outputs, original);
        look.apply(&mut ws.outputs);
        assert_eq!(ws.outputs[0].layers.get(&Layer::Media), Some(&false));
        assert_eq!(ws.outputs[0].target, original[0].target);
        assert_eq!(ws.outputs[0].enabled, original[0].enabled);
        assert_eq!(ws.outputs[1], original[1]);
        let mut live = LiveState {
            outputs: original,
            ..Default::default()
        };
        live.apply(Command::ApplyLook { look }).unwrap();
        assert_eq!(ws.outputs, live.outputs);
    }
}

impl Workspace {
    pub fn look_slide(&self, id: &str, kind: &str) -> Option<&Slide> {
        self.presentations
            .iter()
            .filter(|p| p.category == kind)
            .flat_map(|p| &p.slides)
            .find(|s| s.id == id)
    }
    pub fn compose_look(&self, live: &mut LiveState, output: &OutputConfig) {
        live.credit_slide = None;
        if self.settings.church_tools
            && output.role == ScreenRole::Audience
            && let Some(current) = live.current.as_ref()
        {
            let info = self
                .presentations
                .iter()
                .find(|p| {
                    p.name == live.presentation_name && p.slides.iter().any(|s| s.id == current.id)
                })
                .map(|p| &p.copyright);
            if let Some(info) = info.filter(|c| c.display) {
                let license = if self.settings.copyright {
                    self.settings.copyright_text.as_str()
                } else {
                    ""
                };
                live.credit = info.notice(license);
            }
            if !live.credit.is_empty()
                && let Some(mut template) = self
                    .presentations
                    .iter()
                    .find(|p| p.category == "CCLI")
                    .and_then(|p| p.slides.first())
                    .cloned()
                && let Some(text) = template
                    .objects
                    .iter_mut()
                    .find_map(|o| match &mut o.content {
                        ObjectContent::Text { text } => Some(text),
                        _ => None,
                    })
            {
                text.text = live.credit.clone();
                text.spans.clear();
                template.media = None;
                live.credit_slide = Some(template);
            }
        }
        if let Some(template) = output
            .theme
            .as_deref()
            .and_then(|key| self.look_slide(key, "Theme"))
            && let Some(source) = &live.current
        {
            let mut index = 0;
            live.current = Some(apply_template(source, template, false, || {
                index += 1;
                format!("projection:{}:{index}", template.id)
            }));
        }
        if let Some(mask) = output
            .mask
            .as_deref()
            .and_then(|key| self.look_slide(key, "Mask"))
        {
            live.overlays.insert(Layer::Mask, vec![mask.clone()]);
        }
    }
}
