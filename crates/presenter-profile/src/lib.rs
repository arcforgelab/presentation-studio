//! Import ProPresenter Documents configuration without executing the installed application.
//!
//! Typed values are a conservative projection. The complete original protobuf files are
//! retained separately; existing Stage layouts support conservative native patch export.
//! Hardware identifiers remain descriptive, and imported outputs start disabled.
use presenter_compat::{ProDocument, wire::Message};
use presenter_core::{Color, Layer, OutputConfig, OutputTarget, Rect, ScreenRole, ShowTimer};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, ProfileError>;
const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
const MAX_SCREENS: usize = 64;
const MAX_ITEMS: usize = 4096;
const MAX_ELEMENTS: usize = 4096;

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("Invalid workspace settings: {0}")]
    Invalid(String),
    #[error("Unsupported configuration file: {0}")]
    UnsupportedFile(String),
    #[error(transparent)]
    Native(#[from] presenter_compat::CompatError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigurationFile {
    Workspace,
    Timers,
    Stage,
    Props,
    KeyMappings,
}
impl ConfigurationFile {
    pub const ALL: [Self; 5] = [
        Self::Workspace,
        Self::Timers,
        Self::Stage,
        Self::Props,
        Self::KeyMappings,
    ];
    pub fn filename(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::Timers => "Timers",
            Self::Stage => "Stage",
            Self::Props => "Props",
            Self::KeyMappings => "KeyMappings",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ApplicationVersion {
    pub platform: u64,
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub build: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrangement {
    Single,
    Mirror,
    Grouped,
    EdgeBlend,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PhysicalOutput {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub display_name: String,
    pub output_type: u64,
    pub refresh_rate: Option<f64>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NativeScreen {
    pub id: String,
    pub name: String,
    pub role: Option<ScreenRole>,
    pub arrangement: Arrangement,
    pub rows: u32,
    pub columns: u32,
    pub outputs: Vec<PhysicalOutput>,
    pub background_color: Color,
    pub background_color_enabled: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScreenLook {
    pub screen_id: String,
    pub layers: BTreeMap<Layer, bool>,
    pub theme_path: String,
    pub theme_slide_id: String,
    pub mask_id: String,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudienceLook {
    pub id: String,
    pub name: String,
    pub screens: Vec<ScreenLook>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NamedNativeSlide {
    pub id: String,
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub element_count: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeTimerKind {
    Countdown {
        duration_seconds: f64,
    },
    CountdownToTime {
        time_of_day_seconds: f64,
        period: u64,
    },
    Elapsed {
        start_seconds: f64,
        end_seconds: Option<f64>,
    },
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NativeTimer {
    pub id: String,
    pub name: String,
    pub allows_overrun: bool,
    pub timer: NativeTimerKind,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StageDataLink {
    SlideText {
        next: bool,
        notes: bool,
        matching_name: Option<String>,
        transform: u64,
    },
    SlideImage {
        next: bool,
    },
    Timer {
        timer_id: String,
    },
    Clock,
    StageMessage,
    VideoRemaining,
    AudioRemaining,
    CaptureStatus,
    Presentation,
    GroupName {
        source: u64,
    },
    SlideLabel {
        next: bool,
    },
    Unsupported {
        field: u32,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageElement {
    pub id: String,
    pub name: String,
    pub rect: Rect,
    pub links: Vec<StageDataLink>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageLayout {
    pub slide: NamedNativeSlide,
    pub elements: Vec<StageElement>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageAssignment {
    pub screen_id: String,
    pub screen_name: String,
    pub layout_id: String,
    pub layout_name: String,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeyMapping {
    pub key: String,
    pub modifier_flags: Vec<u64>,
    pub platform: String,
    pub target_field: u32,
    pub target_id: String,
    pub target_name: String,
}

/// A serializable summary excludes original file bytes and machine-specific device IDs.
#[derive(Debug, Default, Clone, Serialize)]
pub struct ProfileSummary {
    pub files: Vec<ConfigurationFile>,
    pub application_versions: Vec<ApplicationVersion>,
    pub screens: Vec<NativeScreen>,
    pub looks: Vec<AudienceLook>,
    pub live_look: Option<AudienceLook>,
    pub masks: Vec<NamedNativeSlide>,
    pub timers: Vec<NativeTimer>,
    pub clock_format: String,
    pub stage_layouts: Vec<StageLayout>,
    pub stage_assignments: Vec<StageAssignment>,
    pub key_mappings: Vec<KeyMapping>,
    pub prop_count: usize,
    pub selected_library: String,
    pub warnings: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct ProfileInspection {
    pub files: Vec<ConfigurationFile>,
    pub application_versions: Vec<ApplicationVersion>,
    pub screens: usize,
    pub physical_outputs: usize,
    pub looks: usize,
    pub masks: usize,
    pub timers: usize,
    pub projected_outputs: usize,
    pub projected_timers: usize,
    pub stage_layouts: usize,
    pub projected_stage_layouts: usize,
    pub projected_stage_bindings: usize,
    pub stage_elements: usize,
    pub stage_data_links: usize,
    pub key_mappings: usize,
    pub prop_count: usize,
    pub original_bytes: usize,
}
pub struct NativeProfile {
    summary: ProfileSummary,
    originals: BTreeMap<ConfigurationFile, Vec<u8>>,
    projected_stage_layouts: Vec<presenter_core::StageLayout>,
}
impl NativeProfile {
    /// Accept either the ProPresenter folder or its Configuration folder. Missing optional
    /// files are permitted; absence of Workspace is rejected. Symlinked config is not followed.
    pub fn load(path: &Path) -> Result<Self> {
        let direct = path.join("Workspace");
        let dir = if direct.is_file() {
            path.to_path_buf()
        } else {
            path.join("Configuration")
        };
        reject_symlink(&dir)?;
        let mut files = Vec::new();
        for kind in ConfigurationFile::ALL {
            let file = dir.join(kind.filename());
            match fs::symlink_metadata(&file) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        return Err(ProfileError::Invalid(format!(
                            "{} is not a regular configuration file",
                            kind.filename()
                        )));
                    }
                    if meta.len() > MAX_FILE_BYTES as u64 {
                        return Err(ProfileError::Invalid(format!(
                            "{} exceeds the configuration size limit",
                            kind.filename()
                        )));
                    }
                    files.push((kind, fs::read(&file)?));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        Self::from_files(files)
    }
    pub fn from_files(
        files: impl IntoIterator<Item = (ConfigurationFile, Vec<u8>)>,
    ) -> Result<Self> {
        let mut originals = BTreeMap::new();
        for (kind, bytes) in files {
            if bytes.len() > MAX_FILE_BYTES {
                return Err(ProfileError::Invalid("Configuration size limit".into()));
            }
            if originals.insert(kind, bytes).is_some() {
                return Err(ProfileError::Invalid("Duplicate configuration file".into()));
            }
        }
        if !originals.contains_key(&ConfigurationFile::Workspace) {
            return Err(ProfileError::Invalid("Workspace file is required".into()));
        }
        let mut summary = ProfileSummary::default();
        for (kind, bytes) in &originals {
            let message = Message::parse(bytes)?;
            summary.files.push(*kind);
            match kind {
                ConfigurationFile::Workspace => parse_workspace(&message, &mut summary)?,
                ConfigurationFile::Timers => parse_timers(&message, &mut summary)?,
                ConfigurationFile::Stage => parse_stage(&message, &mut summary)?,
                ConfigurationFile::Props => {
                    add_version(&message, &mut summary)?;
                    summary.prop_count = bounded_count(&message, 2, MAX_ITEMS)?;
                }
                ConfigurationFile::KeyMappings => parse_keys(&message, &mut summary)?,
            }
        }
        let projected_stage_layouts = if let Some(bytes) = originals.get(&ConfigurationFile::Stage)
        {
            project_stage_layouts(&Message::parse(bytes)?, &mut summary)?
        } else {
            vec![]
        };
        summary.warnings.push("Configuration originals remain available. Native Stage export supports existing layout names and representable graphics/text edits; changed bindings and structural edits are refused. Other edited configuration exports are not implemented.".into());
        Ok(Self {
            summary,
            originals,
            projected_stage_layouts,
        })
    }
    pub fn summary(&self) -> &ProfileSummary {
        &self.summary
    }
    pub fn to_core_stage_layouts(&self) -> Vec<presenter_core::StageLayout> {
        self.projected_stage_layouts.clone()
    }
    /// Resolve only known native Stage screen/layout identities; missing references stay
    /// in metadata and never create an accidental assignment to another screen.
    pub fn to_core_stage_assignments(&self) -> BTreeMap<String, String> {
        self.summary
            .stage_assignments
            .iter()
            .filter_map(|a| {
                let screen = self
                    .summary
                    .screens
                    .iter()
                    .find(|s| s.role == Some(ScreenRole::Stage) && s.id == a.screen_id)?;
                let layout = self
                    .projected_stage_layouts
                    .iter()
                    .find(|l| l.id == a.layout_id)?;
                Some((screen.id.clone(), layout.id.clone()))
            })
            .collect()
    }
    /// Non-personal aggregate evidence suitable for test reports and diagnostic logs.
    pub fn inspection(&self) -> ProfileInspection {
        ProfileInspection {
            files: self.summary.files.clone(),
            application_versions: self.summary.application_versions.clone(),
            screens: self.summary.screens.len(),
            physical_outputs: self.summary.screens.iter().map(|s| s.outputs.len()).sum(),
            looks: self.summary.looks.len(),
            masks: self.summary.masks.len(),
            timers: self.summary.timers.len(),
            projected_outputs: self.to_core_outputs().len(),
            projected_timers: self.paused_timers().len(),
            stage_layouts: self.summary.stage_layouts.len(),
            projected_stage_layouts: self.projected_stage_layouts.len(),
            projected_stage_bindings: self
                .projected_stage_layouts
                .iter()
                .map(|l| l.bindings.len())
                .sum(),
            stage_elements: self
                .summary
                .stage_layouts
                .iter()
                .map(|l| l.elements.len())
                .sum(),
            stage_data_links: self
                .summary
                .stage_layouts
                .iter()
                .flat_map(|l| &l.elements)
                .map(|e| e.links.len())
                .sum(),
            key_mappings: self.summary.key_mappings.len(),
            prop_count: self.summary.prop_count,
            original_bytes: self.originals.values().map(Vec::len).sum(),
        }
    }
    pub fn original_file(&self, file: ConfigurationFile) -> Option<&[u8]> {
        self.originals.get(&file).map(Vec::as_slice)
    }
    /// Patch configuration only. Unspecified timers, unknown fields, original
    /// period encodings and untouched fractional seconds keep their wire bytes.
    /// The running value never becomes a preset. A type change is refused
    /// because the previous kind can contain unprojected data.
    pub fn export_countdowns(&self, timers: &[ShowTimer]) -> Result<Vec<u8>> {
        let original = self
            .original_file(ConfigurationFile::Timers)
            .ok_or_else(|| ProfileError::UnsupportedFile("Timers original is missing".into()))?;
        let existing = self.paused_timers();
        let mut ids = HashSet::new();
        for timer in timers {
            if !ids.insert(timer.id.as_str())
                || !existing
                    .iter()
                    .any(|v| v.id == timer.id && v.kind() == timer.kind())
            {
                return Err(ProfileError::Invalid(
                    "Timer export requires unique existing identifiers and unchanged types".into(),
                ));
            }
            timer.validate_timer().map_err(ProfileError::Invalid)?;
            finite_nonnegative(timer.duration_seconds, "timer duration")?;
            if let Some(end) = timer.timing.end_seconds {
                finite_nonnegative(end, "timer end")?;
            }
        }
        let mut root = Message::parse(original)?;
        let native: Vec<_> = root
            .all(3)
            .map(|field| Message::parse(&field.value))
            .collect::<std::result::Result<_, _>>()?;
        for (index, mut timer) in native.into_iter().enumerate() {
            let id = identifier(&timer, 1)?;
            let Some(new) = timers.iter().find(|new| new.id == id) else {
                continue;
            };
            if timer.text(2) != new.name {
                require_wire_kind(&timer, 2, 2)?;
                timer.set_text(2, &new.name);
            }
            let mut config = timer.child(10)?;
            let Some(old) = existing.iter().find(|t| t.id == new.id) else {
                continue;
            };
            let mut changed = false;
            if new.timing.allow_overrun != old.timing.allow_overrun {
                require_wire_kind(&config, 4, 0)?;
                config.set_uint(4, u64::from(new.timing.allow_overrun));
                changed = true;
            }
            let field = match new.kind() {
                presenter_core::TimerKind::Countdown => 1,
                presenter_core::TimerKind::Clock => 2,
                presenter_core::TimerKind::Elapsed => 3,
            };
            let mut data = config.child(field)?;
            let mut updated = false;
            if let Some(m) = new.local_minute {
                if Some(m) != old.local_minute || new.timing.local_second != old.timing.local_second
                {
                    let seconds = u32::from(m) * 60 + u32::from(new.timing.local_second);
                    let full = data.uint(2) == 2;
                    require_wire_kind(&data, 1, 1)?;
                    data.set_double(1, f64::from(if full { seconds } else { seconds % 43200 }));
                    if !full {
                        require_wire_kind(&data, 2, 0)?;
                        data.set_uint(2, u64::from(m >= 720));
                    }
                    updated = true;
                }
            } else if old.duration_seconds != new.duration_seconds {
                require_wire_kind(&data, 1, 1)?;
                data.set_double(1, new.duration_seconds);
                updated = true;
            }
            if new.timing.end_seconds != old.timing.end_seconds {
                if let Some(end) = new.timing.end_seconds {
                    require_wire_kind(&data, 2, 1)?;
                    data.set_double(2, end);
                }
                require_wire_kind(&data, 3, 0)?;
                data.set_uint(3, u64::from(new.timing.end_seconds.is_some()));
                updated = true;
            }
            if updated {
                config.set_child(field, &data);
            }
            if updated || changed {
                timer.set_child(10, &config);
            }
            root.replace_occurrence(3, index, timer.encode())?;
        }
        let bytes = root.encode();
        if bytes.len() > MAX_FILE_BYTES {
            return Err(ProfileError::Invalid(
                "Timers export exceeds configuration size limit".into(),
            ));
        }
        Ok(bytes)
    }
    /// Patch existing projected Stage layouts without reconstructing their native
    /// wrappers, data links, application metadata or unprojected layouts.
    pub fn export_stage(&self, layouts: &[presenter_core::StageLayout]) -> Result<Vec<u8>> {
        let bytes = self
            .original_file(ConfigurationFile::Stage)
            .ok_or_else(|| ProfileError::UnsupportedFile("Stage original is missing".into()))?;
        presenter_core::validate_stage_layouts(layouts, &BTreeMap::new())
            .map_err(ProfileError::Invalid)?;
        if layouts.len() != self.projected_stage_layouts.len()
            || layouts
                .iter()
                .zip(&self.projected_stage_layouts)
                .any(|(layout, old)| old.id != layout.id)
        {
            return Err(ProfileError::Invalid(
                "Native Stage export cannot add, remove or reorder layouts".into(),
            ));
        }
        let mut root = Message::parse(bytes)?;
        let native_layouts: Vec<_> = root
            .all(2)
            .map(|field| Message::parse(&field.value))
            .collect::<std::result::Result<_, _>>()?;
        for (index, mut native) in native_layouts.into_iter().enumerate() {
            let native_id = identifier(&native, 1)?;
            let Some(old) = self
                .projected_stage_layouts
                .iter()
                .find(|layout| layout.id == native_id)
            else {
                continue;
            };
            let new = layouts.iter().find(|layout| layout.id == old.id).unwrap();
            if new == old {
                continue;
            }
            if new.bindings != old.bindings {
                return Err(ProfileError::Invalid("Native Stage data-link changes are not yet representable; original links are preserved".into()));
            }
            if (new.slide.name != old.slide.name && new.slide.name != new.name)
                || new.slide.notes != old.slide.notes
                || new.slide.group != old.slide.group
                || new.slide.media != old.slide.media
                || new.slide.transition_ms != old.slide.transition_ms
            {
                return Err(ProfileError::Invalid(
                    "Stage slide cue metadata is not part of the native Stage layout".into(),
                ));
            }
            let document = ProDocument::parse(&stage_presentation(&native)?.encode())?;
            let mut presentation = document.presentation();
            presentation.slides[0] = new.slide.clone();
            // Stage persists one layout name; the slide name is a derived alias.
            presentation.slides[0].name = old.slide.name.clone();
            let patched = Message::parse(&document.export(&presentation)?)?;
            let mut base = patched
                .child(13)?
                .child(10)?
                .child(23)?
                .child(2)?
                .child(1)?;
            let original_base = native.child(3)?;
            // The projection supplies a UUID only when the native base omitted it.
            // Do not leak that temporary helper into the original envelope.
            if original_base.field(7).is_none() {
                base.clear(7);
            } else {
                base.set_child(7, &original_base.child(7)?);
            }
            native.set_child(3, &base);
            if new.name != old.name {
                require_wire_kind(&native, 2, 2)?;
                native.set_text(2, &new.name);
            }
            root.replace_occurrence(2, index, native.encode())?;
        }
        let exported = root.encode();
        if exported.len() > MAX_FILE_BYTES {
            return Err(ProfileError::Invalid(
                "Stage export exceeds configuration size limit".into(),
            ));
        }
        Ok(exported)
    }
    /// Convert supported logical screens to disabled placeholders. Device assignments are never
    /// activated or guessed. Grouped/edge blend layouts are retained as metadata and omitted.
    pub fn to_core_outputs(&self) -> Vec<OutputConfig> {
        self.summary
            .screens
            .iter()
            .filter_map(|s| {
                if !matches!(s.arrangement, Arrangement::Single | Arrangement::Mirror) {
                    return None;
                }
                let role = s.role?;
                let output = s.outputs.first()?;
                let mut layers: BTreeMap<_, _> =
                    Layer::ALL.into_iter().map(|l| (l, true)).collect();
                layers.insert(Layer::ScreenColor, s.background_color_enabled);
                if let Some(look) = self
                    .summary
                    .live_look
                    .as_ref()
                    .and_then(|l| l.screens.iter().find(|l| l.screen_id == s.id))
                {
                    layers.extend(look.layers.clone());
                }
                Some(OutputConfig {
                    routing: Default::default(),
                    projection: None,
                    mask: None,
                    theme: None,
                    look_transition_ms: 0,
                    calibration: Default::default(),
                    id: s.id.clone(),
                    name: s.name.clone(),
                    role,
                    width: output.width,
                    height: output.height,
                    enabled: false,
                    target: OutputTarget::Placeholder,
                    layers,
                })
            })
            .take(16)
            .collect()
    }
    /// Import the configured values without arming any live timer.
    pub fn paused_timers(&self) -> Vec<ShowTimer> {
        self.summary
            .timers
            .iter()
            .filter_map(|t| {
                let mut item = ShowTimer::countdown(&t.name, 0.);
                item.id = t.id.clone();
                item.timing.allow_overrun = t.allows_overrun;
                match t.timer {
                    NativeTimerKind::Countdown { duration_seconds } => {
                        item.duration_seconds = duration_seconds
                    }
                    NativeTimerKind::Elapsed {
                        start_seconds,
                        end_seconds,
                    } => {
                        item.timing.elapsed = true;
                        item.duration_seconds = start_seconds;
                        item.timing.end_seconds = end_seconds;
                    }
                    NativeTimerKind::CountdownToTime {
                        time_of_day_seconds,
                        period,
                    } => {
                        // Native TimePeriod = 0 AM, 1 PM, 2 24-hour clock.
                        let s = time_of_day_seconds as u32;
                        let time = if period == 2 {
                            s
                        } else {
                            s % 43200 + period as u32 * 43200
                        };
                        item.local_minute = Some((time / 60) as u16);
                        item.timing.local_second = (time % 60) as u8;
                    }
                    NativeTimerKind::Unknown => return None,
                }
                item.reset();
                Some(item)
            })
            .collect()
    }
    /// Apply a selected Look's layer switches only to matching screen IDs. Returns the number
    /// of screens updated; template/mask geometry remains metadata, not a false rendered match.
    pub fn apply_look(&self, look_id: &str, outputs: &mut [OutputConfig]) -> Result<usize> {
        let look = self
            .summary
            .looks
            .iter()
            .find(|l| l.id == look_id)
            .or_else(|| self.summary.live_look.as_ref().filter(|l| l.id == look_id))
            .ok_or_else(|| ProfileError::Invalid("Look identifier not found".into()))?;
        let mut changed = 0;
        for output in outputs {
            if let Some(s) = look.screens.iter().find(|s| s.screen_id == output.id) {
                output.layers.extend(s.layers.clone());
                changed += 1;
            }
        }
        Ok(changed)
    }
}

fn reject_symlink(path: &Path) -> Result<()> {
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        if fs::symlink_metadata(&current)?.file_type().is_symlink() {
            return Err(ProfileError::Invalid(
                "Symlinked configuration paths are not supported".into(),
            ));
        }
    }
    Ok(())
}
fn require_wire_kind(message: &Message, number: u32, kind: u8) -> Result<()> {
    if message.all(number).any(|field| field.kind != kind) {
        return Err(ProfileError::Invalid(format!(
            "Field {number} has an unknown wire type; replacing it would discard native data"
        )));
    }
    Ok(())
}
fn bounded_count(m: &Message, n: u32, max: usize) -> Result<usize> {
    let count = m.all(n).count();
    if count > max {
        return Err(ProfileError::Invalid(format!(
            "Field {n} exceeds the item limit"
        )));
    }
    Ok(count)
}
fn children(m: &Message, n: u32, max: usize) -> Result<Vec<Message>> {
    bounded_count(m, n, max)?;
    m.all(n)
        .map(|f| {
            if f.kind == 2 {
                Ok(Message::parse(&f.value)?)
            } else {
                Err(ProfileError::Invalid(format!(
                    "Field {n} must be a message"
                )))
            }
        })
        .collect()
}
fn identifier(m: &Message, n: u32) -> Result<String> {
    let id = m.child(n)?.text(1);
    if id.is_empty() || id.len() > 256 {
        return Err(ProfileError::Invalid(format!(
            "Required identity field {n} is missing or oversized"
        )));
    }
    Ok(id)
}
fn optional_id(m: &Message, n: u32) -> Result<String> {
    Ok(m.child(n)?.text(1))
}
fn boolean(m: &Message, n: u32) -> bool {
    m.uint(n) != 0
}
fn finite_nonnegative(v: f64, label: &str) -> Result<f64> {
    if !v.is_finite() || !(0.0..=315_576_000.0).contains(&v) {
        Err(ProfileError::Invalid(format!("Invalid {label}")))
    } else {
        Ok(v)
    }
}
fn dimension(v: f64) -> Result<u32> {
    if !v.is_finite() || !(1.0..=16384.0).contains(&v) {
        Err(ProfileError::Invalid("Invalid screen dimensions".into()))
    } else {
        Ok(v.round() as u32)
    }
}
fn color(m: &Message) -> Color {
    std::array::from_fn(|i| {
        let v = m.float(i as u32 + 1, 0.0);
        if v.is_finite() {
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            0
        }
    })
}
fn url(m: &Message) -> Result<String> {
    Ok(if m.field(1).is_some() {
        m.text(1)
    } else if m.field(2).is_some() {
        m.text(2)
    } else {
        m.child(4)?.text(2)
    })
}
fn add_version(m: &Message, summary: &mut ProfileSummary) -> Result<()> {
    if m.field(1).is_none() {
        return Ok(());
    }
    let app = m.child(1)?;
    let version = app.child(4)?;
    let version = ApplicationVersion {
        platform: app.uint(1),
        major: version.uint(1),
        minor: version.uint(2),
        patch: version.uint(3),
        build: version.text(4),
    };
    if !summary.application_versions.contains(&version) {
        summary.application_versions.push(version);
    }
    Ok(())
}
fn parse_workspace(m: &Message, summary: &mut ProfileSummary) -> Result<()> {
    let mut ids = HashSet::new();
    for screen in children(m, 1, MAX_SCREENS)? {
        let id = identifier(&screen, 7)?;
        if !ids.insert(id.clone()) {
            return Err(ProfileError::Invalid("Duplicate screen identity".into()));
        }
        let role = match screen.uint(2) {
            1 => Some(ScreenRole::Audience),
            2 => Some(ScreenRole::Stage),
            _ => None,
        };
        let arrangements = [3, 4, 5]
            .into_iter()
            .filter(|n| screen.field(*n).is_some())
            .collect::<Vec<_>>();
        if arrangements.len() > 1 {
            return Err(ProfileError::Invalid(
                "Screen has conflicting arrangements".into(),
            ));
        }
        let arrangement_field = arrangements.first().copied().unwrap_or(0);
        let a = screen.child(arrangement_field)?;
        let outputs = children(&a, if arrangement_field == 5 { 2 } else { 1 }, MAX_SCREENS)?
            .iter()
            .map(parse_output)
            .collect::<Result<Vec<_>>>()?;
        let arrangement = match arrangement_field {
            3 if outputs.len() > 1 => Arrangement::Mirror,
            3 => Arrangement::Single,
            4 => Arrangement::Grouped,
            5 => Arrangement::EdgeBlend,
            _ => Arrangement::Unknown,
        };
        if matches!(
            arrangement,
            Arrangement::Grouped | Arrangement::EdgeBlend | Arrangement::Unknown
        ) {
            summary.warnings.push(format!("Screen '{}' is retained as {:?} metadata and cannot yet be projected to runtime output.", screen.text(1), arrangement));
        }
        if role.is_none() {
            summary.warnings.push(format!(
                "Screen '{}' has an unsupported role.",
                screen.text(1)
            ));
        }
        if arrangement == Arrangement::Mirror {
            summary.warnings.push(format!("Screen '{}' has {} mirrored devices; runtime import creates one disabled logical placeholder.", screen.text(1), outputs.len()));
        }
        summary.screens.push(NativeScreen {
            id,
            name: screen.text(1),
            role,
            arrangement,
            rows: a.uint(2).min(u32::MAX as u64) as u32,
            columns: a.uint(3).min(u32::MAX as u64) as u32,
            outputs,
            background_color: color(&screen.child(6)?),
            background_color_enabled: boolean(&screen, 8),
        });
    }
    if summary.screens.len() > 16 {
        summary.warnings.push(
            "Only the first 16 supported logical screens can be projected to runtime output."
                .into(),
        );
    }
    summary.looks = children(m, 2, MAX_ITEMS)?
        .iter()
        .map(parse_look)
        .collect::<Result<_>>()?;
    let mut look_ids = HashSet::new();
    if summary
        .looks
        .iter()
        .any(|look| !look_ids.insert(look.id.as_str()))
    {
        return Err(ProfileError::Invalid(
            "Duplicate saved Look identity".into(),
        ));
    }
    if m.field(3).is_some() {
        summary.live_look = Some(parse_look(&m.child(3)?)?);
    }
    for mask in children(m, 4, MAX_ITEMS)? {
        summary
            .masks
            .push(slide_info(&mask.child(1)?, mask.text(2), None)?);
    }
    for assignment in children(m, 6, MAX_ITEMS)? {
        let screen = assignment.child(1)?;
        let layout = assignment.child(2)?;
        summary.stage_assignments.push(StageAssignment {
            screen_id: optional_id(&screen, 1)?,
            screen_name: screen.text(2),
            layout_id: optional_id(&layout, 1)?,
            layout_name: layout.text(2),
        });
    }
    summary.selected_library = m.text(8);
    if m.field(7).is_some() || m.field(10).is_some() {
        summary.warnings.push("Native audio routing is retained in the source file but is not applied to local audio devices.".into());
    }
    if !summary.masks.is_empty() {
        summary.warnings.push("Native mask geometry is retained in source bytes; this import does not activate masks.".into());
    }
    Ok(())
}
fn parse_output(m: &Message) -> Result<PhysicalOutput> {
    let bounds = m.child(4)?.child(2)?;
    let display = m.child(14)?;
    let mode = display.child(9)?;
    let width = if bounds.field(1).is_some() {
        bounds.double(1, 0.0)
    } else {
        mode.uint(2) as f64
    };
    let height = if bounds.field(2).is_some() {
        bounds.double(2, 0.0)
    } else {
        mode.uint(3) as f64
    };
    let refresh = mode.double(4, 0.0);
    if !refresh.is_finite() || !(0.0..=1000.0).contains(&refresh) {
        return Err(ProfileError::Invalid("Invalid display refresh rate".into()));
    }
    Ok(PhysicalOutput {
        id: identifier(m, 1)?,
        name: m.text(2),
        width: dimension(width)?,
        height: dimension(height)?,
        display_name: display.text(1),
        output_type: display.uint(8),
        refresh_rate: (refresh > 0.0).then_some(refresh),
    })
}
fn parse_look(m: &Message) -> Result<AudienceLook> {
    let mut screen_ids = HashSet::new();
    let screens = children(m, 3, MAX_SCREENS)?
        .iter()
        .map(|s| {
            let mask_id = optional_id(s, 8)?;
            let screen_id = identifier(s, 1)?;
            if !screen_ids.insert(screen_id.clone()) {
                return Err(ProfileError::Invalid(
                    "Duplicate screen identity within Look".into(),
                ));
            }
            Ok(ScreenLook {
                screen_id,
                layers: [
                    (Layer::VideoInput, boolean(s, 3)),
                    (Layer::Media, boolean(s, 4)),
                    (Layer::Slide, boolean(s, 7)),
                    (Layer::Announcements, boolean(s, 9)),
                    (
                        Layer::Props,
                        boolean(s, if s.field(10).is_some() { 10 } else { 2 }),
                    ),
                    (Layer::Messages, boolean(s, 11)),
                    (Layer::Mask, !mask_id.is_empty()),
                ]
                .into_iter()
                .collect(),
                theme_path: url(&s.child(5)?)?,
                theme_slide_id: optional_id(s, 6)?,
                mask_id,
            })
        })
        .collect::<Result<_>>()?;
    Ok(AudienceLook {
        id: identifier(m, 1)?,
        name: m.text(2),
        screens,
    })
}
fn parse_timers(m: &Message, summary: &mut ProfileSummary) -> Result<()> {
    add_version(m, summary)?;
    summary.clock_format = m.child(2)?.text(1);
    let mut ids = HashSet::new();
    for t in children(m, 3, MAX_ITEMS)? {
        let id = identifier(&t, 1)?;
        if !ids.insert(id.clone()) {
            return Err(ProfileError::Invalid("Duplicate timer identity".into()));
        }
        let config = t.child(10)?;
        let kinds = [1, 2, 3]
            .into_iter()
            .filter(|n| config.field(*n).is_some())
            .collect::<Vec<_>>();
        if kinds.len() > 1 {
            return Err(ProfileError::Invalid("Timer has conflicting kinds".into()));
        }
        let timer = match kinds.first() {
            Some(1) => NativeTimerKind::Countdown {
                duration_seconds: finite_nonnegative(
                    config.child(1)?.double(1, 0.0),
                    "countdown duration",
                )?,
            },
            Some(2) => {
                let c = config.child(2)?;
                let time = c.double(1, 0.0);
                if !time.is_finite() || !(0.0..86400.0).contains(&time) || c.uint(2) > 2 {
                    return Err(ProfileError::Invalid(
                        "Invalid countdown wall clock time".into(),
                    ));
                }
                NativeTimerKind::CountdownToTime {
                    time_of_day_seconds: time,
                    period: c.uint(2),
                }
            }
            Some(3) => {
                let c = config.child(3)?;
                NativeTimerKind::Elapsed {
                    start_seconds: finite_nonnegative(c.double(1, 0.0), "elapsed start")?,
                    end_seconds: if boolean(&c, 3) {
                        Some(finite_nonnegative(c.double(2, 0.0), "elapsed end")?)
                    } else {
                        None
                    },
                }
            }
            _ => NativeTimerKind::Unknown,
        };
        if matches!(timer, NativeTimerKind::Unknown) {
            summary
                .warnings
                .push(format!("Unknown timer '{}' retained unchanged.", t.text(2)));
        }
        summary.timers.push(NativeTimer {
            id,
            name: t.text(2),
            allows_overrun: boolean(&config, 4),
            timer,
        });
    }
    Ok(())
}
fn slide_info(m: &Message, name: String, outer_id: Option<String>) -> Result<NamedNativeSlide> {
    let size = m.child(6)?;
    let width = dimension(size.double(1, 0.0))?;
    let height = dimension(size.double(2, 0.0))?;
    Ok(NamedNativeSlide {
        id: match outer_id {
            Some(id) => id,
            None => identifier(m, 7)?,
        },
        name,
        width: width as f32,
        height: height as f32,
        element_count: bounded_count(m, 1, MAX_ELEMENTS)?,
    })
}
fn parse_stage(m: &Message, summary: &mut ProfileSummary) -> Result<()> {
    add_version(m, summary)?;
    let mut layout_ids = HashSet::new();
    for layout in children(m, 2, MAX_ITEMS)? {
        let layout_id = identifier(&layout, 1)?;
        if !layout_ids.insert(layout_id.clone()) {
            return Err(ProfileError::Invalid(
                "Duplicate Stage layout identity".into(),
            ));
        }
        let s = layout.child(3)?;
        let info = slide_info(&s, layout.text(2), Some(identifier(&layout, 1)?))?;
        let elements = children(&s, 1, MAX_ELEMENTS)?
            .iter()
            .map(|element| {
                let g = element.child(1)?;
                let frame = g.child(3)?;
                let point = frame.child(1)?;
                let size = frame.child(2)?;
                let coords = [
                    point.double(1, 0.0),
                    point.double(2, 0.0),
                    size.double(1, 0.0),
                    size.double(2, 0.0),
                ];
                if !coords
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= 1_000_000.0)
                    || coords[2] < 0.0
                    || coords[3] < 0.0
                {
                    return Err(ProfileError::Invalid(
                        "Invalid Stage object geometry".into(),
                    ));
                }
                let links = children(element, 6, MAX_ITEMS)?
                    .iter()
                    .map(parse_link)
                    .collect::<Result<_>>()?;
                Ok(StageElement {
                    id: identifier(&g, 1)?,
                    name: g.text(2),
                    rect: Rect {
                        x: coords[0] as f32,
                        y: coords[1] as f32,
                        width: coords[2] as f32,
                        height: coords[3] as f32,
                    },
                    links,
                })
            })
            .collect::<Result<_>>()?;
        summary.stage_layouts.push(StageLayout {
            slide: info,
            elements,
        });
    }
    if !summary.stage_layouts.is_empty() {
        summary.warnings.push("Stage projection uses supported text/shape/image styling and dynamic links; visibility rules, effects, advanced typography and unrecognized link types remain in native source bytes.".into());
    }
    Ok(())
}
fn parse_link(m: &Message) -> Result<StageDataLink> {
    let Some(f) = m.fields.last() else {
        return Ok(StageDataLink::Unsupported { field: 0 });
    };
    let c = m.child(f.number)?;
    Ok(match f.number {
        3 => StageDataLink::Timer {
            timer_id: optional_id(&c, 1)?,
        },
        4 => StageDataLink::Clock,
        10 => StageDataLink::SlideText {
            next: c.uint(1) == 1,
            notes: c.uint(2) == 1,
            matching_name: (c.uint(2) == 2).then(|| c.text(4)),
            transform: c.uint(5),
        },
        11 => StageDataLink::StageMessage,
        12 if c.uint(5) == 0 => StageDataLink::VideoRemaining,
        13 => StageDataLink::SlideImage {
            next: c.uint(1) == 1,
        },
        15 => StageDataLink::GroupName { source: c.uint(1) },
        20 if c.field(1).is_some() && c.field(2).is_none() => StageDataLink::CaptureStatus,
        23 => StageDataLink::AudioRemaining,
        24 => StageDataLink::Presentation,
        25 => StageDataLink::SlideLabel {
            next: c.uint(1) == 1,
        },
        n => StageDataLink::Unsupported { field: n },
    })
}
fn parse_keys(m: &Message, summary: &mut ProfileSummary) -> Result<()> {
    add_version(m, summary)?;
    for (field, platform) in [(2, "all"), (3, "macos"), (4, "windows")] {
        for key in children(m, field, MAX_ITEMS)? {
            let k = key.child(1)?;
            let Some(target) = key
                .fields
                .iter()
                .rev()
                .find(|f| (100..=106).contains(&f.number))
            else {
                continue;
            };
            let (target_id, target_name) = if target.number == 100 {
                (String::new(), key.text(100))
            } else {
                let t = key.child(target.number)?;
                (optional_id(&t, 1)?, t.text(2))
            };
            let mut modifier_flags = Vec::new();
            for flag in k.all(2) {
                if flag.kind == 0 {
                    modifier_flags.push(
                        Message {
                            fields: vec![flag.clone()],
                        }
                        .uint(2),
                    );
                } else if flag.kind == 2 {
                    modifier_flags.extend(parse_packed_uints(&flag.value)?);
                } else {
                    return Err(ProfileError::Invalid("Invalid keyboard modifiers".into()));
                }
            }
            if modifier_flags.iter().any(|f| *f > 4) {
                summary
                    .warnings
                    .push("Unknown native keyboard modifier is retained as metadata.".into());
            }
            summary.key_mappings.push(KeyMapping {
                key: k.text(1),
                modifier_flags,
                platform: platform.into(),
                target_field: target.number,
                target_id,
                target_name,
            });
        }
    }
    Ok(())
}
fn parse_packed_uints(bytes: &[u8]) -> Result<Vec<u64>> {
    let mut result = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let mut value = 0;
        let mut finished = false;
        for shift in 0..10 {
            let byte = *bytes.get(pos).ok_or_else(|| {
                ProfileError::Invalid("Truncated packed keyboard modifier".into())
            })?;
            pos += 1;
            if shift == 9 && byte > 1 {
                return Err(ProfileError::Invalid("Packed integer overflow".into()));
            }
            value |= ((byte & 0x7f) as u64) << (shift * 7);
            if byte & 0x80 == 0 {
                finished = true;
                break;
            }
        }
        if !finished {
            return Err(ProfileError::Invalid("Packed integer overflow".into()));
        }
        if result.len() >= 64 {
            return Err(ProfileError::Invalid("Keyboard modifier limit".into()));
        }
        result.push(value);
    }
    Ok(result)
}

/// Temporary adapter for the common native graphics importer/patcher. Its synthetic
/// Presentation envelope is never returned as a native Stage document.
fn stage_presentation(native: &Message) -> Result<Message> {
    let layout_id = identifier(native, 1)?;
    let mut id = Message::default();
    id.set_text(1, &layout_id);
    let mut base = native.child(3)?;
    if base.child(7)?.text(1).is_empty() {
        base.set_child(7, &id);
    }
    let mut presentation_slide = Message::default();
    presentation_slide.set_child(1, &base);
    let mut slide_type = Message::default();
    slide_type.set_child(2, &presentation_slide);
    let mut action = Message::default();
    action.set_child(23, &slide_type);
    let mut cue = Message::default();
    cue.set_child(1, &id);
    cue.set_text(2, &native.text(2));
    cue.set_child(10, &action);
    let mut presentation = Message::default();
    presentation.set_child(2, &id);
    presentation.set_text(3, &native.text(2));
    presentation.set_child(13, &cue);
    Ok(presentation)
}

/// Reuse the presentation importer's text and graphics projection.
fn project_stage_layouts(
    m: &Message,
    summary: &mut ProfileSummary,
) -> Result<Vec<presenter_core::StageLayout>> {
    use presenter_core::{
        ObjectContent, StageBinding, StageClockFormat, StageSource, StageTextSource,
        StageTextTransform, StageTimerFormat,
    };
    let mut layouts = Vec::new();
    for native in children(m, 2, MAX_ITEMS)? {
        let layout_id = identifier(&native, 1)?;
        let name = native.text(2);
        let base = native.child(3)?;
        let presentation = stage_presentation(&native)?;
        let parsed = match ProDocument::parse(&presentation.encode()) {
            Ok(p) => p,
            Err(error) => {
                summary.warnings.push(format!(
                    "Stage layout '{name}' cannot be projected: {error}; the original is retained."
                ));
                continue;
            }
        };
        for warning in parsed
            .warnings()
            .iter()
            .filter(|w| !w.starts_with("Native compatibility"))
        {
            summary
                .warnings
                .push(format!("Stage projection: {warning}"));
        }
        let Some(slide) = parsed.presentation().slides.into_iter().next() else {
            continue;
        };
        let mut bindings = Vec::new();
        for element in children(&base, 1, MAX_ELEMENTS)? {
            let graphic = element.child(1)?;
            let object_id = identifier(&graphic, 1)?;
            let Some(object) = slide.objects.iter().find(|o| o.id == object_id) else {
                continue;
            };
            let mut content_sources = Vec::new();
            for link in children(&element, 6, MAX_ITEMS)? {
                let Some(property) = link.fields.last().map(|f| f.number) else {
                    continue;
                };
                let config = link.child(property)?;
                let source = match property {
                    3 => {
                        let timer_id = optional_id(&config, 1)?;
                        if timer_id.is_empty() {
                            summary.warnings.push(format!("Stage layout '{name}': an unnamed timer identity cannot be projected."));
                            continue;
                        }
                        let format = config.child(3)?;
                        StageSource::Timer {
                            timer_id,
                            format: if format.uint(1) != 0 {
                                StageTimerFormat::HoursMinutesSeconds
                            } else if format.uint(2) == 0 && format.uint(3) != 0 {
                                StageTimerFormat::Seconds
                            } else {
                                StageTimerFormat::MinutesSeconds
                            },
                        }
                    }
                    4 => {
                        let native_format = config.text(1);
                        let format = match native_format.as_str() {
                            "HH:mm" | "H:mm" => StageClockFormat::HoursMinutes24,
                            "h:mm a" | "hh:mm a" => StageClockFormat::HoursMinutes12,
                            "h:mm:ss a" | "hh:mm:ss a" => StageClockFormat::HoursMinutesSeconds12,
                            "" | "HH:mm:ss" | "H:mm:ss" => StageClockFormat::HoursMinutesSeconds24,
                            _ => {
                                summary.warnings.push(format!("Stage layout '{name}': a native clock format uses the default 24-hour projection."));
                                StageClockFormat::HoursMinutesSeconds24
                            }
                        };
                        StageSource::Clock { format }
                    }
                    10 => {
                        if config.uint(1) > 1 || config.uint(2) > 2 || config.uint(5) > 3 {
                            summary.warnings.push(format!("Stage layout '{name}': an unknown slide-text source is retained without activation."));
                            continue;
                        }
                        let source = match config.uint(2) {
                            1 => StageTextSource::Notes,
                            2 => StageTextSource::NamedObject {
                                name: config.text(4),
                            },
                            _ => StageTextSource::Text,
                        };
                        let transform = match config.uint(5) {
                            1 => StageTextTransform::RemoveLineReturns,
                            2 => StageTextTransform::OneWordPerLine,
                            3 => StageTextTransform::OneCharacterPerLine,
                            _ => StageTextTransform::None,
                        };
                        StageSource::SlideText {
                            next: config.uint(1) == 1,
                            source,
                            transform,
                        }
                    }
                    11 => {
                        if boolean(&config, 1) {
                            summary.warnings.push(format!("Stage layout '{name}': native message flashing is retained without activation."));
                        }
                        StageSource::StageMessage
                    }
                    // The live video clock is the presentation channel only.
                    // Never substitute it for the independent announcement channel.
                    12 | 23 if property == 23 || config.uint(5) == 0 => {
                        if !config.fields.is_empty() {
                            summary.warnings.push(format!("Stage layout '{name}': media countdown uses the Studio format. Native formatting, colour triggers and loop filtering remain in the source."));
                        }
                        if property == 12 {
                            StageSource::VideoRemaining
                        } else {
                            StageSource::AudioRemaining
                        }
                    }
                    13 if config.uint(1) <= 1 => {
                        if object.rotation != 0.0 {
                            summary.warnings.push(format!("Stage layout '{name}': rotated slide-image binding is retained without activation."));
                            continue;
                        }
                        StageSource::SlideImage {
                            next: config.uint(1) == 1,
                        }
                    }
                    15 if config.uint(1) <= 1 => StageSource::GroupName {
                        next: config.uint(1) == 1,
                    },
                    20 if config.field(1).is_some() && config.field(2).is_none() => {
                        StageSource::CaptureStatus
                    }
                    24 if config.uint(1) == 0 => StageSource::Presentation,
                    25 if config.uint(1) <= 1 => StageSource::SlideLabel {
                        next: config.uint(1) == 1,
                    },
                    unsupported => {
                        summary.warnings.push(format!("Stage layout '{name}': dynamic link field {unsupported} remains in native source and is not activated."));
                        continue;
                    }
                };
                if !matches!(source, StageSource::SlideImage { .. })
                    && !matches!(object.content, ObjectContent::Text { .. })
                {
                    summary.warnings.push(format!("Stage layout '{name}': a text binding on a non-text object is not activated."));
                    continue;
                }
                content_sources.push(source);
            }
            if content_sources.len() > 1 {
                summary.warnings.push(format!("Stage layout '{name}': competing content links on one object are retained without activation."));
            } else if let Some(source) = content_sources.pop() {
                bindings.push(StageBinding { object_id, source });
            }
        }
        let layout = presenter_core::StageLayout {
            id: layout_id,
            name: name.clone(),
            slide,
            bindings,
        };
        match layout.validate() {
            Ok(()) => layouts.push(layout),
            Err(error) => summary.warnings.push(format!(
                "Stage layout '{name}' cannot be projected: {error}; the original is retained."
            )),
        }
    }
    Ok(layouts)
}
