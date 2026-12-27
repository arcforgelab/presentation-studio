//! Portable document data and the versioned operator-to-show protocol.
mod builds;
mod show_controls;
pub use show_controls::*;
mod control_collections;
pub use builds::*;
pub use control_collections::*;
mod library;
mod media_presentation;
pub use media_presentation::*;
mod screen_routing;
pub use screen_routing::*;
mod shapes;
pub use shapes::{MAX_PATH_VERTICES, VERTEX_SCALE};
mod stage;
mod timers;
pub use timers::*;
mod studio;
pub use library::*;
use serde::{Deserialize, Serialize};
pub use stage::*;
use std::collections::BTreeMap;
pub use studio::*;

/// Window class and desktop entry ID. Keep the old document storage path independent.
pub const DESKTOP_ID: &str = "ru.ekkya.Studio";
pub const DOCUMENT_VERSION: u32 = 1;
// Version 3 separates audio, announcement video and background playback.
pub const PROTOCOL_VERSION: u32 = 3;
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
    Justify,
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
    TitleCase,
    StartCase,
}
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TextInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineTransform {
    #[default]
    None,
    SingleLine,
    WordPerLine,
    CharacterPerLine,
    Replace,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextEffects {
    pub underline: bool,
    pub strikethrough: bool,
    pub tracking: f32,
    pub outline_width: f32,
    pub outline_color: Color,
    pub shadow: bool,
    pub shadow_color: Color,
    pub shadow_radius: f32,
    pub shadow_opacity: f32,
    pub shadow_angle: f32,
    pub shadow_offset: f32,
    pub transform: LineTransform,
    pub delimiter: String,
}
impl Default for TextEffects {
    fn default() -> Self {
        Self {
            underline: false,
            strikethrough: false,
            tracking: 0.,
            outline_width: 0.,
            outline_color: [0, 0, 0, 255],
            shadow: false,
            shadow_color: [0, 0, 0, 255],
            shadow_radius: 3.,
            shadow_opacity: 0.75,
            shadow_angle: 45.,
            shadow_offset: 4.,
            transform: LineTransform::None,
            delimiter: " ".into(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RichText {
    #[serde(default)]
    pub effects: TextEffects,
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
            effects: Default::default(),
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

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    RoundedRectangle { radius: u8 },
    Ellipse,
    Line,
    Triangle,
    RightTriangle,
    Diamond,
    Polygon { sides: u8 },
    Star { points: u8, depth: u8 },
    Custom { points: Vec<[u16; 2]>, closed: bool },
    Arrow,
    DoubleArrow,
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
/// Sizing and painting options for an object. The defaults must reproduce
/// documents saved before these fields existed (including full opacity).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectAppearance {
    pub locked: bool,
    pub aspect_locked: bool,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub opacity: f32,
}
impl Default for ObjectAppearance {
    fn default() -> Self {
        Self {
            locked: false,
            aspect_locked: false,
            flip_horizontal: false,
            flip_vertical: false,
            opacity: 1.,
        }
    }
}
impl ObjectAppearance {
    pub fn flip_mode(self) -> u64 {
        u64::from(self.flip_vertical) | (u64::from(self.flip_horizontal) << 1)
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SlideBehavior {
    pub disabled: bool,
    pub hot_key: Option<char>,
    pub advance_ms: Option<u32>,
    pub loop_to_first: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlideObject {
    #[serde(default, skip_serializing_if = "ObjectBuilds::empty")]
    pub builds: ObjectBuilds,
    #[serde(default)]
    pub appearance: ObjectAppearance,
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
    #[serde(default)]
    pub behavior: SlideBehavior,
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
impl Presentation {
    pub fn cue(&self, slide: &Slide, next: Option<&Slide>) -> Command {
        if self.announcement {
            Command::SetOverlay {
                layer: Layer::Announcements,
                slides: vec![slide.clone()],
            }
        } else {
            Command::Take {
                presentation_name: self.name.clone(),
                slide: slide.clone(),
                next: next.cloned(),
            }
        }
    }
}
impl Slide {
    pub fn text(name: &str, text: &str, group: &str) -> Self {
        Self {
            behavior: SlideBehavior::default(),
            id: new_id(),
            name: name.into(),
            group: group.into(),
            width: 1920.0,
            height: 1080.0,
            background: [0, 0, 0, 0],
            objects: vec![SlideObject {
                builds: Default::default(),
                appearance: Default::default(),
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
    #[serde(default)]
    pub copyright: CopyrightInfo,
    pub id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub announcement: bool,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<PlaybackMarker>,
    #[serde(default, skip_serializing_if = "MediaPresentation::is_default")]
    pub presentation: MediaPresentation,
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
    #[serde(default, skip_serializing_if = "ScreenRouting::is_default")]
    pub routing: ScreenRouting,
    #[serde(skip)]
    pub projection: Option<ScreenProjection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default)]
    pub look_transition_ms: u32,
    #[serde(default)]
    pub calibration: Calibration,
    pub id: String,
    pub name: String,
    pub role: ScreenRole,
    pub width: u32,
    pub height: u32,
    pub enabled: bool,
    pub target: OutputTarget,
    pub layers: BTreeMap<Layer, bool>,
}

/// OS display facts, independent of the document's logical screen names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayStatus {
    pub monitors: Vec<DisplayInfo>,
    pub windows: BTreeMap<String, OutputWindowStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputWindowStatus {
    /// Render submissions, including repaints that reused earlier video.
    pub frames: u64,
    /// Submissions that used a new decoder frame for the named layer.
    /// These counters are distinct from physical display scan-out.
    #[serde(default)]
    pub media_frames: u64,
    #[serde(default)]
    pub announcement_frames: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub revision: u64,
    pub width: u32,
    pub height: u32,
    pub monitor: Option<String>,
    pub error: Option<String>,
}
impl OutputConfig {
    pub fn placeholder(name: &str, role: ScreenRole) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            role,
            routing: Default::default(),
            projection: None,
            calibration: Default::default(),
            mask: None,
            theme: None,
            look_transition_ms: 0,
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
    #[serde(default, skip_serializing_if = "TimerTiming::is_default")]
    pub timing: TimerTiming,
    /// Local minutes since midnight. The show resolves this together with
    /// timing.local_second on Start, including after a pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_minute: Option<u16>,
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

/// Share the active workspace's embedded typefaces between renderers without
/// serializing their bytes into workspace JSON or sending them over loopback.
pub type WorkspaceFonts = std::sync::Arc<[std::sync::Arc<Vec<u8>>]>;
pub const MAX_FONT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_WORKSPACE_FONT_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_WORKSPACE_FONTS: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default)]
    pub settings: StudioSettings,
    pub version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<Library>,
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
            settings: Default::default(),
            name: "My Workspace".into(),
            libraries: vec![],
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
    pub fn font_sources(&self) -> impl Iterator<Item = &NativeSource> {
        self.native_sources.iter().filter(|s| s.kind == "font")
    }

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
                copyright: Default::default(),
                announcement: false,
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
        for asset in &self.media {
            asset.validate_playback()?;
        }
        self.settings.validate()?;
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
                if let Some(media) = &s.media {
                    media.validate_playback()?;
                }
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
                if s.behavior.loop_to_first && s.behavior.advance_ms.is_none()
                    || s.behavior
                        .hot_key
                        .is_some_and(|c| !c.is_ascii_alphanumeric())
                    || s.behavior
                        .advance_ms
                        .is_some_and(|ms| !(1..=86_400_000).contains(&ms))
                {
                    return Err("Invalid slide hot key or advance time".into());
                }
                if s.transition_ms > 60_000 {
                    return Err("Transition exceeds 60 seconds".into());
                }
                let mut builds = std::collections::HashSet::new();
                for o in &s.objects {
                    for b in o.builds.iter() {
                        if b.id.is_empty()
                            || !builds.insert(&b.id)
                            || b.duration_ms > 60000
                            || b.delay_ms > 86400000
                        {
                            return Err("Invalid object build".into());
                        }
                    }
                    if !(0.0..=1.0).contains(&o.appearance.opacity)
                        || ![o.rect.x, o.rect.y, o.rect.width, o.rect.height, o.rotation]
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
                        let fx = &text.effects;
                        if ![
                            fx.tracking,
                            fx.outline_width,
                            fx.shadow_radius,
                            fx.shadow_angle,
                            fx.shadow_offset,
                        ]
                        .iter()
                        .all(|v| v.is_finite())
                            || !(0.0..=1.0).contains(&fx.shadow_opacity)
                            || fx.delimiter.len() > 1024
                        {
                            return Err("Invalid text effects".into());
                        }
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
                    if let ObjectContent::Shape {
                        shape,
                        stroke_width,
                        ..
                    } = &o.content
                    {
                        shape.validate()?;
                        if !stroke_width.is_finite() || !(0.0..=32768.0).contains(stroke_width) {
                            return Err("Invalid shape stroke width".into());
                        }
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
        let mut output_ids = std::collections::HashSet::new();
        for o in &self.outputs {
            o.calibration.validate()?;
            o.routing.validate()?;
            if o.calibration.mode != SplitMode::Single
                && o.device_count() != 1 + o.routing.extra.len()
                || o.calibration.mode == SplitMode::EdgeBlend
                    && o.routing.edges.len() + 1 != o.device_count()
            {
                return Err("Invalid output port count".into());
            }
            if o.look_transition_ms > 60_000
                || [&o.mask, &o.theme]
                    .into_iter()
                    .flatten()
                    .any(|s| s.len() > 256)
            {
                return Err("Invalid screen look".into());
            }
            if o.id.trim().is_empty() || o.id.len() > 256 || !output_ids.insert(o.id.as_str()) {
                return Err("Invalid or duplicate output identifier".into());
            }
            if let OutputTarget::System {
                monitor: Some(id), ..
            } = &o.target
                && (id.trim().is_empty() || id.len() > 1024)
            {
                return Err("Invalid monitor identifier".into());
            }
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
    #[serde(default)]
    pub builds: BuildPlayback,
    /// Hide slide content only on audience outputs. Keep advancing stage
    /// prompts and the presentation cursor, without altering the layer look.
    #[serde(default)]
    pub stage_only: bool,
    /// Derived in the runtime from the current transport, never restored as a clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_remaining_seconds: Option<u64>,
    /// Snapshot of the independent audio channel, not the background video's soundtrack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_remaining_seconds: Option<u64>,
    /// Runtime samples in the original file's timebase, independent of cue speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_position: Option<StageMediaPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_position: Option<StageMediaPosition>,
    /// Localized, display-safe summary. No destination, stream key or encoder errors.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub capture_status: String,
    #[serde(default)]
    pub test: ScreenTest,
    #[serde(default)]
    pub ignore_background: bool,
    #[serde(default)]
    pub stats: bool,
    #[serde(default)]
    pub credit: String,
    /// Derived independently for each audience screen, never persisted.
    #[serde(skip)]
    pub credit_slide: Option<Slide>,
    pub revision: u64,
    pub presentation_name: String,
    pub current: Option<Slide>,
    pub next: Option<Slide>,
    pub media: Option<MediaAsset>,
    /// Start the decoder at preroll, without rendering even a fraction of
    /// audible playback before the first Pause action is delivered.
    #[serde(default)]
    pub cue_paused: bool,
    #[serde(default)]
    pub audio: Option<MediaAsset>,
    #[serde(default)]
    pub announcement_media: Option<MediaAsset>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_run: Option<MessageRun>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prop_runs: BTreeMap<String, PropRun>,
    pub stage_message: String,
    pub layers: BTreeMap<Layer, bool>,
    pub timers: Vec<ShowTimer>,
    pub outputs: Vec<OutputConfig>,
    pub transition_ms: u32,
    /// Background changes have their own duration, independent of slide cues.
    #[serde(default)]
    pub media_transition_ms: u32,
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
            builds: Default::default(),
            revision: 0,
            stage_only: false,
            cue_paused: false,
            video_remaining_seconds: None,
            audio_remaining_seconds: None,
            video_position: None,
            audio_position: None,
            capture_status: String::new(),
            test: Default::default(),
            ignore_background: false,
            stats: false,
            credit: String::new(),
            credit_slide: None,
            presentation_name: String::new(),
            current: None,
            next: None,
            media: None,
            audio: None,
            announcement_media: None,
            message: String::new(),
            message_run: None,
            prop_runs: Default::default(),
            stage_message: String::new(),
            layers: Layer::ALL.into_iter().map(|l| (l, true)).collect(),
            timers: vec![],
            outputs: vec![],
            transition_ms: 0,
            media_transition_ms: 0,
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
    StepBuild {
        backwards: bool,
    },
    Take {
        presentation_name: String,
        slide: Slide,
        next: Option<Slide>,
    },
    Clear {
        layer: Option<Layer>,
    },
    PresentMessage {
        preset: MessagePreset,
        theme: Option<Slide>,
    },
    ToggleProp {
        slide: Slide,
        single: bool,
        seconds: Option<u32>,
        fade_ms: u32,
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
    /// Explicit operator cue. Only this command follows a media bin's order.
    PlayBinMedia {
        media: MediaAsset,
        collection: Option<String>,
    },
    CueVideo {
        media: MediaAsset,
    },
    ClearAudio,
    SetStageOnly {
        enabled: bool,
    },
    ApplyLook {
        look: AudienceLook,
    },
    ClearGroup {
        layers: Vec<Layer>,
        #[serde(default)]
        audio: bool,
    },
    SetLayer {
        layer: Layer,
        visible: bool,
    },
    SetTimer {
        timer: ShowTimer,
    },
    ControlTimer {
        action: TimerAction,
        timer: ShowTimer,
    },
    RemoveTimer {
        id: String,
    },
    ScreenTest {
        test: ScreenTest,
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
    SetMediaTransition {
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
    fn clear_layer(&mut self, layer: Layer) {
        match layer {
            Layer::Slide => {
                self.current = None;
                self.builds = BuildPlayback::default();
                self.next = None;
                self.presentation_name.clear();
            }
            Layer::Media => {
                self.video_position = None;
                self.video_remaining_seconds = None;
                self.media = None;
                self.cue_paused = false;
            }
            Layer::ScreenColor => self.screen_color = [0, 0, 0, 255],
            Layer::Messages => self.hide_message(),
            Layer::Props => {
                self.overlays.remove(&layer);
                self.prop_runs.clear();
            }
            Layer::Announcements => {
                self.announcement_media = None;
                self.overlays.remove(&layer);
            }
            _ => {
                self.overlays.remove(&layer);
            }
        }
    }
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        match &command {
            Command::PlayBinMedia { media, .. }
            | Command::CueVideo { media }
            | Command::SetMedia { media: Some(media) } => media.validate_playback()?,
            Command::SetOverlay { slides, .. } => {
                for m in slides.iter().filter_map(|s| s.media.as_ref()) {
                    m.validate_playback()?;
                }
            }
            _ => {}
        }
        match command {
            Command::StepBuild { backwards } => self.step_build(backwards)?,
            Command::Take {
                presentation_name,
                slide,
                next,
            } => {
                let mut ws = Workspace {
                    presentations: vec![Presentation {
                        copyright: Default::default(),
                        announcement: false,
                        id: new_id(),
                        name: presentation_name.clone(),
                        category: String::new(),
                        slides: vec![slide.clone()],
                        arrangements: vec![],
                        selected_arrangement: None,
                        source_path: None,
                    }],
                    ..Default::default()
                };
                ws.validate()?;
                // A repeated arrangement can cue the same source twice. Validate
                // each snapshot independently, including a changed next slide.
                if let Some(next) = &next {
                    ws.presentations[0].slides[0] = next.clone();
                    ws.validate()?;
                }
                if let Some(media) = &slide.media {
                    if media.kind == MediaKind::Audio {
                        self.audio_position = None;
                        self.audio_remaining_seconds = None;
                        self.audio = Some(media.clone());
                    } else {
                        self.video_position = None;
                        self.video_remaining_seconds = None;
                        self.media = Some(media.clone());
                        self.cue_paused = false;
                    }
                }
                self.builds = BuildPlayback::default();
                self.transition_ms = slide.transition_ms;
                self.presentation_name = presentation_name;
                self.current = Some(slide);
                self.next = next;
                self.layers.insert(Layer::Slide, true);
            }
            Command::Clear { layer } => {
                if let Some(layer) = layer {
                    self.clear_layer(layer);
                } else {
                    self.current = None;
                    self.builds = BuildPlayback::default();
                    self.next = None;
                    self.presentation_name.clear();
                    self.video_position = None;
                    self.video_remaining_seconds = None;
                    self.media = None;
                    self.cue_paused = false;
                    self.audio_position = None;
                    self.audio_remaining_seconds = None;
                    self.audio = None;
                    self.announcement_media = None;
                    self.test.shown = false;
                    self.test.identify = false;
                    self.hide_message();
                    self.overlays.clear();
                    self.prop_runs.clear();
                }
            }
            Command::SetStageOnly { enabled } => self.stage_only = enabled,
            Command::ApplyLook { look } => {
                look.validate()?;
                look.apply(&mut self.outputs);
            }
            Command::ClearAudio => {
                self.audio_position = None;
                self.audio_remaining_seconds = None;
                self.audio = None;
            }
            Command::ClearGroup { layers, audio } => {
                for layer in layers {
                    if layer != Layer::ScreenColor {
                        self.clear_layer(layer);
                    }
                }
                if audio {
                    self.audio_position = None;
                    self.audio_remaining_seconds = None;
                    self.audio = None;
                }
            }
            Command::SetMessage { text } => {
                self.message_run = None;
                self.message = text;
            }
            Command::PresentMessage { preset, theme } => self.present_message(preset, theme)?,
            Command::ToggleProp {
                slide,
                single,
                seconds,
                fade_ms,
            } => self.toggle_prop(slide, single, seconds, fade_ms)?,

            Command::SetStageMessage { text } => self.stage_message = text,
            Command::CueVideo { media } => {
                if media.kind != MediaKind::Video {
                    return Err("Only a video can be cued paused".into());
                }
                self.video_position = None;
                self.video_remaining_seconds = None;
                self.media = Some(media);
                self.cue_paused = true;
            }
            Command::PlayBinMedia { media, collection } => {
                if media.id.trim().is_empty()
                    || media.id.len() > 256
                    || media.path.trim().is_empty()
                    || collection.is_some_and(|id| id.trim().is_empty() || id.len() > 256)
                {
                    return Err("Invalid media bin cue".into());
                }
                if media.kind == MediaKind::Audio {
                    self.audio_position = None;
                    self.audio_remaining_seconds = None;
                    self.audio = Some(media);
                } else {
                    self.video_position = None;
                    self.video_remaining_seconds = None;
                    self.media = Some(media);
                    self.cue_paused = false;
                }
            }
            Command::SetMedia { media } => {
                if media.as_ref().is_some_and(|m| m.kind == MediaKind::Audio) {
                    self.audio_position = None;
                    self.audio_remaining_seconds = None;
                    self.audio = media;
                } else {
                    self.video_position = None;
                    self.video_remaining_seconds = None;
                    self.media = media;
                    self.cue_paused = false;
                }
            }
            Command::SetLayer { layer, visible } => {
                self.layers.insert(layer, visible);
            }
            Command::ScreenTest { test } => {
                if test.spacing < 8
                    || test.spacing > 1000
                    || test.target.len() > 256
                    || test.logo.as_ref().is_some_and(|s| s.len() > 4096)
                {
                    return Err("Invalid test-card target or spacing".into());
                }
                self.test = test;
            }
            Command::RemoveTimer { id } => self.timers.retain(|timer| timer.id != id),
            Command::ControlTimer { action, timer } => {
                let existing = self.timers.iter().position(|t| t.id == timer.id);
                let mut current = existing
                    .map(|i| self.timers[i].clone())
                    .unwrap_or_else(|| timer.clone());
                if existing.is_none() {
                    current.reset();
                }
                current.control(action, &timer, chrono::Local::now())?;
                match existing {
                    Some(i) => self.timers[i] = current,
                    None if self.timers.len() < 1024 => self.timers.push(current),
                    None => return Err("Timer limit reached".into()),
                }
            }
            Command::SetTimer { mut timer } => {
                timer.validate_timer()?;
                timer.normalize();
                if let Some(t) = self.timers.iter_mut().find(|t| t.id == timer.id) {
                    *t = timer;
                } else {
                    if self.timers.len() >= 1024 {
                        return Err("Timer limit reached".into());
                    }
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
            Command::SetMediaTransition { milliseconds } => {
                if milliseconds > 60000 {
                    return Err("Media transition exceeds 60 seconds".into());
                }
                self.media_transition_ms = milliseconds;
            }
            Command::SetScreenColor { color } => self.screen_color = color,
            Command::SetOverlay { layer, slides } => {
                if !matches!(layer, Layer::Announcements | Layer::Props | Layer::Mask) {
                    return Err("Only announcements, props and masks accept overlay slides".into());
                }
                let ws = Workspace {
                    presentations: vec![Presentation {
                        copyright: Default::default(),
                        announcement: false,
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
                if layer == Layer::Announcements {
                    if slides.is_empty() {
                        self.announcement_media = None;
                    } else if let Some(media) =
                        slides.iter().rev().find_map(|slide| slide.media.clone())
                    {
                        self.announcement_media = Some(media);
                    }
                }
                if layer == Layer::Props {
                    self.prop_runs.clear();
                }
                self.overlays.insert(layer, slides);
            }
        }
        self.revision = self.revision.saturating_add(1);
        self.last_error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn three_channels_clear_independently_and_text_only_cues_preserve_video() {
        let mut live = LiveState::default();
        let make = |id: &str, kind| MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: id.into(),
            kind,
            path: id.into(),
            name: id.into(),
            muted: true,
            looping: true,
        };
        let background = make("bg", MediaKind::Video);
        let foreground = make("ann", MediaKind::Video);
        let audio = make("music", MediaKind::Audio);
        live.apply(Command::SetMedia {
            media: Some(background.clone()),
        })
        .unwrap();
        live.apply(Command::SetMedia {
            media: Some(audio.clone()),
        })
        .unwrap();
        let mut p = Workspace::demo().presentations.remove(0);
        p.announcement = true;
        p.slides[0].media = Some(foreground.clone());
        live.apply(p.cue(&p.slides[0], None)).unwrap();
        live.apply(p.cue(&p.slides[1], None)).unwrap();
        assert!(live.current.is_none());
        assert_eq!(live.audio.as_ref(), Some(&audio));
        assert_eq!(live.media.as_ref(), Some(&background));
        assert_eq!(live.announcement_media.as_ref(), Some(&foreground));
        live.apply(Command::Clear {
            layer: Some(Layer::Media),
        })
        .unwrap();
        assert_eq!(live.audio.as_ref(), Some(&audio));
        assert!(live.announcement_media.is_some());
        live.apply(Command::ClearGroup {
            layers: vec![Layer::Announcements],
            audio: false,
        })
        .unwrap();
        assert!(live.announcement_media.is_none());
        assert!(!live.overlays.contains_key(&Layer::Announcements));
        assert!(live.audio.is_some());
        live.apply(Command::ClearAudio).unwrap();
        assert!(live.audio.is_none());
    }

    #[test]
    fn background_transitions_survive_text_cues_and_old_snapshots_use_a_cut() {
        let mut legacy = serde_json::to_value(LiveState::default()).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("media_transition_ms");
        let mut live: LiveState = serde_json::from_value(legacy).unwrap();
        assert_eq!(live.media_transition_ms, 0);
        live.apply(Command::SetMediaTransition { milliseconds: 340 })
            .unwrap();
        let p = Workspace::demo().presentations.remove(0);
        let mut slide = p.slides[0].clone();
        slide.transition_ms = 1300;
        live.apply(p.cue(&slide, None)).unwrap();
        assert_eq!((live.media_transition_ms, live.transition_ms), (340, 1300));
        let revision = live.revision;
        assert!(
            live.apply(Command::SetMediaTransition {
                milliseconds: 60_001
            })
            .is_err()
        );
        assert_eq!((live.media_transition_ms, live.revision), (340, revision));
    }

    #[test]
    fn repeat_accepts_same_id_and_still_validates_the_next_snapshot() {
        let p = Workspace::demo().presentations.remove(0);
        let slide = p.slides[0].clone();
        let mut live = LiveState::default();
        live.apply(p.cue(&slide, Some(&slide))).unwrap();
        assert_eq!(live.current, live.next);
        let mut bad = slide.clone();
        bad.width = 0.;
        assert!(live.apply(p.cue(&slide, Some(&bad))).is_err());
        assert_eq!(live.current, live.next);
    }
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
    fn stage_only_keeps_cues_and_other_layers_independent() {
        let mut live = LiveState::default();
        live.apply(Command::SetStageOnly { enabled: true }).unwrap();
        let p = Workspace::demo().presentations.remove(0);
        live.apply(p.cue(&p.slides[0], p.slides.get(1))).unwrap();
        assert!(live.stage_only);
        assert_eq!(live.current.as_ref(), p.slides.first());
        assert_eq!(live.layers.get(&Layer::Slide), Some(&true));
        live.apply(Command::SetStageOnly { enabled: false })
            .unwrap();
        assert!(!live.stage_only);
        assert_eq!(live.current.as_ref(), p.slides.first());
    }
    #[test]
    fn clear_text_preserves_media_and_messages() {
        let mut live = LiveState {
            message: "message".into(),
            media: Some(MediaAsset {
                markers: Vec::new(),
                presentation: Default::default(),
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
