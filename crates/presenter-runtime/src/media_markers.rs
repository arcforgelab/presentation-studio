//! Live marker actions follow acknowledged decoder time. Private preroll and
//! inspector decoders never arm a marker queue.
use super::{TransportControl, selected_media};
use crate::{SharedShow, ShowState, commit_commands};
use presenter_automation::Catalog;
use presenter_core::{
    Command, Layer, MediaAsset, MediaKind, PlaybackMarker, ScreenRole, SlideAction, TimerAction,
};
use presenter_media::transport::{Channel, TransportStatus};
use std::{collections::VecDeque, sync::atomic::Ordering};

#[derive(Default, serde::Deserialize)]
pub(super) struct Telemetry {
    #[serde(flatten)]
    pub status: TransportStatus,
    #[serde(default)]
    pub seek_count: u64,
    #[serde(default)]
    pub loop_count: u64,
}

#[derive(Default, Clone, Copy)]
struct Sample {
    seconds: f64,
    duration: Option<f64>,
    playing: bool,
    ended: bool,
    seeks: u64,
    loops: u64,
}

#[derive(Default)]
pub(super) struct Playback {
    armed: bool,
    samples: VecDeque<Sample>,
    cursor: Option<u32>,
    previous: Sample,
}

impl Playback {
    pub fn arm(&mut self, armed: bool) {
        self.armed = armed;
        self.samples.clear();
        self.cursor = None;
        self.previous = Sample::default();
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn push(&mut self, telemetry: &Telemetry) {
        let status = &telemetry.status;
        if !self.armed || !status.available || !status.position_seconds.is_finite() {
            return;
        }
        let sample = Sample {
            seconds: status.position_seconds,
            duration: status.duration_seconds,
            playing: status.playing,
            ended: status.ended,
            seeks: telemetry.seek_count,
            loops: telemetry.loop_count,
        };
        // Never backpressure a decoder while the operator is committing a show.
        if self.samples.len() >= 64 {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    fn drain<'a>(&mut self, asset: &'a MediaAsset) -> Vec<&'a PlaybackMarker> {
        let mut due = Vec::new();
        let clip = asset.presentation;
        let mut append = |after: Option<u32>, end: u32| {
            let start = due.len();
            due.extend(asset.markers.iter().filter(|marker| {
                !marker.actions.is_empty()
                    && clip.contains_time(marker.source_ms)
                    && after.is_none_or(|previous| marker.source_ms > previous)
                    && marker.source_ms <= end
            }));
            // Preserve author order at equal source times, including across
            // the two halves of a loop.
            due[start..].sort_by_key(|marker| marker.source_ms);
        };
        while let Some(sample) = self.samples.pop_front() {
            let old = std::mem::replace(&mut self.previous, sample);
            let now = clip.source_ms(sample.seconds);
            if sample.seeks != old.seeks {
                // Only a successful manual seek selects its destination,
                // including on a paused decoder. No intermediate actions.
                append(now.checked_sub(1), now);
                self.cursor = Some(now);
                continue;
            }
            if sample.loops != old.loops {
                if let Some(duration) = sample.duration.or(old.duration) {
                    append(self.cursor, clip.source_ms(duration));
                }
                self.cursor = None;
            } else if old.ended && !sample.ended && sample.playing {
                self.cursor = None;
            }
            if !sample.playing && !old.playing && !sample.ended {
                continue;
            }
            // A late position query can jitter backwards. Only a confirmed
            // seek, loop or replay can rearm a previously crossed marker.
            if self.cursor.is_none_or(|previous| now > previous) {
                append(self.cursor, now);
                self.cursor = Some(now);
            }
        }
        due
    }
}

fn resolve(action: &SlideAction, show: &ShowState) -> Option<Command> {
    let ws = &show.workspace;
    Some(match action {
        SlideAction::Clear { layer } => Command::Clear { layer: *layer },
        SlideAction::ClearAudio => Command::ClearAudio,
        SlideAction::Group { layers, audio } => Command::ClearGroup {
            layers: layers.clone(),
            audio: *audio,
        },
        SlideAction::Message { text } => Command::SetMessage { text: text.clone() },
        SlideAction::Media { id } => Command::SetMedia {
            media: Some(ws.media.iter().find(|m| m.id == *id)?.clone()),
        },
        SlideAction::Timer { id } => show
            .live
            .timers
            .iter()
            .find(|t| t.id == *id)?
            .command(TimerAction::Restart),
        SlideAction::Overlay { id } => Command::SetOverlay {
            layer: Layer::Props,
            slides: vec![ws.look_slide(id, "Props")?.clone()],
        },
        SlideAction::Stage { layout } => {
            let layout = ws.stage_layouts.iter().find(|l| l.id == *layout)?;
            Command::SetStageLayouts {
                layouts: ws.stage_layouts.clone(),
                assignments: ws
                    .outputs
                    .iter()
                    .filter(|o| o.role == ScreenRole::Stage)
                    .map(|o| (o.id.clone(), layout.id.clone()))
                    .collect(),
            }
        }
        SlideAction::Look { id } => Command::ApplyLook {
            look: ws
                .settings
                .looks
                .iter()
                .find(|look| look.id == *id)?
                .clone(),
        },
        SlideAction::Macro { .. } => return None,
    })
}

fn commands(
    marker: &PlaybackMarker,
    show: &ShowState,
    catalog: Option<&Catalog>,
) -> Result<Vec<Command>, String> {
    let mut commands = Vec::new();
    for action in &marker.actions {
        if let SlideAction::Macro { id } = action {
            // Match Engine::trigger_macro, without calling back into the
            // automation controller while the live-state mutex is held.
            if let Some(item) = catalog.and_then(|c| c.macros.iter().find(|m| m.id == *id)) {
                if commands.len() + item.commands.len() > 256 {
                    return Err("Too many commands in one playback marker".into());
                }
                commands.extend(item.commands.iter().cloned());
            }
        } else if let Some(command) = resolve(action, show) {
            if commands.len() >= 256 {
                return Err("Too many commands in one playback marker".into());
            }
            commands.push(command);
        }
    }
    Ok(commands)
}

fn targets(command: &Command) -> Option<(Channel, &MediaAsset)> {
    let media = match command {
        Command::SetMedia { media: Some(m) }
        | Command::PlayBinMedia { media: m, .. }
        | Command::CueVideo { media: m } => m,
        Command::Take { slide, .. } => slide.media.as_ref()?,
        Command::SetOverlay {
            layer: Layer::Announcements,
            slides,
        } => {
            return Some((
                Channel::Announcements,
                slides.iter().rev().find_map(|s| s.media.as_ref())?,
            ));
        }
        _ => return None,
    };
    Some((
        if media.kind == MediaKind::Audio {
            Channel::Audio
        } else {
            Channel::Background
        },
        media,
    ))
}

fn execute(
    inner: &mut ShowState,
    commands: Vec<Command>,
    ancestors: &[String],
) -> Result<(), String> {
    let mut channels = Vec::new();
    let mut check_cycle = false;
    for (channel, target) in commands.iter().filter_map(targets) {
        check_cycle |= ancestors.len() >= 8 || ancestors.contains(&target.id);
        if !channels.contains(&channel) {
            channels.push(channel);
        }
    }
    // A reference to the current clip can be a harmless no-op. For potentially
    // recursive macros, stage the entire command order (including clears)
    // before allowing any of the marker's actions to take effect.
    let activation =
        |s: &crate::media_sequence::Sequences, channel| (s.epoch(channel), s.pending_at(channel));
    let starts = |(before, pending), (after, next): (u64, Option<std::time::Instant>)| {
        before != after || (next.is_some() && pending != next)
    };
    if check_cycle {
        let mut staged = inner.live.clone();
        let mut sequences = inner.sequences.clone();
        for command in &commands {
            let risk = targets(command)
                .filter(|(_, target)| ancestors.len() >= 8 || ancestors.contains(&target.id))
                .map(|(channel, _)| (channel, activation(&sequences, channel)));
            sequences.apply(&mut staged, command.clone())?;
            if let Some((channel, before)) = risk
                && starts(before, activation(&sequences, channel))
            {
                return Err("Blocked a recursive playback marker".into());
            }
        }
    }
    let links: Vec<_> = channels
        .into_iter()
        .map(|channel| (channel, activation(&inner.sequences, channel)))
        .collect();
    commit_commands(inner, commands)?;
    for (channel, before) in links {
        if starts(before, activation(&inner.sequences, channel)) {
            inner.sequences.inherit_marker(channel, ancestors);
        }
    }
    Ok(())
}

pub(super) fn dispatch(
    show: &SharedShow,
    channel: Channel,
    epoch: u64,
    asset: &MediaAsset,
    transport: &TransportControl,
) {
    let due = transport
        .markers
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain(asset);
    if due.is_empty() {
        return;
    }
    // The scheduler takes the automation mutex before the commit lock.
    let catalog = due
        .iter()
        .any(|marker| {
            marker
                .actions
                .iter()
                .any(|a| matches!(a, SlideAction::Macro { .. }))
        })
        .then(|| show.automation.catalog());
    let _commit = show.commits.lock().unwrap_or_else(|e| e.into_inner());
    let mut inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
    let mut ancestors = inner.sequences.ancestors(channel).to_vec();
    ancestors.push(asset.id.clone());
    let revision = inner.live.revision;
    for marker in due {
        if show.shutdown.load(Ordering::Acquire)
            || inner.sequences.epoch(channel) != epoch
            || selected_media(&inner.live, channel) != Some(asset)
            || transport.selection_epoch.load(Ordering::Acquire) != epoch
        {
            break;
        }
        inner.tick();
        let result = commands(marker, &inner, catalog.as_ref())
            .and_then(|batch| execute(&mut inner, batch, &ancestors));
        if let Err(error) = result {
            inner.live.last_error = Some(format!("Playback marker {}: {error}", marker.name));
            inner.live.revision = inner.live.revision.saturating_add(1);
        }
    }
    if inner.live.revision != revision {
        inner.timer_boundary = true;
        drop(inner);
        show.notify_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::controller;
    use presenter_core::{
        AudienceLook, MediaPresentation, ShowTimer, Workspace, default_stage_text,
    };
    use std::path::Path;

    fn marker(ms: u32, actions: Vec<SlideAction>) -> PlaybackMarker {
        PlaybackMarker {
            id: ms.to_string(),
            name: ms.to_string(),
            source_ms: ms,
            color: [1, 2, 3, 255],
            actions,
        }
    }

    fn asset(path: &Path, id: &str, times: &[u32]) -> MediaAsset {
        MediaAsset {
            id: id.into(),
            path: path.to_string_lossy().into(),
            name: id.into(),
            presentation: Default::default(),
            looping: false,
            muted: true,
            kind: MediaKind::Video,
            markers: times
                .iter()
                .map(|ms| {
                    marker(
                        *ms,
                        vec![SlideAction::Message {
                            text: ms.to_string(),
                        }],
                    )
                })
                .collect(),
        }
    }

    fn sample(seconds: f64, playing: bool, seeks: u64, loops: u64) -> Telemetry {
        Telemetry {
            status: TransportStatus {
                available: true,
                playing,
                position_seconds: seconds,
                duration_seconds: Some(1.0),
                ..Default::default()
            },
            seek_count: seeks,
            loop_count: loops,
        }
    }

    #[test]
    fn clip_time_paused_seeks_wrap_and_replay_are_independent() {
        let mut clip = asset(
            Path::new("test"),
            "one",
            &[499, 500, 600, 1000, 800, 2300, 2500],
        );
        clip.presentation = MediaPresentation {
            in_ms: 500,
            out_ms: Some(2500),
            rate_percent: 200,
            ..Default::default()
        };
        let mut playback = Playback::default();
        playback.arm(true);
        let mut observe = |telemetry: Telemetry| {
            playback.push(&telemetry);
            playback
                .drain(&clip)
                .iter()
                .map(|m| m.source_ms)
                .collect::<Vec<_>>()
        };
        assert!(observe(sample(0., false, 0, 0)).is_empty());
        assert_eq!(observe(sample(0.05, true, 0, 0)), [500, 600]);
        assert!(observe(sample(0.04, true, 0, 0)).is_empty());
        assert!(observe(sample(0.05, false, 0, 0)).is_empty());
        assert_eq!(observe(sample(0.25, false, 1, 0)), [1000]);
        assert!(observe(sample(0.25, false, 1, 0)).is_empty());
        assert!(observe(sample(0.25, true, 1, 0)).is_empty());
        assert!(observe(sample(0.01, true, 2, 0)).is_empty());
        assert_eq!(observe(sample(0.3, true, 2, 0)), [600, 800, 1000]);
        assert_eq!(observe(sample(0., true, 2, 1)), [2300, 500]);
        assert!(observe(sample(0., true, 2, 1)).is_empty());
        let mut ended = sample(1., false, 2, 1);
        ended.status.ended = true;
        assert_eq!(observe(ended), [600, 800, 1000, 2300]);
        assert_eq!(observe(sample(0., true, 2, 1)), [500]);
    }

    fn ready(show: &SharedShow, channel: Channel, media: &MediaAsset) -> u64 {
        let control = controller(show, channel);
        let epoch = show.inner.lock().unwrap().sequences.epoch(channel);
        control.reset(Some(media.id.clone()));
        control.selection_epoch.store(epoch, Ordering::Release);
        control.markers.lock().unwrap().arm(true);
        control.update_telemetry(
            &media.id,
            control.generation.load(Ordering::Acquire),
            sample(0.3, true, 0, 0),
        );
        epoch
    }

    #[test]
    fn continuing_an_automatic_loop_keeps_the_marker_cursor_and_recursion_guard() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let show = SharedShow::new(None).unwrap();
        let mut clip = asset(file.path(), "video", &[0, 400]);
        clip.looping = true;
        let command = Command::SetMedia {
            media: Some(clip.clone()),
        };
        let channel = Channel::Background;
        assert!(show.apply(command.clone()).accepted);
        let epoch = ready(&show, channel, &clip);
        let transport = &show.media_transport;
        dispatch(&show, channel, epoch, &clip, transport);
        assert_eq!(show.snapshot().message, "0");
        show.apply(Command::SetMessage {
            text: "manual".into(),
        });
        let mut slide = presenter_core::Slide::text("other", "second", "group");
        slide.media = Some(clip.clone());
        assert!(
            show.apply(Command::Take {
                presentation_name: "example".into(),
                slide,
                next: None
            })
            .accepted
        );
        let before = show.inner.lock().unwrap().sequences.epoch(channel);
        assert_eq!(before, epoch);
        {
            let mut inner = show.inner.lock().unwrap();
            execute(
                &mut inner,
                vec![command.clone()],
                std::slice::from_ref(&clip.id),
            )
            .unwrap();
            assert!(inner.sequences.ancestors(channel).is_empty());
            assert_eq!(inner.sequences.epoch(channel), epoch);
            // An explicit clear inside a macro makes the next reference a
            // real launch and must not let recursion bypass the guard.
            assert!(
                execute(
                    &mut inner,
                    vec![
                        Command::Clear {
                            layer: Some(Layer::Media)
                        },
                        command
                    ],
                    std::slice::from_ref(&clip.id)
                )
                .is_err()
            );
            assert_eq!(inner.live.media.as_ref(), Some(&clip));
        }
        for (seconds, message) in [(0.35, "manual"), (0.45, "400")] {
            transport.update_telemetry(
                &clip.id,
                transport.generation.load(Ordering::Acquire),
                sample(seconds, true, 0, 0),
            );
            dispatch(&show, channel, epoch, &clip, transport);
            assert_eq!(show.snapshot().message, message);
        }
    }

    #[test]
    fn stale_telemetry_cannot_clear_a_replacement_even_with_the_same_id() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let show = SharedShow::new(None).unwrap();
        let mut clip = asset(file.path(), "clip", &[50, 100]);
        clip.markers[0].actions = vec![SlideAction::Clear {
            layer: Some(Layer::Media),
        }];
        let command = Command::SetMedia {
            media: Some(clip.clone()),
        };
        assert!(show.apply(command.clone()).accepted);
        let epoch = ready(&show, Channel::Background, &clip);
        assert!(show.apply(command).accepted);
        dispatch(
            &show,
            Channel::Background,
            epoch,
            &clip,
            &show.media_transport,
        );
        assert_eq!(show.snapshot().media.as_ref(), Some(&clip));
        let epoch = ready(&show, Channel::Background, &clip);
        dispatch(
            &show,
            Channel::Background,
            epoch,
            &clip,
            &show.media_transport,
        );
        let live = show.snapshot();
        assert!(live.media.is_none());
        assert!(
            live.message.is_empty(),
            "The second marker no longer has a live source"
        );
    }

    #[test]
    fn actions_resolve_local_references_and_commit_before_final_clear() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let show = SharedShow::new(None).unwrap();
        let mut ws = Workspace::demo();
        ws.presentations[0].category = "Props".into();
        let prop = ws.presentations[0].slides[0].id.clone();
        let layout = default_stage_text().clone();
        ws.stage_layouts.push(layout.clone());
        let mut look = AudienceLook::from_outputs(&ws.outputs);
        let audience = ws.outputs[0].id.clone();
        let stage = ws.outputs[1].id.clone();
        look.screens
            .get_mut(&audience)
            .unwrap()
            .layers
            .insert(Layer::Slide, false);
        ws.settings.looks = vec![look.clone()];
        show.automation
            .replace_catalog(Catalog {
                macros: vec![presenter_automation::Macro {
                    id: "go".into(),
                    name: "Go".into(),
                    commands: vec![Command::SetStageMessage {
                        text: "running".into(),
                    }],
                }],
                ..Default::default()
            })
            .unwrap();
        let timer = ShowTimer::countdown("example", 20.);
        let mut clip = asset(file.path(), "clip", &[50]);
        clip.markers[0].actions = vec![
            SlideAction::ClearAudio,
            SlideAction::Group {
                layers: vec![Layer::Props],
                audio: true,
            },
            SlideAction::Stage {
                layout: layout.id.clone(),
            },
            SlideAction::Look {
                id: look.id.clone(),
            },
            SlideAction::Overlay { id: prop.clone() },
            SlideAction::Timer {
                id: timer.id.clone(),
            },
            SlideAction::Message {
                text: "message".into(),
            },
            SlideAction::Macro { id: "go".into() },
        ];
        let mut song = asset(file.path(), "song", &[]);
        song.kind = MediaKind::Audio;
        show.set_workspace(ws.clone()).unwrap();
        assert!(
            show.apply_batch(vec![
                Command::SetOutputs {
                    outputs: ws.outputs
                },
                Command::SetMedia {
                    media: Some(clip.clone())
                },
                Command::SetMedia { media: Some(song) },
                Command::SetTimer { timer },
            ])
            .accepted
        );
        let epoch = ready(&show, Channel::Background, &clip);
        dispatch(
            &show,
            Channel::Background,
            epoch,
            &clip,
            &show.media_transport,
        );
        let live = show.snapshot();
        assert!(live.last_error.is_none(), "{:?}", live.last_error);
        assert_eq!(live.stage_assignments[&stage], layout.id);
        assert!(!live.outputs[0].layers[&Layer::Slide]);
        assert_eq!(live.overlays[&Layer::Props][0].id, prop);
        assert!(live.timers[0].running);
        assert_eq!(live.message, "message");
        assert_eq!(live.stage_message, "running");
        assert!(live.audio.is_none());
    }

    #[test]
    fn automatic_bin_loops_preserve_marker_ancestry_without_counting_manual_repeats() {
        use presenter_core::MediaNext;
        use std::time::{Duration, Instant};
        let file = tempfile::NamedTempFile::new().unwrap();
        let show = SharedShow::new(None).unwrap();
        let mut first = asset(file.path(), "one", &[]);
        first.kind = MediaKind::Image;
        first.presentation.duration_ms = 1;
        first.presentation.next = MediaNext::Next;
        let mut last = first.clone();
        last.id = "two".into();
        last.presentation.next = MediaNext::First;
        last.presentation.delay_ms = 1;
        let command = Command::PlayBinMedia {
            media: first.clone(),
            collection: None,
        };
        show.set_workspace(Workspace {
            media: vec![first, last],
            ..Default::default()
        })
        .unwrap();
        let channel = Channel::Background;
        for expected in [vec!["source".to_owned()], vec![]] {
            if expected.is_empty() {
                assert!(show.apply(command.clone()).accepted);
            } else {
                execute(
                    &mut show.inner.lock().unwrap(),
                    vec![command.clone()],
                    &expected,
                )
                .unwrap();
            }
            // Cross the recursion depth guard multiple times. A playlist loop
            // is not itself a marker action and must not accumulate ancestors.
            for _ in 0..10 {
                let advance = || {
                    let epoch = show.inner.lock().unwrap().sequences.epoch(channel);
                    show.advance_sequence(
                        channel,
                        epoch,
                        Some(Instant::now() - Duration::from_secs(1)),
                        &show.media_transport,
                    );
                };
                advance();
                std::thread::sleep(Duration::from_millis(2));
                advance();
                assert_eq!(show.snapshot().media.unwrap().id, "two");
                assert_eq!(
                    show.inner.lock().unwrap().sequences.ancestors(channel),
                    expected
                );
                advance();
                assert_eq!(show.snapshot().media.unwrap().id, "one");
                assert_eq!(
                    show.inner.lock().unwrap().sequences.ancestors(channel),
                    expected
                );
            }
        }
    }

    #[test]
    fn marker_media_and_macro_cannot_trigger_each_other_forever() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let show = SharedShow::new(None).unwrap();
        let mut a = asset(file.path(), "video", &[0]);
        let mut b = asset(file.path(), "audio", &[0]);
        b.kind = MediaKind::Audio;
        a.markers[0].actions = vec![SlideAction::Media { id: b.id.clone() }];
        b.markers[0].actions = vec![SlideAction::Macro {
            id: "restart".into(),
        }];
        show.set_workspace(Workspace {
            media: vec![a.clone(), b.clone()],
            ..Default::default()
        })
        .unwrap();
        let command = Command::SetMedia {
            media: Some(a.clone()),
        };
        show.automation
            .replace_catalog(Catalog {
                macros: vec![presenter_automation::Macro {
                    id: "restart".into(),
                    name: "loop".into(),
                    commands: vec![command.clone()],
                }],
                ..Default::default()
            })
            .unwrap();
        assert!(show.apply(command).accepted);
        let epoch = ready(&show, Channel::Background, &a);
        dispatch(&show, Channel::Background, epoch, &a, &show.media_transport);
        assert_eq!(show.snapshot().audio.as_ref(), Some(&b));
        let audio = ready(&show, Channel::Audio, &b);
        dispatch(&show, Channel::Audio, audio, &b, &show.audio_transport);
        assert_eq!(
            show.inner
                .lock()
                .unwrap()
                .sequences
                .epoch(Channel::Background),
            epoch
        );
        assert!(show.snapshot().last_error.unwrap().contains("recursive"));
    }
}
