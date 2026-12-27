//! Device-independent Stage layouts and dynamic content resolution.
use crate::{LiveState, ObjectContent, Presentation, ShowTimer, Slide, Workspace};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageLayout {
    pub id: String,
    pub name: String,
    pub slide: Slide,
    #[serde(default)]
    pub bindings: Vec<StageBinding>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageBinding {
    pub object_id: String,
    pub source: StageSource,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StageSource {
    SlideText {
        next: bool,
        source: StageTextSource,
        transform: StageTextTransform,
    },
    SlideImage {
        next: bool,
    },
    ScreenPreview {
        output_id: String,
    },
    Clock {
        format: StageClockFormat,
    },
    Timer {
        timer_id: String,
        format: StageTimerFormat,
    },
    StageMessage,
    VideoRemaining,
    AudioRemaining,
    PlaybackMarker {
        target: StageMarkerTarget,
        #[serde(default)]
        channel: StageMarkerChannel,
        #[serde(default)]
        display: StageMarkerDisplay,
    },
    CaptureStatus,
    FirstTimer,
    Presentation,
    GroupName {
        next: bool,
    },
    SlideLabel {
        next: bool,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageMarkerTarget {
    First,
    Previous,
    Next,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageMarkerChannel {
    #[default]
    Auto,
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageMarkerDisplay {
    #[default]
    Time,
    Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageMediaPosition {
    pub source_ms: u32,
    /// A decoder can know the position before it discovers the duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StageTextSource {
    #[default]
    Text,
    Notes,
    NamedObject {
        name: String,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageTextTransform {
    #[default]
    None,
    RemoveLineReturns,
    OneWordPerLine,
    OneCharacterPerLine,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageClockFormat {
    #[default]
    HoursMinutesSeconds24,
    HoursMinutes24,
    HoursMinutesSeconds12,
    HoursMinutes12,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageTimerFormat {
    #[default]
    MinutesSeconds,
    HoursMinutesSeconds,
    Seconds,
}
#[derive(Debug, Clone, Copy, Default)]
pub struct StageClock {
    pub hour24: u8,
    pub minute: u8,
    pub second: u8,
}
/// Slide images remain separate snapshots; the renderer paints them in the placeholder's
/// position and stacking order instead of flattening them into a static bitmap.
#[derive(Debug, Clone)]
pub struct ResolvedStage {
    pub slide: Slide,
    pub slide_images: BTreeMap<String, Option<Slide>>,
    pub screen_previews: BTreeMap<String, String>,
}

/// Resolve only configured logical Audience screens. Do not follow a Stage
/// assignment, projected device or fallback to a different screen on removal.
pub fn stage_preview_output<'a>(
    outputs: &'a [crate::OutputConfig],
    id: &str,
) -> Option<&'a crate::OutputConfig> {
    outputs.iter().find(|o| {
        o.id == id
            && o.role == crate::ScreenRole::Audience
            && o.enabled
            && !o.routing.disabled
            && o.projection.is_none()
    })
}

impl StageLayout {
    pub fn screen_preview_ids(&self) -> impl Iterator<Item = &str> {
        self.bindings.iter().filter_map(|b| match &b.source {
            StageSource::ScreenPreview { output_id }
                if self
                    .slide
                    .objects
                    .iter()
                    .any(|o| o.visible && o.id == b.object_id) =>
            {
                Some(output_id.as_str())
            }
            _ => None,
        })
    }
    pub fn validate(&self) -> Result<(), String> {
        valid_id(&self.id)?;
        if self.name.len() > 1024 || self.bindings.len() > 4096 || self.slide.objects.len() > 4096 {
            return Err("Stage layout size limit".into());
        }
        Workspace {
            presentations: vec![Presentation {
                copyright: Default::default(),
                announcement: false,
                id: "stage-validation".into(),
                name: String::new(),
                category: String::new(),
                slides: vec![self.slide.clone()],
                arrangements: vec![],
                selected_arrangement: None,
                source_path: None,
            }],
            ..Default::default()
        }
        .validate()?;
        let mut object_ids = HashSet::new();
        for object in &self.slide.objects {
            valid_id(&object.id)?;
            if !object_ids.insert(object.id.as_str()) {
                return Err("Duplicate Stage object identifier".into());
            }
        }
        let mut bound = HashSet::new();
        for binding in &self.bindings {
            if !bound.insert(binding.object_id.as_str()) {
                return Err("Stage object has more than one content binding".into());
            }
            let object = self
                .slide
                .objects
                .iter()
                .find(|o| o.id == binding.object_id)
                .ok_or("Stage binding references a missing object")?;
            let visual = matches!(
                binding.source,
                StageSource::SlideImage { .. } | StageSource::ScreenPreview { .. }
            );
            if visual && object.rotation != 0.0 {
                return Err("Rotated Stage preview objects are not supported".into());
            }
            if !visual && !matches!(object.content, ObjectContent::Text { .. }) {
                return Err("Stage text binding requires a text object".into());
            }
            match &binding.source {
                StageSource::ScreenPreview { output_id } => valid_id(output_id)?,
                StageSource::Timer { timer_id, .. } => valid_id(timer_id)?,
                StageSource::SlideText {
                    source: StageTextSource::NamedObject { name },
                    ..
                } if name.is_empty() || name.len() > 1024 => {
                    return Err("Invalid Stage source object name".into());
                }
                _ => {}
            }
        }
        Ok(())
    }
}
pub fn validate_stage_layouts(
    layouts: &[StageLayout],
    assignments: &BTreeMap<String, String>,
) -> Result<(), String> {
    if layouts.len() > 256 || assignments.len() > 64 {
        return Err("Stage layout/assignment limit".into());
    }
    let mut ids = HashSet::new();
    for layout in layouts {
        if !ids.insert(layout.id.as_str()) {
            return Err("Duplicate Stage layout identifier".into());
        }
        layout.validate()?;
    }
    for (screen, layout) in assignments {
        valid_id(screen)?;
        if !ids.contains(layout.as_str()) {
            return Err("Stage assignment references a missing layout".into());
        }
    }
    Ok(())
}
fn valid_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 256 {
        Err("Stage identifiers must contain 1–256 bytes".into())
    } else {
        Ok(())
    }
}

fn stage_duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn marker_value(
    live: &LiveState,
    target: StageMarkerTarget,
    channel: StageMarkerChannel,
    display: StageMarkerDisplay,
) -> Option<String> {
    let eligible = |asset: &crate::MediaAsset, pos: StageMediaPosition, ms: u32| {
        asset.presentation.contains_time(ms) && pos.end_ms.is_none_or(|end| ms <= end)
    };
    let video = live
        .media
        .as_ref()
        .filter(|a| a.kind == crate::MediaKind::Video)
        .zip(live.video_position);
    let audio = live
        .audio
        .as_ref()
        .filter(|a| a.kind == crate::MediaKind::Audio)
        .zip(live.audio_position);
    let (asset, pos) = match channel {
        StageMarkerChannel::Video => video,
        StageMarkerChannel::Audio => audio,
        // Preserve the selected track at its first/last marker. A missing
        // previous/next marker should never silently switch to another clock.
        StageMarkerChannel::Auto => video
            .filter(|(asset, pos)| {
                asset
                    .markers
                    .iter()
                    .any(|m| eligible(asset, *pos, m.source_ms))
            })
            .or(audio),
    }?;
    let markers = asset
        .markers
        .iter()
        .filter(|m| eligible(asset, pos, m.source_ms));
    // Marker storage order can differ from the timeline after dragging a marker.
    // At a marker, Previous is the one just reached and Next is strictly ahead.
    let marker = match target {
        StageMarkerTarget::First => markers.min_by_key(|m| m.source_ms),
        StageMarkerTarget::Previous => markers
            .filter(|m| m.source_ms <= pos.source_ms)
            .max_by_key(|m| m.source_ms),
        StageMarkerTarget::Next => markers
            .filter(|m| m.source_ms > pos.source_ms)
            .min_by_key(|m| m.source_ms),
        StageMarkerTarget::Last => markers.max_by_key(|m| m.source_ms),
    }?;
    if display == StageMarkerDisplay::Name {
        return Some(marker.name.clone());
    }
    // Round once at millisecond resolution so frame positions near an exact
    // second do not add a second due to floating-point subtraction.
    let elapsed = |ms| (asset.presentation.elapsed_seconds(ms) * 1000.).round() as u64;
    let now = elapsed(pos.source_ms);
    let at = elapsed(marker.source_ms);
    if at >= now {
        Some(stage_duration((at - now).div_ceil(1000)))
    } else {
        let seconds = (now - at) / 1000;
        let sign = if seconds > 0 { "−" } else { "" };
        Some(format!("{sign}{}", stage_duration(seconds)))
    }
}

pub fn resolve_stage(layout: &StageLayout, live: &LiveState, clock: StageClock) -> ResolvedStage {
    let mut resolved = ResolvedStage {
        slide: layout.slide.clone(),
        slide_images: BTreeMap::new(),
        screen_previews: BTreeMap::new(),
    };
    for binding in &layout.bindings {
        let Some(object) = resolved
            .slide
            .objects
            .iter_mut()
            .find(|o| o.id == binding.object_id)
        else {
            continue;
        };
        let selected = |next: bool| {
            if next {
                live.next.as_ref()
            } else {
                live.current.as_ref()
            }
        };
        let value = match &binding.source {
            StageSource::ScreenPreview { output_id } => {
                resolved
                    .screen_previews
                    .insert(binding.object_id.clone(), output_id.clone());
                continue;
            }
            StageSource::SlideImage { next } => {
                resolved
                    .slide_images
                    .insert(binding.object_id.clone(), selected(*next).cloned());
                continue;
            }
            StageSource::SlideText {
                next,
                source,
                transform,
            } => {
                let text = selected(*next)
                    .map(|slide| match source {
                        StageTextSource::Text => slide.plain_text(),
                        StageTextSource::Notes => slide.notes.clone(),
                        StageTextSource::NamedObject { name } => slide
                            .objects
                            .iter()
                            .filter(|o| &o.name == name)
                            .filter_map(|o| match &o.content {
                                ObjectContent::Text { text } => Some(text.text.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("\n"),
                    })
                    .unwrap_or_default();
                match transform {
                    StageTextTransform::None => text,
                    StageTextTransform::RemoveLineReturns => {
                        text.replace("\r\n", " ").replace(['\r', '\n'], " ")
                    }
                    StageTextTransform::OneWordPerLine => {
                        text.split_whitespace().collect::<Vec<_>>().join("\n")
                    }
                    StageTextTransform::OneCharacterPerLine => text
                        .graphemes(true)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                        .join("\n"),
                }
            }
            StageSource::Clock { format } => format_clock(clock, *format),
            StageSource::Timer { timer_id, format } => live
                .timers
                .iter()
                .find(|t| &t.id == timer_id)
                .map(|t| format_stage_timer(t, *format))
                .unwrap_or_default(),
            StageSource::FirstTimer => live
                .timers
                .first()
                .map(|t| {
                    let value = format_stage_timer(t, StageTimerFormat::MinutesSeconds);
                    value.strip_prefix('0').unwrap_or(&value).to_string()
                })
                .unwrap_or_else(|| "00:00".into()),
            StageSource::CaptureStatus => live.capture_status.clone(),
            StageSource::PlaybackMarker {
                target,
                channel,
                display,
            } => marker_value(live, *target, *channel, *display).unwrap_or_default(),
            StageSource::VideoRemaining => {
                stage_duration(live.video_remaining_seconds.unwrap_or(0))
            }
            StageSource::AudioRemaining => {
                stage_duration(live.audio_remaining_seconds.unwrap_or(0))
            }
            StageSource::StageMessage => {
                if live.stage_message.is_empty() {
                    object.visible = false;
                }
                live.stage_message.clone()
            }
            StageSource::Presentation => live.presentation_name.clone(),
            StageSource::GroupName { next } => {
                selected(*next).map(|s| s.group.clone()).unwrap_or_default()
            }
            StageSource::SlideLabel { next } => {
                selected(*next).map(|s| s.name.clone()).unwrap_or_default()
            }
        };
        if let ObjectContent::Text { text } = &mut object.content {
            text.text = value;
            // Tint the resolved copy only. Reset restores the designer's
            // colour and never changes the stored Stage template.
            let timer = match &binding.source {
                StageSource::FirstTimer => live.timers.first(),
                StageSource::Timer { timer_id, .. } => {
                    live.timers.iter().find(|t| &t.id == timer_id)
                }
                _ => None,
            };
            if timer.is_some_and(ShowTimer::overrun) {
                text.color = [255, 90, 90, 255];
            }
            // Template byte ranges belong to the placeholder text, not the dynamic content.
            // Preserve the object-level style and avoid invalid or misleading stale ranges.
            text.spans.clear();
        }
    }
    resolved
}
pub fn format_stage_timer(timer: &ShowTimer, format: StageTimerFormat) -> String {
    let seconds = if timer.remaining_seconds.is_finite() {
        timer.display_seconds()
    } else {
        0
    };
    let sign = if timer.remaining_seconds < 0.0 {
        "−"
    } else {
        ""
    };
    match format {
        StageTimerFormat::MinutesSeconds => {
            format!("{sign}{:02}:{:02}", seconds / 60, seconds % 60)
        }
        StageTimerFormat::HoursMinutesSeconds => format!(
            "{sign}{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        ),
        StageTimerFormat::Seconds => format!("{sign}{seconds}"),
    }
}
fn format_clock(clock: StageClock, format: StageClockFormat) -> String {
    let hours = clock.hour24 % 24;
    let minutes = clock.minute % 60;
    let seconds = clock.second % 60;
    match format {
        StageClockFormat::HoursMinutesSeconds24 => format!("{hours:02}:{minutes:02}:{seconds:02}"),
        StageClockFormat::HoursMinutes24 => format!("{hours:02}:{minutes:02}"),
        StageClockFormat::HoursMinutesSeconds12 | StageClockFormat::HoursMinutes12 => {
            let period = if hours < 12 { "AM" } else { "PM" };
            let h = if hours.is_multiple_of(12) {
                12
            } else {
                hours % 12
            };
            if format == StageClockFormat::HoursMinutesSeconds12 {
                format!("{h}:{minutes:02}:{seconds:02} {period}")
            } else {
                format!("{h}:{minutes:02} {period}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, StageBinding, StageSource, new_id};
    fn layout(source: StageSource) -> StageLayout {
        let mut slide = Slide::text("Stage", "placeholder", "");
        slide.objects[0].id = "binding".into();
        StageLayout {
            id: "layout".into(),
            name: "Stage layout".into(),
            slide,
            bindings: vec![StageBinding {
                object_id: "binding".into(),
                source,
            }],
        }
    }
    fn current() -> LiveState {
        let mut current = Slide::text("Verse label", "Текущий\nслайд", "Verse");
        current.notes = "Speaker notes".into();
        let mut next = Slide::text("Chorus label", "Следующий", "Chorus");
        next.notes = "Next notes".into();
        LiveState {
            current: Some(current),
            next: Some(next),
            presentation_name: "Presentation".into(),
            stage_message: "Attention".into(),
            timers: vec![ShowTimer {
                timing: Default::default(),
                local_minute: None,
                id: "timer".into(),
                name: "Timer".into(),
                duration_seconds: 4000.0,
                remaining_seconds: 3661.4,
                running: true,
            }],
            ..Default::default()
        }
    }
    fn text(source: StageSource) -> String {
        resolve_stage(
            &layout(source),
            &current(),
            StageClock {
                hour24: 13,
                minute: 5,
                second: 9,
            },
        )
        .slide
        .plain_text()
    }
    #[test]
    fn stage_screen_preview_roundtrip_and_resolution_never_follow_stage_or_missing_outputs() {
        use crate::{OutputConfig, ScreenRole};
        let mut output = OutputConfig::placeholder("Hall", ScreenRole::Audience);
        output.enabled = true;
        let mut source = layout(StageSource::ScreenPreview {
            output_id: output.id.clone(),
        });
        source.validate().unwrap();
        let json = serde_json::to_string(&source).unwrap();
        assert!(json.contains("screen_preview"));
        assert_eq!(serde_json::from_str::<StageLayout>(&json).unwrap(), source);
        let resolved = resolve_stage(&source, &current(), StageClock::default());
        assert_eq!(resolved.screen_previews["binding"], output.id);
        assert!(resolved.slide_images.is_empty());
        let lookup =
            |o: &OutputConfig| stage_preview_output(std::slice::from_ref(o), &o.id).is_some();
        assert!(lookup(&output));
        assert!(stage_preview_output(std::slice::from_ref(&output), "missing").is_none());
        output.enabled = false;
        assert!(!lookup(&output));
        output.enabled = true;
        output.routing.disabled = true;
        assert!(!lookup(&output));
        output.routing.disabled = false;
        output.projection = Some(Default::default());
        assert!(!lookup(&output));
        output.projection = None;
        output.role = ScreenRole::Stage;
        assert!(!lookup(&output));
        source.slide.objects[0].visible = false;
        assert_eq!(source.screen_preview_ids().count(), 0);
        source.slide.objects[0].rotation = 15.;
        assert!(source.validate().is_err());
        assert!(
            layout(StageSource::ScreenPreview {
                output_id: String::new()
            })
            .validate()
            .is_err()
        );
    }

    #[test]
    fn dynamic_content_resolves_current_next_notes_and_labels() {
        assert_eq!(
            text(StageSource::SlideText {
                next: false,
                source: StageTextSource::Text,
                transform: StageTextTransform::None
            }),
            "Текущий\nслайд"
        );
        assert_eq!(
            text(StageSource::SlideText {
                next: true,
                source: StageTextSource::Notes,
                transform: StageTextTransform::None
            }),
            "Next notes"
        );
        assert_eq!(text(StageSource::GroupName { next: true }), "Chorus");
        assert_eq!(text(StageSource::SlideLabel { next: false }), "Verse label");
        assert_eq!(text(StageSource::Presentation), "Presentation");
        assert_eq!(text(StageSource::StageMessage), "Attention");
    }
    #[test]
    fn text_transforms_and_matching_object_are_deterministic() {
        assert_eq!(
            text(StageSource::SlideText {
                next: false,
                source: StageTextSource::Text,
                transform: StageTextTransform::OneWordPerLine
            }),
            "Текущий\nслайд"
        );
        assert_eq!(
            text(StageSource::SlideText {
                next: false,
                source: StageTextSource::NamedObject {
                    name: "Text".into()
                },
                transform: StageTextTransform::RemoveLineReturns
            }),
            "Текущий слайд"
        );
        assert_eq!(
            text(StageSource::SlideText {
                next: false,
                source: StageTextSource::NamedObject {
                    name: "missing".into()
                },
                transform: StageTextTransform::None
            }),
            ""
        );
    }
    #[test]
    fn dynamic_text_discards_template_spans_and_keeps_style() {
        let mut l = layout(StageSource::StageMessage);
        if let ObjectContent::Text { text } = &mut l.slide.objects[0].content {
            text.bold = true;
            text.spans.push(crate::TextSpan {
                start: 0,
                end: 11,
                color: Some([1, 2, 3, 4]),
                font_size: None,
                bold: None,
                italic: None,
            });
        }
        let r = resolve_stage(&l, &current(), StageClock::default());
        if let ObjectContent::Text { text } = &r.slide.objects[0].content {
            assert!(text.bold);
            assert!(text.spans.is_empty());
        } else {
            panic!("expected text");
        }
    }
    #[test]
    fn clocks_and_timer_formats_cover_time_boundaries() {
        assert_eq!(
            text(StageSource::Clock {
                format: StageClockFormat::HoursMinutesSeconds24
            }),
            "13:05:09"
        );
        assert_eq!(
            text(StageSource::Clock {
                format: StageClockFormat::HoursMinutes12
            }),
            "1:05 PM"
        );
        assert_eq!(
            text(StageSource::Timer {
                timer_id: "timer".into(),
                format: StageTimerFormat::HoursMinutesSeconds
            }),
            "01:01:02"
        );
        let timer = ShowTimer {
            timing: Default::default(),
            local_minute: None,
            id: new_id(),
            name: String::new(),
            duration_seconds: 1.0,
            remaining_seconds: -0.1,
            running: true,
        };
        assert_eq!(
            format_stage_timer(&timer, StageTimerFormat::MinutesSeconds),
            "−00:01"
        );
    }
    #[test]
    fn missing_source_is_empty_and_slide_images_remain_live_snapshots() {
        let l = layout(StageSource::SlideImage { next: true });
        let live = current();
        let r = resolve_stage(&l, &live, StageClock::default());
        assert_eq!(
            r.slide_images["binding"].as_ref().unwrap().plain_text(),
            "Следующий"
        );
        let r = resolve_stage(&l, &LiveState::default(), StageClock::default());
        assert!(r.slide_images["binding"].is_none());
        assert_eq!(
            resolve_stage(
                &layout(StageSource::StageMessage),
                &LiveState::default(),
                StageClock::default()
            )
            .slide
            .plain_text(),
            ""
        );
    }
    #[test]
    fn invalid_layout_update_retains_last_confirmed_show() {
        let good = layout(StageSource::StageMessage);
        let mut live = current();
        live.apply(Command::SetStageLayouts {
            layouts: vec![good.clone()],
            assignments: [("stage-screen".into(), good.id.clone())].into(),
        })
        .unwrap();
        let revision = live.revision;
        let mut invalid = good.clone();
        invalid.slide.objects[0].rect.width = f32::NAN;
        assert!(
            live.apply(Command::SetStageLayouts {
                layouts: vec![invalid],
                assignments: BTreeMap::new()
            })
            .is_err()
        );
        assert_eq!(live.stage_layouts, vec![good]);
        assert_eq!(live.revision, revision);
        assert_eq!(
            live.current.as_ref().unwrap().plain_text(),
            "Текущий\nслайд"
        );
    }
    #[test]
    fn validation_rejects_missing_and_duplicate_bindings_or_assignments() {
        let good = layout(StageSource::StageMessage);
        good.validate().unwrap();
        let mut bad = good.clone();
        bad.bindings[0].object_id = "missing".into();
        assert!(bad.validate().is_err());
        let mut bad = good.clone();
        bad.bindings.push(bad.bindings[0].clone());
        assert!(bad.validate().is_err());
        let mut bad = good.clone();
        bad.slide.objects[0].content = ObjectContent::Image {
            path: "x.png".into(),
            opacity: 1.0,
        };
        assert!(bad.validate().is_err());
        assert!(validate_stage_layouts(&[good.clone(), good.clone()], &BTreeMap::new()).is_err());
        assert!(
            validate_stage_layouts(&[good], &[("screen".into(), "missing".into())].into()).is_err()
        );
    }
    #[test]
    fn workspace_and_old_live_state_deserialize_without_stage_fields() {
        let mut value = serde_json::to_value(Workspace::default()).unwrap();
        value.as_object_mut().unwrap().remove("stage_layouts");
        value.as_object_mut().unwrap().remove("stage_assignments");
        let ws: Workspace = serde_json::from_value(value).unwrap();
        assert!(ws.stage_layouts.is_empty());
        let mut value = serde_json::to_value(LiveState::default()).unwrap();
        value.as_object_mut().unwrap().remove("stage_layouts");
        value.as_object_mut().unwrap().remove("stage_assignments");
        let live: LiveState = serde_json::from_value(value).unwrap();
        assert!(live.stage_assignments.is_empty());
    }
}

#[cfg(test)]
mod grapheme_tests {
    use super::*;
    #[test]
    fn one_character_per_line_keeps_combining_marks_and_joined_emoji() {
        let mut slide = Slide::text("Stage", "", "");
        let object_id = slide.objects[0].id.clone();
        let layout = StageLayout {
            id: "layout".into(),
            name: "Stage".into(),
            slide: slide.clone(),
            bindings: vec![StageBinding {
                object_id,
                source: StageSource::SlideText {
                    next: false,
                    source: StageTextSource::Text,
                    transform: StageTextTransform::OneCharacterPerLine,
                },
            }],
        };
        if let ObjectContent::Text { text } = &mut slide.objects[0].content {
            text.text = "е\u{301}👨‍👩‍👧".into();
        }
        let live = LiveState {
            current: Some(slide),
            ..Default::default()
        };
        assert_eq!(
            resolve_stage(&layout, &live, StageClock::default())
                .slide
                .plain_text(),
            "е\u{301}\n👨‍👩‍👧"
        );
    }
}

#[cfg(test)]
mod fill_tests {
    use crate::*;
    #[test]
    fn object_fill_opacity_and_backward_compatibility_are_validated() {
        let mut ws = Workspace::demo();
        for invalid in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            ws.presentations[0].slides[0].objects[0].fill = Some(ObjectFill::Image {
                path: "fill.png".into(),
                opacity: invalid,
            });
            assert!(ws.validate().is_err());
        }
        ws.presentations[0].slides[0].objects[0].fill = Some(ObjectFill::Image {
            path: "fill.png".into(),
            opacity: 0.5,
        });
        ws.validate().unwrap();
        let mut json = serde_json::to_value(Slide::text("Slide", "Text", "")).unwrap();
        json["objects"][0].as_object_mut().unwrap().remove("fill");
        let slide: Slide = serde_json::from_value(json).unwrap();
        assert_eq!(slide.objects[0].fill, None);
    }
}

#[cfg(test)]
mod native_source_tests {
    use crate::*;
    #[test]
    fn native_source_descriptors_require_unique_bounded_identity_and_kind() {
        let mut ws = Workspace::demo();
        let source = NativeSource {
            id: "configuration:workspace".into(),
            name: "Workspace".into(),
            kind: "configuration/workspace".into(),
        };
        ws.native_sources.push(source.clone());
        ws.validate().unwrap();
        ws.native_sources.push(source.clone());
        assert!(ws.validate().is_err());
        ws.native_sources.pop();
        ws.native_sources[0].id = ws.presentations[0].id.clone();
        assert!(ws.validate().is_err());
        ws.native_sources[0] = source.clone();
        ws.native_sources[0].kind.clear();
        assert!(ws.validate().is_err());
        ws.native_sources[0] = source;
        ws.native_sources[0].name = "x".repeat(1025);
        assert!(ws.validate().is_err());
        let mut json = serde_json::to_value(Workspace::default()).unwrap();
        json.as_object_mut().unwrap().remove("native_sources");
        let old: Workspace = serde_json::from_value(json).unwrap();
        assert!(old.native_sources.is_empty());
    }
}

/// Shared fallback Stage composition. Its stable object identities permit renderer cache
/// reuse, while timer labels/colors and message visibility follow the confirmed live state.
/// Both the operator preview and independent output render this same layout.
pub fn built_in_stage_layout(live: &LiveState) -> StageLayout {
    use crate::{ObjectFill, Rect, RichText, ShapeKind, SlideObject, TextAlign};
    let mut slide = Slide {
        behavior: Default::default(),
        id: "builtin-stage-slide".into(),
        name: "Stage".into(),
        group: String::new(),
        width: 1920.0,
        height: 1080.0,
        background: [0, 0, 0, 255],
        objects: vec![],
        notes: String::new(),
        transition_ms: 0,
        media: None,
    };
    let mut bindings = Vec::new();
    let mut text = |id: &str,
                    content: String,
                    rect: Rect,
                    size: f32,
                    color: crate::Color,
                    source: Option<StageSource>| {
        slide.objects.push(SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            id: id.into(),
            name: id.into(),
            rect,
            rotation: 0.0,
            visible: true,
            fill: None,
            content: ObjectContent::Text {
                text: RichText {
                    text: content,
                    font_size: size,
                    color,
                    align: TextAlign::Left,
                    ..Default::default()
                },
            },
        });
        if let Some(source) = source {
            bindings.push(StageBinding {
                object_id: id.into(),
                source,
            });
        }
    };
    let area = |x, y, width, height| Rect {
        x,
        y,
        width,
        height,
    };
    text(
        "builtin-current-label",
        "CURRENT".into(),
        area(40.0, 24.0, 1140.0, 64.0),
        38.0,
        [105, 218, 118, 255],
        None,
    );
    text(
        "builtin-next-label",
        "NEXT".into(),
        area(1220.0, 24.0, 660.0, 64.0),
        38.0,
        [218, 185, 105, 255],
        None,
    );
    text(
        "builtin-presentation",
        String::new(),
        area(40.0, 752.0, 1140.0, 34.0),
        28.0,
        [170, 170, 180, 255],
        Some(StageSource::Presentation),
    );
    text(
        "builtin-clock",
        String::new(),
        area(40.0, 786.0, 1140.0, 120.0),
        88.0,
        [245, 245, 248, 255],
        Some(StageSource::Clock {
            format: StageClockFormat::HoursMinutesSeconds24,
        }),
    );
    for (index, timer) in live.timers.iter().take(2).enumerate() {
        let y = 500.0 + index as f32 * 140.0;
        text(
            &format!("builtin-timer-label-{index}"),
            timer.name.clone(),
            area(1220.0, y, 660.0, 34.0),
            26.0,
            [170, 170, 180, 255],
            None,
        );
        text(
            &format!("builtin-timer-{index}"),
            String::new(),
            area(1220.0, y + 34.0, 660.0, 90.0),
            62.0,
            if timer.overrun() {
                [255, 90, 90, 255]
            } else {
                [105, 218, 118, 255]
            },
            Some(StageSource::Timer {
                timer_id: timer.id.clone(),
                format: StageTimerFormat::MinutesSeconds,
            }),
        );
    }
    text(
        "builtin-notes",
        String::new(),
        area(40.0, 920.0, 1840.0, 120.0),
        36.0,
        [170, 170, 180, 255],
        Some(StageSource::SlideText {
            next: false,
            source: StageTextSource::Notes,
            transform: StageTextTransform::None,
        }),
    );
    // Release the closures' mutable borrows before inserting snapshot placeholders.
    let current = SlideObject {
        builds: Default::default(),
        appearance: Default::default(),
        id: "builtin-current-image".into(),
        name: "Current slide".into(),
        rect: area(40.0, 100.0, 1140.0, 650.0),
        rotation: 0.0,
        visible: true,
        fill: Some(ObjectFill::Solid {
            color: [10, 10, 10, 255],
        }),
        content: ObjectContent::Shape {
            shape: ShapeKind::Rectangle,
            fill: [0; 4],
            stroke: [0; 4],
            stroke_width: 0.0,
        },
    };
    let mut next = current.clone();
    next.id = "builtin-next-image".into();
    next.name = "Next slide".into();
    next.rect = area(1220.0, 100.0, 660.0, 374.0);
    slide.objects.push(current);
    slide.objects.push(next);
    bindings.push(StageBinding {
        object_id: "builtin-current-image".into(),
        source: StageSource::SlideImage { next: false },
    });
    bindings.push(StageBinding {
        object_id: "builtin-next-image".into(),
        source: StageSource::SlideImage { next: true },
    });
    if !live.stage_message.is_empty() {
        slide.objects.push(SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            id: "builtin-message".into(),
            name: "Stage message".into(),
            rect: area(40.0, 910.0, 1840.0, 140.0),
            rotation: 0.0,
            visible: true,
            fill: Some(ObjectFill::Solid {
                color: [112, 20, 30, 255],
            }),
            content: ObjectContent::Text {
                text: RichText {
                    text: String::new(),
                    font_size: 60.0,
                    color: [255; 4],
                    ..Default::default()
                },
            },
        });
        bindings.push(StageBinding {
            object_id: "builtin-message".into(),
            source: StageSource::StageMessage,
        });
    }
    StageLayout {
        id: "builtin-stage".into(),
        name: "Built-in Stage".into(),
        slide,
        bindings,
    }
}

#[cfg(test)]
mod builtin_stage_tests {
    use super::*;
    #[test]
    fn fallback_resolves_both_snapshots_clock_timers_notes_message_and_presentation() {
        let mut current = Slide::text("Current", "Current text", "Verse");
        current.notes = "Speaker notes".into();
        let live = LiveState {
            current: Some(current),
            next: Some(Slide::text("Next", "Next text", "Chorus")),
            presentation_name: "Service presentation".into(),
            stage_message: "Attention".into(),
            timers: (0..2)
                .map(|i| ShowTimer {
                    timing: Default::default(),
                    local_minute: None,
                    id: format!("timer-{i}"),
                    name: format!("Timer {i}"),
                    duration_seconds: 300.0,
                    remaining_seconds: 120.0 + i as f64,
                    running: false,
                })
                .collect(),
            ..Default::default()
        };
        let layout = built_in_stage_layout(&live);
        layout.validate().unwrap();
        let resolved = resolve_stage(
            &layout,
            &live,
            StageClock {
                hour24: 13,
                minute: 5,
                second: 9,
            },
        );
        let text = resolved.slide.plain_text();
        for expected in [
            "Service presentation",
            "Speaker notes",
            "Attention",
            "13:05:09",
            "02:00",
            "02:01",
            "Timer 0",
            "Timer 1",
        ] {
            assert!(text.contains(expected), "missing {expected}");
        }
        assert_eq!(
            resolved.slide_images["builtin-current-image"]
                .as_ref()
                .unwrap()
                .plain_text(),
            "Current text"
        );
        assert_eq!(
            resolved.slide_images["builtin-next-image"]
                .as_ref()
                .unwrap()
                .plain_text(),
            "Next text"
        );
        assert!(
            built_in_stage_layout(&LiveState::default())
                .slide
                .objects
                .iter()
                .all(|o| o.id != "builtin-message")
        );
    }
}

#[cfg(test)]
mod selected_arrangement_tests {
    use crate::*;
    #[test]
    fn selection_is_optional_for_legacy_data_and_requires_a_known_arrangement() {
        let mut ws = Workspace::demo();
        let p = &mut ws.presentations[0];
        p.arrangements.push(Arrangement {
            id: "known".into(),
            name: "Known".into(),
            groups: vec!["Welcome".into()],
        });
        p.selected_arrangement = Some("known".into());
        ws.validate().unwrap();
        ws.presentations[0].selected_arrangement = Some("missing".into());
        assert!(ws.validate().is_err());
        let mut json = serde_json::to_value(Workspace::demo()).unwrap();
        for p in json["presentations"].as_array_mut().unwrap() {
            p.as_object_mut().unwrap().remove("selected_arrangement");
        }
        let old: Workspace = serde_json::from_value(json).unwrap();
        old.validate().unwrap();
        assert!(
            old.presentations
                .iter()
                .all(|p| p.selected_arrangement.is_none())
        );
    }
}

/// Use the text layout for a workspace without any assigned Stage template.
/// Its IDs remain stable between renders. The default is never inserted into
/// an existing user's library or written back into a native document.
pub fn default_stage_text() -> &'static StageLayout {
    static TEMPLATE: std::sync::OnceLock<StageLayout> = std::sync::OnceLock::new();
    TEMPLATE.get_or_init(current_next_layout)
}

/// Text-only presenter view. Large lyrics stay separate from the house image.
pub fn current_next_layout() -> StageLayout {
    use crate::{Rect, TextAlign, TextFit, TextVerticalAlign, new_id};
    let mut slide = Slide::text("Current + Next Text", "", "");
    slide.objects.clear();
    slide.background = [0, 0, 0, 255];
    slide.transition_ms = 0;
    let mut bindings = Vec::new();
    let white = [255, 255, 255, 255];
    let gold = [199, 141, 12, 255];
    for (name, x, y, w, h, size, color, source) in [
        (
            "Current slide",
            4.,
            2.,
            1912.,
            515.,
            315.,
            white,
            Some(StageSource::SlideText {
                next: false,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            }),
        ),
        (
            "Next slide",
            4.,
            531.,
            1912.,
            338.,
            140.,
            gold,
            Some(StageSource::SlideText {
                next: true,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            }),
        ),
        (
            "Timer",
            60.,
            903.,
            510.,
            145.,
            115.,
            [200, 115, 18, 255],
            Some(StageSource::FirstTimer),
        ),
        (
            "Clock",
            705.,
            903.,
            510.,
            145.,
            115.,
            white,
            Some(StageSource::Clock {
                format: StageClockFormat::HoursMinutes24,
            }),
        ),
        (
            "Video Countdown",
            1305.,
            903.,
            550.,
            145.,
            115.,
            white,
            Some(StageSource::VideoRemaining),
        ),
        (
            "Timer",
            60.,
            1040.,
            510.,
            32.,
            17.,
            [165, 165, 165, 255],
            None,
        ),
        (
            "Video Countdown",
            1305.,
            1040.,
            550.,
            32.,
            17.,
            [165, 165, 165, 255],
            None,
        ),
    ] {
        let mut object = Slide::text(name, name, "").objects.remove(0);
        object.name = name.into();
        object.rect = Rect {
            x,
            y,
            width: w,
            height: h,
        };
        if let ObjectContent::Text { text } = &mut object.content {
            text.font_size = size;
            text.color = color;
            text.line_height = 1.;
            text.fit = TextFit::Down;
            if y < 900. {
                text.align = TextAlign::Left;
                text.vertical_align = TextVerticalAlign::Top;
            }
        }
        if let Some(source) = source {
            bindings.push(StageBinding {
                object_id: object.id.clone(),
                source,
            });
        }
        slide.objects.push(object);
    }
    let mut message = Slide::text("Stage Message", "", "").objects.remove(0);
    message.name = "Stage Message".into();
    message.rect = Rect {
        x: 14.,
        y: 555.,
        width: 1892.,
        height: 314.,
    };
    message.fill = Some(crate::ObjectFill::Solid {
        color: [128, 28, 27, 255],
    });
    if let ObjectContent::Text { text } = &mut message.content {
        text.fit = TextFit::Down;
        text.font_size = 118.;
        text.color = white;
    }
    bindings.push(StageBinding {
        object_id: message.id.clone(),
        source: StageSource::StageMessage,
    });
    slide.objects.push(message);
    StageLayout {
        id: new_id(),
        name: slide.name.clone(),
        slide,
        bindings,
    }
}

#[cfg(test)]
mod stage_marker_tests {
    use super::*;
    use crate::{Command, MediaAsset, MediaKind, MediaPresentation, PlaybackMarker};
    use StageMarkerChannel::*;
    use StageMarkerDisplay::*;
    use StageMarkerTarget::*;

    fn asset(kind: MediaKind, times: &[u32]) -> MediaAsset {
        MediaAsset {
            markers: times
                .iter()
                .enumerate()
                .map(|(i, &ms)| PlaybackMarker {
                    id: i.to_string(),
                    name: format!("Marker {ms}"),
                    color: [255; 4],
                    source_ms: ms,
                    actions: Vec::new(),
                })
                .collect(),
            id: "test".into(),
            name: "Test".into(),
            path: "fixture".into(),
            kind,
            looping: false,
            muted: true,
            presentation: MediaPresentation::default(),
        }
    }

    #[test]
    fn stage_marker_trim_and_rate_use_the_decoded_clock_not_list_order() {
        let mut media = asset(
            MediaKind::Video,
            &[9000, 10000, 3000, 5000, 1000, 2000, 7500],
        );
        media.presentation = MediaPresentation {
            in_ms: 2000,
            out_ms: Some(10000),
            rate_percent: 200,
            ..Default::default()
        };
        let mut live = LiveState {
            media: Some(media),
            video_position: Some(StageMediaPosition {
                source_ms: 7000,
                end_ms: Some(10000),
            }),
            ..Default::default()
        };
        for (target, name, time) in [
            (First, "Marker 2000", "−00:02"),
            (Previous, "Marker 5000", "−00:01"),
            (Next, "Marker 7500", "00:01"),
            (Last, "Marker 9000", "00:01"),
        ] {
            assert_eq!(
                marker_value(&live, target, Video, Name).as_deref(),
                Some(name)
            );
            assert_eq!(
                marker_value(&live, target, Video, Time).as_deref(),
                Some(time)
            );
        }
        let pos = live.video_position.as_mut().unwrap();
        pos.source_ms = 7500;
        pos.end_ms = Some(8200);
        assert_eq!(
            marker_value(&live, Previous, Auto, Time).as_deref(),
            Some("00:00")
        );
        assert_eq!(
            marker_value(&live, Last, Video, Name).as_deref(),
            Some("Marker 7500")
        );
        assert_eq!(marker_value(&live, Next, Video, Name), None);
        live.video_position.as_mut().unwrap().source_ms = 2000;
        assert_eq!(
            marker_value(&live, Next, Auto, Name).as_deref(),
            Some("Marker 3000")
        );
        live.video_position = None;
        assert_eq!(marker_value(&live, First, Auto, Name), None);
    }

    #[test]
    fn stage_marker_channels_seek_and_clear_independently_without_crossing_tracks() {
        let playhead = Some(StageMediaPosition {
            source_ms: 4000,
            end_ms: None,
        });
        let mut live = LiveState {
            media: Some(asset(MediaKind::Video, &[3000])),
            audio: Some(asset(MediaKind::Audio, &[6000, 3605000])),
            video_position: playhead,
            audio_position: playhead,
            ..Default::default()
        };
        assert_eq!(
            marker_value(&live, First, Auto, Time).as_deref(),
            Some("−00:01")
        );
        assert_eq!(marker_value(&live, Next, Auto, Time), None);
        assert_eq!(
            marker_value(&live, Next, Audio, Time).as_deref(),
            Some("00:02")
        );
        assert_eq!(marker_value(&live, Previous, Audio, Time), None);
        assert_eq!(
            marker_value(&live, Last, Audio, Time).as_deref(),
            Some("1:00:01")
        );
        live.apply(Command::Clear {
            layer: Some(crate::Layer::Media),
        })
        .unwrap();
        assert!(live.video_position.is_none());
        assert_eq!(
            marker_value(&live, Next, Auto, Time).as_deref(),
            Some("00:02")
        );
        live.audio_position.as_mut().unwrap().source_ms = 7100;
        assert_eq!(
            marker_value(&live, Previous, Audio, Time).as_deref(),
            Some("−00:01")
        );
        live.audio_position.as_mut().unwrap().source_ms = 1000;
        assert_eq!(
            marker_value(&live, Next, Audio, Time).as_deref(),
            Some("00:05")
        );
        live.apply(Command::ClearAudio).unwrap();
        assert!(live.audio_position.is_none());
        assert_eq!(marker_value(&live, First, Auto, Time), None);
    }

    #[test]
    fn stage_marker_binding_roundtrips_and_resolves_without_touching_template() {
        let mut layout = current_next_layout();
        layout.bindings[0].source = StageSource::PlaybackMarker {
            target: Next,
            channel: Audio,
            display: Name,
        };
        layout.bindings[1].source = StageSource::PlaybackMarker {
            target: First,
            channel: Audio,
            display: Time,
        };
        let live = LiveState {
            audio: Some(asset(MediaKind::Audio, &[12500])),
            audio_position: Some(StageMediaPosition {
                source_ms: 0,
                end_ms: None,
            }),
            ..Default::default()
        };
        let wire = serde_json::to_vec(&layout).unwrap();
        let read: StageLayout = serde_json::from_slice(&wire).unwrap();
        read.validate().unwrap();
        assert_eq!(layout, read);
        let resolved = resolve_stage(&layout, &live, StageClock::default());
        assert!(
            resolved
                .slide
                .plain_text()
                .starts_with("Marker 12500\n00:13\n")
        );
        assert_eq!(serde_json::to_vec(&layout).unwrap(), wire);
        let legacy = serde_json::to_value(LiveState::default()).unwrap();
        assert!(legacy.get("video_position").is_none() && legacy.get("audio_position").is_none());
    }
}

#[cfg(test)]
mod stage_text_test {
    use super::*;
    #[test]
    fn stage_audio_and_capture_fields_roundtrip_and_reset_without_rewriting_the_template() {
        let mut layout = current_next_layout();
        layout.bindings[0].source = StageSource::AudioRemaining;
        layout.bindings[1].source = StageSource::CaptureStatus;
        layout.validate().unwrap();
        let bytes = serde_json::to_vec(&layout).unwrap();
        assert_eq!(
            serde_json::from_slice::<StageLayout>(&bytes).unwrap(),
            layout
        );
        let mut live = LiveState {
            audio_remaining_seconds: Some(3723),
            video_remaining_seconds: Some(30),
            capture_status: "Трансляция".into(),
            ..Default::default()
        };
        let before = resolve_stage(&layout, &live, StageClock::default())
            .slide
            .plain_text();
        assert!(before.starts_with("1:02:03\nТрансляция\n"));
        live.apply(crate::Command::ClearAudio).unwrap();
        live.capture_status = "Остановлен".into();
        let after = resolve_stage(&layout, &live, StageClock::default())
            .slide
            .plain_text();
        assert!(after.starts_with("00:00\nОстановлен\n"));
        assert!(after.contains("00:30"));
        assert_eq!(serde_json::to_vec(&layout).unwrap(), bytes);
        let legacy = serde_json::to_value(LiveState::default()).unwrap();
        assert!(legacy.get("capture_status").is_none());
        assert!(legacy.get("audio_remaining_seconds").is_none());
        let restored: LiveState = serde_json::from_value(legacy).unwrap();
        assert!(restored.audio_remaining_seconds.is_none() && restored.capture_status.is_empty());
    }

    #[test]
    fn audience_art_does_not_leak_into_the_stage_text_or_cover_the_next_lyric() {
        let template = default_stage_text();
        template.validate().unwrap();
        let mut slide = Slide::text("Cue", "Первая строка", "Verse");
        slide.background = [255, 0, 0, 255];
        let mut state = LiveState {
            current: Some(slide),
            next: Some(Slide::text("Next", "Дальше", "Verse")),
            video_remaining_seconds: Some(375),
            ..Default::default()
        };
        let resolved = resolve_stage(template, &state, StageClock::default());
        assert_eq!(resolved.slide.background, [0, 0, 0, 255]);
        assert!(resolved.slide_images.is_empty());
        assert!(resolved.slide.plain_text().contains("Первая строка"));
        assert!(resolved.slide.plain_text().contains("Дальше"));
        assert!(resolved.slide.plain_text().contains("06:15"));
        assert!(!resolved.slide.objects.last().unwrap().visible);
        state.stage_message = "Пауза".into();
        let resolved = resolve_stage(template, &state, StageClock::default());
        assert!(resolved.slide.objects.last().unwrap().visible);
        assert!(resolved.slide.plain_text().contains("Пауза"));
        assert_eq!(template.id, default_stage_text().id);
    }
}
