//! Portable document data and the versioned operator-to-show protocol.
mod library;
mod stage;
pub use library::*;
use serde::{Deserialize, Serialize};
pub use stage::*;
use std::collections::BTreeMap;

pub const DOCUMENT_VERSION: u32 = 1;
// Version 2 requires text container/capitalization semantics from both peers.
pub const PROTOCOL_VERSION: u32 = 2;
pub type Color = [u8; 4];
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl Default for Rect {
    fn default() -> Self {
        Self {
            x: 160.0,
            y: 300.0,
            width: 1600.0,
            height: 480.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub color: Option<Color>,
    pub font_size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextFit {
    #[default]
    None,
    Down,
    Up,
    UpDown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextVerticalAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCapitalization {
    #[default]
    None,
    AllCaps,
}
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TextInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RichText {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub align: TextAlign,
    pub line_height: f32,
    #[serde(default)]
    pub fit: TextFit,
    #[serde(default)]
    pub vertical_align: TextVerticalAlign,
    #[serde(default)]
    pub insets: TextInsets,
    #[serde(default)]
    pub capitalization: TextCapitalization,
    #[serde(default)]
    pub spans: Vec<TextSpan>,
}
impl Default for RichText {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: "DejaVu Sans".into(),
            font_size: 76.0,
            color: [248, 248, 250, 255],
            bold: false,
            italic: false,
            align: TextAlign::Center,
            line_height: 1.2,
            fit: TextFit::None,
            vertical_align: TextVerticalAlign::Middle,
            insets: TextInsets::default(),
            capitalization: TextCapitalization::None,
            spans: vec![],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    Ellipse,
    Line,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObjectContent {
    Text {
        text: RichText,
    },
    Shape {
        shape: ShapeKind,
        fill: Color,
        stroke: Color,
        stroke_width: f32,
    },
    Image {
        path: String,
        opacity: f32,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObjectFill {
    Solid { color: Color },
    Image { path: String, opacity: f32 },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlideObject {
    pub id: String,
    pub name: String,
    pub rect: Rect,
    pub rotation: f32,
    pub visible: bool,
    #[serde(default)]
    pub fill: Option<ObjectFill>,
    pub content: ObjectContent,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slide {
    pub id: String,
    pub name: String,
    pub group: String,
    pub width: f32,
    pub height: f32,
    pub background: Color,
    pub objects: Vec<SlideObject>,
    pub notes: String,
    pub transition_ms: u32,
    #[serde(default)]
    pub media: Option<MediaAsset>,
}
impl Slide {
    pub fn text(name: &str, text: &str, group: &str) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            group: group.into(),
            width: 1920.0,
            height: 1080.0,
            background: [0, 0, 0, 0],
            objects: vec![SlideObject {
                id: new_id(),
                name: "Text".into(),
                rect: Rect::default(),
                rotation: 0.0,
                visible: true,
                fill: None,
                content: ObjectContent::Text {
                    text: RichText {
                        text: text.into(),
                        ..Default::default()
                    },
                },
            }],
            notes: String::new(),
            transition_ms: 350,
            media: None,
        }
    }
    pub fn plain_text(&self) -> String {
        self.objects
            .iter()
            .filter_map(|o| match &o.content {
                ObjectContent::Text { text } => Some(text.text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    pub id: String,
    pub name: String,
    pub groups: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Presentation {
    pub id: String,
    pub name: String,
    pub category: String,
    pub slides: Vec<Slide>,
    pub arrangements: Vec<Arrangement>,
    /// None is the original order; a selected arrangement is part of the saved document.
    #[serde(default)]
    pub selected_arrangement: Option<String>,
    pub source_path: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub presentation_ids: Vec<String>,
    #[serde(default)]
    pub sections: Vec<PlaylistSection>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaAsset {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: MediaKind,
    pub looping: bool,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    ScreenColor,
    VideoInput,
    Media,
    Slide,
    Announcements,
    Props,
    Messages,
    Mask,
}
impl Layer {
    pub const ALL: [Layer; 8] = [
        Self::ScreenColor,
        Self::VideoInput,
        Self::Media,
        Self::Slide,
        Self::Announcements,
        Self::Props,
        Self::Messages,
        Self::Mask,
    ];
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenRole {
    Audience,
    Stage,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutputTarget {
    Placeholder,
    System {
        monitor: Option<String>,
        fullscreen: bool,
    },
    Ndi,
    Blackmagic,
    Syphon,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputConfig {
    pub id: String,
    pub name: String,
    pub role: ScreenRole,
    pub width: u32,
    pub height: u32,
    pub enabled: bool,
    pub target: OutputTarget,
    pub layers: BTreeMap<Layer, bool>,
}
impl OutputConfig {
    pub fn placeholder(name: &str, role: ScreenRole) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            role,
            width: 1920,
            height: 1080,
            enabled: false,
            target: OutputTarget::Placeholder,
            layers: Layer::ALL.into_iter().map(|l| (l, true)).collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShowTimer {
    pub id: String,
    pub name: String,
    pub duration_seconds: f64,
    pub remaining_seconds: f64,
    pub running: bool,
}

/// A lossless native source envelope stored independently of its editable projection.
/// Raw bytes are owned by the local Store; portable packages require every descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeSource {
    pub id: String,
    pub name: String,
    pub kind: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub version: u32,
    pub name: String,
    pub presentations: Vec<Presentation>,
    pub playlists: Vec<Playlist>,
    pub media: Vec<MediaAsset>,
    #[serde(default)]
    pub media_collections: Vec<MediaCollection>,
    pub outputs: Vec<OutputConfig>,
    pub language: String,
    #[serde(default)]
    pub native_sources: Vec<NativeSource>,
    #[serde(default)]
    pub stage_layouts: Vec<StageLayout>,
    #[serde(default)]
    pub stage_assignments: BTreeMap<String, String>,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            version: DOCUMENT_VERSION,
            name: "My Workspace".into(),
            presentations: vec![],
            playlists: vec![],
            media: vec![],
            media_collections: vec![],
            outputs: vec![
                OutputConfig::placeholder("Audience", ScreenRole::Audience),
                OutputConfig::placeholder("Stage", ScreenRole::Stage),
            ],
            language: "ru".into(),
            native_sources: vec![],
            stage_layouts: vec![],
            stage_assignments: BTreeMap::new(),
        }
    }
}
impl Workspace {
    pub fn demo() -> Self {
        let mut ws = Self {
            name: "Sunday Service".into(),
            ..Default::default()
        };
        for (name, category, slides) in [
            (
                "Welcome",
                "Presentation",
                vec![
                    Slide::text("Welcome", "Добро пожаловать", "Welcome"),
                    Slide::text("Together", "Вместе в поклонении", "Welcome"),
                ],
            ),
            (
                "Great Is Your Faithfulness",
                "Song",
                vec![
                    Slide::text(
                        "Verse 1",
                        "Велика Твоя верность,\nГосподь мой и Бог",
                        "Verse 1",
                    ),
                    Slide::text("Chorus", "Каждое утро\nТы милость являешь", "Chorus"),
                    Slide::text("Verse 2", "Ты неизменен,\nТы рядом всегда", "Verse 2"),
                    Slide::text("Chorus", "Каждое утро\nТы милость являешь", "Chorus"),
                    Slide::text("Bridge", "Вся моя жизнь\nВ Твоих руках", "Bridge"),
                    Slide::text("Ending", "Велика Твоя верность!", "Ending"),
                ],
            ),
            (
                "Announcements",
                "Presentation",
                vec![
                    Slide::text("Community", "Жизнь нашей общины", "Announcements"),
                    Slide::text("Next meeting", "Воскресенье · 10:00", "Announcements"),
                ],
            ),
        ] {
            ws.presentations.push(Presentation {
                id: new_id(),
                name: name.into(),
                category: category.into(),
                slides,
                arrangements: vec![],
                selected_arrangement: None,
                source_path: None,
            });
        }
        ws.playlists.push(Playlist {
            id: new_id(),
            name: "Sunday Service".into(),
            presentation_ids: ws.presentations.iter().map(|p| p.id.clone()).collect(),
            sections: vec![],
        });
        ws
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != DOCUMENT_VERSION {
            return Err(format!("Unsupported workspace version {}", self.version));
        }
        library::validate_library(self)?;
        let mut ids = std::collections::HashSet::new();
        for p in &self.presentations {
            if !ids.insert(&p.id) {
                return Err("Duplicate presentation identifier".into());
            }
            let mut arrangement_ids = std::collections::HashSet::new();
            for arrangement in &p.arrangements {
                if arrangement.id.is_empty()
                    || arrangement.id.len() > 256
                    || !arrangement_ids.insert(arrangement.id.as_str())
                {
                    return Err("Invalid or duplicate arrangement identifier".into());
                }
            }
            if p.selected_arrangement
                .as_ref()
                .is_some_and(|id| !arrangement_ids.contains(id.as_str()))
            {
                return Err("Selected arrangement does not exist in the presentation".into());
            }
            let mut slide_ids = std::collections::HashSet::new();
            for s in &p.slides {
                if !slide_ids.insert(&s.id)
                    || !s.width.is_finite()
                    || !s.height.is_finite()
                    || s.width <= 0.0
                    || s.height <= 0.0
                    || s.width > 32768.0
                    || s.height > 32768.0
                {
                    return Err("Invalid slide geometry or duplicate identifier".into());
                }
                if s.transition_ms > 60_000 {
                    return Err("Transition exceeds 60 seconds".into());
                }
                for o in &s.objects {
                    if ![o.rect.x, o.rect.y, o.rect.width, o.rect.height, o.rotation]
                        .into_iter()
                        .all(f32::is_finite)
                        || o.rect.width < 0.0
                        || o.rect.height < 0.0
                        || o.rect.width > 32768.0
                        || o.rect.height > 32768.0
                    {
                        return Err("Invalid object geometry".into());
                    }
                    if let ObjectContent::Text { text } = &o.content {
                        if !text.font_size.is_finite()
                            || !(0.1..=4096.0).contains(&text.font_size)
                            || !text.line_height.is_finite()
                            || !(0.1..=10.0).contains(&text.line_height)
                            || [
                                text.insets.top,
                                text.insets.right,
                                text.insets.bottom,
                                text.insets.left,
                            ]
                            .into_iter()
                            .any(|value| !value.is_finite() || !(0.0..=32768.0).contains(&value))
                        {
                            return Err("Invalid text metrics".into());
                        }
                        for span in &text.spans {
                            if span.start > span.end
                                || !text.text.is_char_boundary(span.start)
                                || !text.text.is_char_boundary(span.end)
                            {
                                return Err("Invalid UTF-8 style range".into());
                            }
                            if span.font_size.is_some_and(|size| {
                                !size.is_finite() || !(0.1..=4096.0).contains(&size)
                            }) {
                                return Err("Invalid text span font size".into());
                            }
                        }
                    }
                    if let ObjectContent::Shape { stroke_width, .. } = &o.content
                        && (!stroke_width.is_finite() || !(0.0..=32768.0).contains(stroke_width))
                    {
                        return Err("Invalid shape stroke width".into());
                    }
                    if let Some(ObjectFill::Image { opacity, .. }) = &o.fill
                        && (!opacity.is_finite() || !(0.0..=1.0).contains(opacity))
                    {
                        return Err("Invalid object fill opacity".into());
                    }
                    if let ObjectContent::Image { opacity, .. } = &o.content
                        && (!opacity.is_finite() || !(0.0..=1.0).contains(opacity))
                    {
                        return Err("Invalid image opacity".into());
                    }
                }
            }
        }
        for playlist in &self.playlists {
            if playlist
                .presentation_ids
                .iter()
                .any(|id| !self.presentations.iter().any(|p| &p.id == id))
            {
                return Err("Playlist references a missing presentation".into());
            }
        }
        if self.outputs.len() > 16 {
            return Err("At most 16 logical outputs are supported".into());
        }
        for o in &self.outputs {
            if o.width == 0 || o.height == 0 || o.width > 16384 || o.height > 16384 {
                return Err("Invalid output size".into());
            }
        }
        if self.native_sources.len() > 4096 {
            return Err("Native source descriptor limit".into());
        }
        for source in &self.native_sources {
            if source.id.is_empty()
                || source.id.len() > 256
                || source.name.len() > 1024
                || source.kind.is_empty()
                || source.kind.len() > 128
            {
                return Err("Invalid native source descriptor".into());
            }
            if !ids.insert(&source.id) {
                return Err(
                    "Native source identifier collides with another source or presentation".into(),
                );
            }
        }
        validate_stage_layouts(&self.stage_layouts, &self.stage_assignments)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveState {
    pub revision: u64,
    pub presentation_name: String,
    pub current: Option<Slide>,
    pub next: Option<Slide>,
    pub media: Option<MediaAsset>,
    pub message: String,
    pub stage_message: String,
    pub layers: BTreeMap<Layer, bool>,
    pub timers: Vec<ShowTimer>,
    pub outputs: Vec<OutputConfig>,
    pub transition_ms: u32,
    pub last_error: Option<String>,
    #[serde(default)]
    pub overlays: BTreeMap<Layer, Vec<Slide>>,
    #[serde(default)]
    pub screen_color: Color,
    #[serde(default)]
    pub stage_layouts: Vec<StageLayout>,
    #[serde(default)]
    pub stage_assignments: BTreeMap<String, String>,
}
impl Default for LiveState {
    fn default() -> Self {
        Self {
            revision: 0,
            presentation_name: String::new(),
            current: None,
            next: None,
            media: None,
            message: String::new(),
            stage_message: String::new(),
            layers: Layer::ALL.into_iter().map(|l| (l, true)).collect(),
            timers: vec![],
            outputs: vec![],
            transition_ms: 350,
            last_error: None,
            overlays: BTreeMap::new(),
            screen_color: [0, 0, 0, 255],
            stage_layouts: vec![],
            stage_assignments: BTreeMap::new(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
// Owned slide snapshots deliberately keep edits and the active show independent.
#[allow(clippy::large_enum_variant)]
pub enum Command {
    Take {
        presentation_name: String,
        slide: Slide,
        next: Option<Slide>,
    },
    Clear {
        layer: Option<Layer>,
    },
    SetMessage {
        text: String,
    },
    SetStageMessage {
        text: String,
    },
    SetMedia {
        media: Option<MediaAsset>,
    },
    SetLayer {
        layer: Layer,
        visible: bool,
    },
    SetTimer {
        timer: ShowTimer,
    },
    SetOutputs {
        outputs: Vec<OutputConfig>,
    },
    SetStageLayouts {
        layouts: Vec<StageLayout>,
        assignments: BTreeMap<String, String>,
    },
    SetTransition {
        milliseconds: u32,
    },
    SetOverlay {
        layer: Layer,
        slides: Vec<Slide>,
    },
    SetScreenColor {
        color: Color,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeRequest {
    pub protocol_version: u32,
    pub request_id: String,
    pub command: Command,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeReply {
    pub accepted: bool,
    pub error: Option<String>,
    pub state: LiveState,
}

impl LiveState {
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Take {
                presentation_name,
                slide,
                next,
            } => {
                let ws = Workspace {
                    presentations: vec![Presentation {
                        id: new_id(),
                        name: presentation_name.clone(),
                        category: String::new(),
                        slides: std::iter::once(slide.clone()).chain(next.clone()).collect(),
                        arrangements: vec![],
                        selected_arrangement: None,
                        source_path: None,
                    }],
                    ..Default::default()
                };
                ws.validate()?;
                if let Some(media) = &slide.media {
                    self.media = Some(media.clone());
                }
                self.transition_ms = slide.transition_ms;
                self.presentation_name = presentation_name;
                self.current = Some(slide);
                self.next = next;
                self.layers.insert(Layer::Slide, true);
            }
            Command::Clear { layer } => match layer {
                Some(Layer::Slide) => {
                    self.current = None;
                    self.next = None;
                }
                Some(Layer::Media) => self.media = None,
                Some(Layer::Messages) => self.message.clear(),
                Some(l) => {
                    self.overlays.remove(&l);
                }
                None => {
                    self.current = None;
                    self.next = None;
                    self.media = None;
                    self.message.clear();
                    self.overlays.clear();
                }
            },
            Command::SetMessage { text } => self.message = text,
            Command::SetStageMessage { text } => self.stage_message = text,
            Command::SetMedia { media } => self.media = media,
            Command::SetLayer { layer, visible } => {
                self.layers.insert(layer, visible);
            }
            Command::SetTimer { timer } => {
                if !timer.duration_seconds.is_finite()
                    || !timer.remaining_seconds.is_finite()
                    || timer.duration_seconds < 0.0
                {
                    return Err("Invalid timer".into());
                }
                if let Some(t) = self.timers.iter_mut().find(|t| t.id == timer.id) {
                    *t = timer;
                } else {
                    self.timers.push(timer);
                }
            }
            Command::SetOutputs { outputs } => {
                Workspace {
                    outputs: outputs.clone(),
                    ..Default::default()
                }
                .validate()?;
                self.outputs = outputs;
            }
            Command::SetStageLayouts {
                layouts,
                assignments,
            } => {
                validate_stage_layouts(&layouts, &assignments)?;
                self.stage_layouts = layouts;
                self.stage_assignments = assignments;
            }
            Command::SetTransition { milliseconds } => {
                if milliseconds > 60000 {
                    return Err("Transition exceeds 60 seconds".into());
                }
                self.transition_ms = milliseconds;
            }
            Command::SetScreenColor { color } => self.screen_color = color,
            Command::SetOverlay { layer, slides } => {
                if !matches!(layer, Layer::Announcements | Layer::Props | Layer::Mask) {
                    return Err("Only announcements, props and masks accept overlay slides".into());
                }
                let ws = Workspace {
                    presentations: vec![Presentation {
                        id: new_id(),
                        name: String::new(),
                        category: String::new(),
                        slides: slides.clone(),
                        arrangements: vec![],
                        selected_arrangement: None,
                        source_path: None,
                    }],
                    ..Default::default()
                };
                ws.validate()?;
                self.overlays.insert(layer, slides);
            }
        }
        self.revision += 1;
        self.last_error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editable_and_live_state_are_independent() {
        let mut s = Slide::text("a", "original", "v");
        let mut live = LiveState::default();
        live.apply(Command::Take {
            presentation_name: "song".into(),
            slide: s.clone(),
            next: None,
        })
        .unwrap();
        if let ObjectContent::Text { text } = &mut s.objects[0].content {
            text.text = "edit".into();
        }
        assert_eq!(live.current.unwrap().plain_text(), "original");
    }
    #[test]
    fn clear_text_preserves_media_and_messages() {
        let mut live = LiveState {
            message: "message".into(),
            media: Some(MediaAsset {
                id: new_id(),
                name: "bg".into(),
                path: "test.mp4".into(),
                kind: MediaKind::Video,
                looping: true,
                muted: true,
            }),
            ..Default::default()
        };
        live.apply(Command::Clear {
            layer: Some(Layer::Slide),
        })
        .unwrap();
        assert!(live.media.is_some());
        assert_eq!(live.message, "message");
    }
    #[test]
    fn rejects_invalid_unicode_style_ranges() {
        let mut ws = Workspace::demo();
        if let ObjectContent::Text { text } = &mut ws.presentations[0].slides[0].objects[0].content
        {
            text.spans.push(TextSpan {
                start: 1,
                end: 2,
                color: None,
                font_size: None,
                bold: None,
                italic: None,
            });
        }
        assert!(ws.validate().is_err());
    }
    #[test]
    fn duplicate_ids_are_rejected() {
        let mut ws = Workspace::demo();
        ws.presentations.push(ws.presentations[0].clone());
        assert!(ws.validate().is_err());
    }

    #[test]
    fn span_font_sizes_and_line_height_cannot_save_nonfinite_or_unrenderable_values() {
        for size in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -1.0,
            0.0,
            4097.0,
        ] {
            let mut workspace = Workspace::demo();
            let ObjectContent::Text { text } =
                &mut workspace.presentations[0].slides[0].objects[0].content
            else {
                unreachable!()
            };
            text.spans.push(TextSpan {
                start: 0,
                end: text.text.len(),
                font_size: Some(size),
                color: None,
                bold: None,
                italic: None,
            });
            assert!(
                workspace.validate().is_err(),
                "Invalid span size {size} must be rejected before serialization"
            );
        }
        for height in [f32::NAN, f32::INFINITY, 0.01, 10.1] {
            let mut workspace = Workspace::demo();
            let ObjectContent::Text { text } =
                &mut workspace.presentations[0].slides[0].objects[0].content
            else {
                unreachable!()
            };
            text.line_height = height;
            assert!(workspace.validate().is_err());
        }
    }

    #[test]
    fn shape_and_image_values_that_would_become_json_null_are_rejected() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 32769.0] {
            let mut workspace = Workspace::demo();
            workspace.presentations[0].slides[0].objects[0].content = ObjectContent::Shape {
                shape: ShapeKind::Rectangle,
                fill: [255; 4],
                stroke: [255; 4],
                stroke_width: value,
            };
            assert!(
                workspace.validate().is_err(),
                "Invalid stroke width {value} must never be saved as null"
            );
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 1.1] {
            let mut workspace = Workspace::demo();
            workspace.presentations[0].slides[0].objects[0].content = ObjectContent::Image {
                path: "image.png".into(),
                opacity: value,
            };
            assert!(
                workspace.validate().is_err(),
                "Invalid opacity {value} must never be saved as null"
            );
        }
    }

    #[test]
    fn accepted_numeric_boundaries_survive_json_reload_without_loss() {
        let mut workspace = Workspace::demo();
        let slide = &mut workspace.presentations[0].slides[0];
        slide.transition_ms = 60_000;
        slide.objects[0].rect.width = 32768.0;
        slide.objects[0].rect.height = 32768.0;
        let ObjectContent::Text { text } = &mut slide.objects[0].content else {
            unreachable!()
        };
        text.font_size = 0.1;
        text.line_height = 10.0;
        text.spans.push(TextSpan {
            start: 0,
            end: text.text.len(),
            font_size: Some(4096.0),
            color: None,
            bold: None,
            italic: None,
        });
        let mut shape = slide.objects[0].clone();
        shape.id = new_id();
        shape.content = ObjectContent::Shape {
            shape: ShapeKind::Ellipse,
            fill: [255; 4],
            stroke: [255; 4],
            stroke_width: 32768.0,
        };
        slide.objects.push(shape);
        let mut image = slide.objects[0].clone();
        image.id = new_id();
        image.content = ObjectContent::Image {
            path: "image.png".into(),
            opacity: 0.0,
        };
        slide.objects.push(image);
        workspace.validate().unwrap();
        let encoded = serde_json::to_vec(&workspace).unwrap();
        let decoded: Workspace = serde_json::from_slice(&encoded).unwrap();
        decoded.validate().unwrap();
        assert_eq!(
            serde_json::to_value(&workspace).unwrap(),
            serde_json::to_value(&decoded).unwrap()
        );
    }

    #[test]
    fn oversized_objects_and_transitions_are_rejected_before_live_state_changes() {
        let mut stable = LiveState::default();
        stable
            .apply(Command::Take {
                presentation_name: "Stable".into(),
                slide: Slide::text("Stable", "Keep this frame", ""),
                next: None,
            })
            .unwrap();
        for (width, height, transition) in [
            (32769.0, 100.0, 0),
            (100.0, 32769.0, 0),
            (100.0, 100.0, 60_001),
        ] {
            let mut bad = Slide::text("Invalid", "Must not replace output", "");
            bad.objects[0].rect.width = width;
            bad.objects[0].rect.height = height;
            bad.transition_ms = transition;
            assert!(
                stable
                    .apply(Command::Take {
                        presentation_name: "Invalid".into(),
                        slide: bad,
                        next: None
                    })
                    .is_err()
            );
            assert_eq!(
                stable.current.as_ref().unwrap().plain_text(),
                "Keep this frame"
            );
            assert_eq!(stable.revision, 1);
        }
    }
}

#[cfg(test)]
mod text_container_tests {
    use super::*;
    #[test]
    fn old_documents_default_to_centered_text_and_insets_are_validated() {
        let original = RichText::default();
        let mut value = serde_json::to_value(&original).unwrap();
        value.as_object_mut().unwrap().remove("vertical_align");
        value.as_object_mut().unwrap().remove("insets");
        value.as_object_mut().unwrap().remove("capitalization");
        let decoded: RichText = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, original);
        for value in [f32::NAN, f32::INFINITY, -1., 32769.] {
            let mut workspace = Workspace::demo();
            let ObjectContent::Text { text } =
                &mut workspace.presentations[0].slides[0].objects[0].content
            else {
                panic!()
            };
            text.insets.left = value;
            assert!(workspace.validate().is_err());
        }
        let mut workspace = Workspace::demo();
        let ObjectContent::Text { text } =
            &mut workspace.presentations[0].slides[0].objects[0].content
        else {
            panic!()
        };
        // A fully padded container is valid; the renderer safely produces no text.
        text.insets = TextInsets {
            top: 32768.,
            bottom: 32768.,
            left: 32768.,
            right: 32768.,
        };
        workspace.validate().unwrap();
    }
}
