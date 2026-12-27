//! Media playback timing is transient. A workspace edit cannot replace the snapshot on
//! air, and restoring a show never restores a countdown or a pending cue.
use crate::{SharedShow, ShowState, media::TransportControl};
use presenter_core::*;
use presenter_media::{Frame, transport::Channel};
use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(crate) struct Sequences {
    visual: Sequence,
    audio: Sequence,
    announcements: Sequence,
}

#[derive(Clone, Default)]
struct Sequence {
    // A new decoder is needed even for A -> clear -> A between supervisor polls.
    epoch: u64,
    order: Option<Order>,
    pending: Option<Pending>,
    terminal: Option<Terminal>,
    // Only a marker-triggered media change adds an ancestor. Ordinary
    // Next/First loops carry the same list, which is empty for manual cues.
    ancestors: Vec<String>,
}

#[derive(Clone)]
enum Order {
    Bin(Option<String>),
    Direct,
    Slide,
}

#[derive(Clone)]
struct Pending {
    // A delayed automatic transition still belongs to the originating cue.
    // Removing either end must cancel it even after a black/clear end mode.
    origin: Option<MediaAsset>,
    ancestors: Vec<String>,
    at: Instant,
    media: MediaAsset,
    order: Order,
}

#[derive(Clone)]
struct Terminal {
    media: MediaAsset,
    clear_at: Option<Instant>,
}

fn channel_of(asset: &MediaAsset) -> Channel {
    if asset.kind == MediaKind::Audio {
        Channel::Audio
    } else {
        Channel::Background
    }
}

// Only an identical snapshot can reuse a decoder. On adjacent slides a
// shared background is continuous, even when the source itself doesn't loop.
fn retrigger(media: &MediaAsset, adjacent: bool) -> bool {
    match media.presentation.retrigger {
        MediaRetrigger::Always => true,
        MediaRetrigger::Never => false,
        MediaRetrigger::Automatic if media.kind == MediaKind::Audio => !adjacent,
        MediaRetrigger::Automatic => media.presentation.foreground || (!adjacent && !media.looping),
    }
}

fn active(live: &LiveState, media: &MediaAsset) -> bool {
    if media.kind == MediaKind::Audio {
        live.audio.as_ref() == Some(media)
    } else {
        !live.cue_paused && live.media.as_ref() == Some(media)
    }
}

impl Order {
    fn command(&self, media: MediaAsset) -> Command {
        match self {
            Self::Bin(collection) => Command::PlayBinMedia {
                media,
                collection: collection.clone(),
            },
            Self::Direct | Self::Slide => Command::SetMedia { media: Some(media) },
        }
    }

    fn contains(&self, workspace: &Workspace, media: &MediaAsset) -> bool {
        // Slides and standalone commands own their snapshots and need not
        // have entries in the operator's media library.
        let Self::Bin(collection) = self else {
            return true;
        };
        workspace.media.iter().any(|asset| {
            asset.id == media.id && asset.path == media.path && asset.kind == media.kind
        }) && collection.as_ref().is_none_or(|id| {
            workspace.media_collections.iter().any(|collection| {
                collection.id == *id
                    && !collection.folder
                    && collection.asset_ids.contains(&media.id)
            })
        })
    }

    fn next<'a>(&self, workspace: &'a Workspace, media: &MediaAsset) -> Option<&'a MediaAsset> {
        let Self::Bin(collection) = self else {
            return None;
        };
        if media.presentation.next == MediaNext::None || !self.contains(workspace, media) {
            return None;
        }
        let assets = workspace
            .media
            .iter()
            .filter(|asset| channel_of(asset) == channel_of(media));
        let items: Vec<_> = match collection {
            None => assets.collect(),
            Some(id) => {
                let list = workspace
                    .media_collections
                    .iter()
                    .find(|c| c.id == *id && !c.folder)?;
                let lookup: HashMap<_, _> =
                    assets.map(|asset| (asset.id.as_str(), asset)).collect();
                list.asset_ids
                    .iter()
                    .filter_map(|id| lookup.get(id.as_str()).copied())
                    .collect()
            }
        };
        let current = items.iter().position(|asset| asset.id == media.id)?;
        let index = match media.presentation.next {
            MediaNext::Next => current + 1,
            MediaNext::First => 0,
            MediaNext::Random if items.len() > 1 => {
                // The first eight hex digits of a v4 ID are random. Skip the
                // current item without an unbounded loop or immediate repeat.
                let random = u32::from_str_radix(&new_id()[..8], 16).ok()? as usize;
                let choice = random % (items.len() - 1);
                choice + usize::from(choice >= current)
            }
            _ => return None,
        };
        items
            .get(index)
            .copied()
            .filter(|asset| asset.id != media.id)
    }
}

impl Sequence {
    fn replace(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            ..Default::default()
        };
    }

    fn cue(
        &mut self,
        live: &mut LiveState,
        media: MediaAsset,
        order: Order,
        now: Instant,
    ) -> Result<(), String> {
        if !retrigger(&media, false) {
            if active(live, &media) {
                // Validate the new command and cancel a superseded delay, but
                // keep the decoder, marker cursor and original image clock.
                live.apply(order.command(media))?;
                if self.pending.take().is_some() || self.order.is_some() {
                    self.order = Some(order);
                }
                return Ok(());
            }
            if let Some(pending) = self.pending.as_mut().filter(|cue| cue.media == media) {
                pending.origin = None;
                pending.order = order;
                return Ok(());
            }
        }
        let delay = Duration::from_millis(media.presentation.delay_ms.into());
        if !delay.is_zero() {
            // Keep the previous picture/music live while the new cue waits.
            self.order = None;
            self.pending = Some(Pending {
                origin: None,
                ancestors: Vec::new(),
                media,
                order,
                at: now + delay,
            });
            live.revision = live.revision.saturating_add(1);
            live.last_error = None;
            return Ok(());
        }
        self.start(live, media, order)
    }

    fn start(
        &mut self,
        live: &mut LiveState,
        media: MediaAsset,
        order: Order,
    ) -> Result<(), String> {
        live.apply(order.command(media))?;
        self.replace();
        self.order = Some(order);
        Ok(())
    }

    fn prune(&mut self, workspace: &Workspace, active: Option<&MediaAsset>) {
        if self
            .order
            .as_ref()
            .is_some_and(|order| !active.is_some_and(|asset| order.contains(workspace, asset)))
        {
            self.order = None;
        }
        if self.pending.as_ref().is_some_and(|next| {
            !next.order.contains(workspace, &next.media)
                || next.origin.as_ref().is_some_and(|origin| {
                    !next.order.contains(workspace, origin)
                        || (origin.presentation.next != MediaNext::Random
                            && next
                                .order
                                .next(workspace, origin)
                                .is_none_or(|candidate| candidate.id != next.media.id))
                })
        }) {
            self.pending = None;
        }
    }
}

impl Sequences {
    fn get(&self, channel: Channel) -> &Sequence {
        match channel {
            Channel::Background => &self.visual,
            Channel::Audio => &self.audio,
            Channel::Announcements => &self.announcements,
        }
    }

    fn for_media(&mut self, asset: &MediaAsset) -> &mut Sequence {
        if asset.kind == MediaKind::Audio {
            &mut self.audio
        } else {
            &mut self.visual
        }
    }

    pub fn epoch(&self, channel: Channel) -> u64 {
        self.get(channel).epoch
    }

    pub fn pending_at(&self, channel: Channel) -> Option<Instant> {
        self.get(channel).pending.as_ref().map(|cue| cue.at)
    }

    pub fn ancestors(&self, channel: Channel) -> &[String] {
        &self.get(channel).ancestors
    }

    pub fn inherit_marker(&mut self, channel: Channel, ancestors: &[String]) {
        let sequence = match channel {
            Channel::Background => &mut self.visual,
            Channel::Audio => &mut self.audio,
            Channel::Announcements => &mut self.announcements,
        };
        if let Some(pending) = &mut sequence.pending {
            pending.ancestors = ancestors.to_vec();
        } else {
            sequence.ancestors = ancestors.to_vec();
        }
    }

    pub fn apply(&mut self, live: &mut LiveState, command: Command) -> Result<(), String> {
        match command {
            Command::PlayBinMedia { media, collection } => {
                // A click may arrive before the operator's first autosave.
                // Only automatic selections require a matching catalogue.
                if media.presentation.delay_ms > 0 {
                    let mut check = LiveState::default();
                    check.apply(Command::PlayBinMedia {
                        media: media.clone(),
                        collection: collection.clone(),
                    })?;
                }
                return self.for_media(&media).cue(
                    live,
                    media,
                    Order::Bin(collection),
                    Instant::now(),
                );
            }
            Command::SetMedia { media: Some(media) } => {
                if media.presentation.delay_ms > 0 {
                    media.validate_playback()?;
                }
                return self
                    .for_media(&media)
                    .cue(live, media, Order::Direct, Instant::now());
            }
            Command::CueVideo { ref media } => self.for_media(media).replace(),
            Command::Take {
                ref slide,
                ref presentation_name,
                ..
            } => {
                let adjacent = live.presentation_name != *presentation_name
                    || live
                        .current
                        .as_ref()
                        .is_none_or(|current| current.id != slide.id);
                let original_delay = slide.media.as_ref().and_then(|media| {
                    self.get(channel_of(media))
                        .pending
                        .as_ref()
                        .filter(|cue| cue.media == *media && !retrigger(media, adjacent))
                        .map(|cue| (cue.at, cue.ancestors.clone()))
                });
                self.cancel_slide_delays();
                if let Some(media) = &slide.media {
                    let sequence = self.for_media(media);
                    let audio = media.kind == MediaKind::Audio;
                    let restart = !active(live, media) || retrigger(media, adjacent);
                    if restart && media.presentation.delay_ms > 0 {
                        // Validate and take the complete slide now. Only its media
                        // is deferred, leaving the previous channel live for preroll.
                        let delay = Duration::from_millis(media.presentation.delay_ms.into());
                        let paused = live.cue_paused;
                        let previous = if audio {
                            live.audio.take()
                        } else {
                            live.media.take()
                        };
                        live.apply(command)?;
                        let deferred = if audio {
                            std::mem::replace(&mut live.audio, previous)
                        } else {
                            live.cue_paused = paused;
                            std::mem::replace(&mut live.media, previous)
                        };
                        sequence.order = None;
                        let (at, ancestors) =
                            original_delay.unwrap_or_else(|| (Instant::now() + delay, Vec::new()));
                        sequence.pending = Some(Pending {
                            origin: None,
                            ancestors,
                            at,
                            media: deferred.expect("Take assigns the slide's media"),
                            order: Order::Slide,
                        });
                        return Ok(());
                    }
                    // Adjacent slides can reference the same background. Keep
                    // its decoder and publication time, never its bin ordering.
                    if restart {
                        sequence.replace();
                    }
                    sequence.pending = None;
                    sequence.order = Some(Order::Slide);
                }
            }
            Command::Clear {
                layer: Some(Layer::Slide),
            } => self.cancel_slide_delays(),
            Command::SetMedia { media: None }
            | Command::Clear {
                layer: Some(Layer::Media),
            } => self.visual.replace(),
            Command::ClearAudio => self.audio.replace(),
            Command::Clear {
                layer: Some(Layer::Announcements),
            } => self.announcements.replace(),
            Command::SetOverlay {
                layer: Layer::Announcements,
                ref slides,
            } => {
                let repeated = live
                    .overlays
                    .get(&Layer::Announcements)
                    .is_some_and(|previous| {
                        previous
                            .iter()
                            .map(|s| &s.id)
                            .eq(slides.iter().map(|s| &s.id))
                    });
                if slides.is_empty()
                    || slides
                        .iter()
                        .rev()
                        .find_map(|s| s.media.as_ref())
                        .is_some_and(|media| {
                            Some(media) != live.announcement_media.as_ref()
                                || retrigger(media, !repeated)
                        })
                {
                    self.announcements.replace();
                }
            }
            Command::Clear { layer: None } => {
                self.visual.replace();
                self.audio.replace();
                self.announcements.replace();
            }
            Command::ClearGroup { ref layers, audio } => {
                if layers.contains(&Layer::Slide) {
                    self.cancel_slide_delays();
                }
                if layers.contains(&Layer::Media) {
                    self.visual.replace();
                }
                if layers.contains(&Layer::Announcements) {
                    self.announcements.replace();
                }
                if audio {
                    self.audio.replace();
                }
            }
            _ => {}
        }
        live.apply(command)
    }

    fn cancel_slide_delays(&mut self) {
        for sequence in [&mut self.visual, &mut self.audio] {
            if sequence
                .pending
                .as_ref()
                .is_some_and(|cue| matches!(cue.order, Order::Slide))
            {
                sequence.pending = None;
            }
        }
    }

    pub fn terminal_media(&self) -> Option<&MediaAsset> {
        self.visual.terminal.as_ref().map(|end| &end.media)
    }

    pub fn manual_control(&mut self, channel: Channel, ended: bool) {
        let sequence = match channel {
            Channel::Background => &mut self.visual,
            Channel::Audio => &mut self.audio,
            Channel::Announcements => return,
        };
        sequence.pending = None;
        if ended {
            sequence.order = None;
        }
    }
}

impl ShowState {
    pub(crate) fn projected_live(&self) -> LiveState {
        let mut live = self.live.clone();
        if live.media.is_none() {
            live.media = self.sequences.terminal_media().cloned();
        }
        live
    }

    pub(crate) fn prune_sequences(&mut self, workspace: &Workspace) {
        self.sequences
            .visual
            .prune(workspace, self.live.media.as_ref());
        self.sequences
            .audio
            .prune(workspace, self.live.audio.as_ref());
    }
}

impl Sequence {
    fn due(
        &self,
        now: Instant,
        current: Option<&MediaAsset>,
        image_since: Option<Instant>,
        transport: &TransportControl,
    ) -> bool {
        if self.pending.as_ref().is_some_and(|cue| cue.at <= now)
            || self
                .terminal
                .as_ref()
                .and_then(|end| end.clear_at)
                .is_some_and(|deadline| deadline <= now)
        {
            return true;
        }
        let Some(media) = current.filter(|_| self.order.is_some()) else {
            return false;
        };
        if media.kind == MediaKind::Image {
            let duration = media.presentation.duration_ms;
            duration > 0
                && image_since.is_some_and(|start| {
                    now.duration_since(start) >= Duration::from_millis(duration.into())
                })
        } else {
            !media.looping && transport.ended(&media.id)
        }
    }

    fn advance(
        &mut self,
        show: &SharedShow,
        state: &mut LiveState,
        workspace: &Workspace,
        now: Instant,
        channel: Channel,
    ) -> Result<(), String> {
        if self.pending.as_ref().is_some_and(|cue| cue.at <= now) {
            let cue = self.pending.take().unwrap();
            if !Path::new(&cue.media.path).is_file() {
                return Err("The delayed media file is no longer available".into());
            }
            self.start(state, cue.media, cue.order)?;
            self.ancestors = cue.ancestors;
            return Ok(());
        }
        if self.terminal.take().is_some() {
            self.epoch = self.epoch.wrapping_add(1);
            state.revision = state.revision.saturating_add(1);
            return Ok(());
        }
        let Some(order) = self.order.take() else {
            return Ok(());
        };
        let Some(media) = (if channel == Channel::Audio {
            &state.audio
        } else {
            &state.media
        })
        .clone() else {
            return Ok(());
        };
        if let Some(next) = order.next(workspace, &media) {
            if !Path::new(&next.path).is_file() {
                return Err("The next media file is no longer available".into());
            }
            let ancestors = self.ancestors.clone();
            self.cue(state, next.clone(), order, now)?;
            let Some(pending) = self.pending.as_mut() else {
                self.ancestors = ancestors;
                return Ok(());
            };
            pending.ancestors = ancestors;
            pending.origin = Some(media.clone());
        }
        let end = media.presentation.end;
        if end == MediaEnd::Hold {
            return Ok(());
        }
        self.epoch = self.epoch.wrapping_add(1);
        if channel == Channel::Audio {
            return state.apply(Command::ClearAudio);
        }
        // Retire the old decoder and clear the recoverable selection. Only a
        // transient display snapshot refers to this solid playback surface.
        state.apply(Command::Clear {
            layer: Some(Layer::Media),
        })?;
        if end == MediaEnd::Clear {
            return Ok(());
        }
        let mut media = media;
        let fade_ms = if matches!(end, MediaEnd::FadeBlack | MediaEnd::FadeClear) {
            match media
                .presentation
                .transition_ms
                .unwrap_or(state.media_transition_ms)
            {
                0 => 500,
                duration => duration.min(60_000),
            }
        } else {
            0
        };
        let clear = end == MediaEnd::FadeClear;
        media.presentation = MediaPresentation {
            foreground: media.presentation.foreground,
            scale: MediaScale::Stretch,
            transition_ms: Some(fade_ms),
            ..Default::default()
        };
        let presentation = media.presentation;
        self.terminal = Some(Terminal {
            media,
            clear_at: clear.then(|| now + Duration::from_millis(fade_ms.into())),
        });
        *show.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(crate::PublishedFrame::new(
                Frame {
                    stream_id: Frame::new_stream_id(),
                    sequence: 1,
                    width: 2,
                    height: 2,
                    timestamp_ns: 0,
                    format: Default::default(),
                    data: [0, 0, 0, if clear { 0 } else { 255 }].repeat(4),
                },
                presentation,
            ));
        Ok(())
    }
}

impl SharedShow {
    /// Called by each independent supervisor before selecting its next frame.
    /// An in-flight operator commit always wins. Never wait for a disk write.
    pub(crate) fn advance_sequence(
        &self,
        channel: Channel,
        epoch: u64,
        image_since: Option<Instant>,
        transport: &TransportControl,
    ) {
        if channel == Channel::Announcements {
            return;
        }
        let Ok(_guard) = self.commits.try_lock() else {
            return;
        };
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let ShowState {
            live,
            sequences,
            workspace,
            ..
        } = &mut *inner;
        let (sequence, active) = match channel {
            Channel::Audio => (&mut sequences.audio, live.audio.as_ref()),
            Channel::Background => (&mut sequences.visual, live.media.as_ref()),
            Channel::Announcements => return,
        };
        let now = Instant::now();
        if sequence.epoch != epoch || !sequence.due(now, active, image_since, transport) {
            return;
        }
        let revision = live.revision;
        if let Err(error) = sequence.advance(self, live, workspace, now, channel) {
            live.last_error = Some(error);
            live.revision = live.revision.saturating_add(1);
        }
        if revision != live.revision {
            // Use the server's non-rendering checkpoint path for auto-cues.
            inner.timer_boundary = true;
            drop(inner);
            self.notify_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::spawn_supervisor;
    use std::sync::atomic::Ordering;

    fn asset(id: &str, kind: MediaKind) -> MediaAsset {
        MediaAsset {
            markers: Vec::new(),
            id: id.into(),
            name: id.into(),
            path: file!().into(),
            kind,
            muted: true,
            looping: false,
            presentation: Default::default(),
        }
    }

    fn play(media: &MediaAsset) -> Command {
        Command::PlayBinMedia {
            media: media.clone(),
            collection: None,
        }
    }

    fn take(media: Option<&MediaAsset>) -> Command {
        let mut slide = Slide::text("cue", "text", "group");
        slide.media = media.cloned();
        Command::Take {
            presentation_name: "demo".into(),
            slide,
            next: None,
        }
    }

    #[test]
    fn retrigger_matrix_distinguishes_clicks_same_slide_and_adjacent_slides() {
        use MediaRetrigger::{Always, Automatic, Never};
        let file = tempfile::NamedTempFile::new().unwrap();
        for (kind, looping, foreground, click, adjacent) in [
            (MediaKind::Video, false, false, true, false),
            (MediaKind::Video, true, false, false, false),
            (MediaKind::Video, true, true, true, true),
            (MediaKind::Video, false, true, true, true),
            (MediaKind::Image, false, false, true, false),
            (MediaKind::Image, false, true, true, true),
            (MediaKind::Audio, true, false, true, false),
            (MediaKind::Audio, false, false, true, false),
        ] {
            for mode in [Automatic, Always, Never] {
                let mut item = asset("test", kind.clone());
                item.path = file.path().to_string_lossy().into_owned();
                item.looping = looping;
                item.presentation.foreground = foreground;
                item.presentation.retrigger = mode;
                let channel = channel_of(&item);
                let show = SharedShow::new(None).unwrap();
                let epoch = || show.inner.lock().unwrap().sequences.epoch(channel);
                let check = |command, automatic| {
                    let previous = epoch();
                    assert!(show.apply(command).accepted);
                    assert_eq!(
                        epoch() != previous,
                        mode == Always || (mode == Automatic && automatic),
                        "{kind:?}, loop={looping}, foreground={foreground}, mode={mode:?}"
                    );
                };
                assert!(show.apply(play(&item)).accepted);
                check(play(&item), click);
                check(
                    Command::SetMedia {
                        media: Some(item.clone()),
                    },
                    click,
                );
                let same = take(Some(&item));
                check(same.clone(), adjacent);
                check(same, click);
                check(take(Some(&item)), adjacent);
                let before_text = epoch();
                assert!(show.apply(take(None)).accepted);
                assert_eq!(
                    epoch(),
                    before_text,
                    "a text-only slide cannot restart media"
                );
                assert!(show.apply(Command::Clear { layer: None }).accepted);
                let cleared = epoch();
                assert!(show.apply(play(&item)).accepted);
                assert_ne!(epoch(), cleared);
            }
        }
    }

    #[test]
    fn announcement_repeats_follow_the_policy_without_touching_other_channels() {
        use MediaRetrigger::{Always, Automatic, Never};
        let file = tempfile::NamedTempFile::new().unwrap();
        for (mode, looping, foreground, same, adjacent) in [
            (Automatic, false, false, true, false),
            (Automatic, true, false, false, false),
            (Automatic, true, true, true, true),
            (Always, true, false, true, true),
            (Never, false, true, false, false),
        ] {
            let show = SharedShow::new(None).unwrap();
            let mut item = asset("announcement", MediaKind::Video);
            item.path = file.path().to_string_lossy().into_owned();
            item.presentation.retrigger = mode;
            item.presentation.foreground = foreground;
            item.looping = looping;
            let announce = || {
                let mut slide = Slide::text("notice", "text", "group");
                slide.media = Some(item.clone());
                Command::SetOverlay {
                    layer: Layer::Announcements,
                    slides: vec![slide],
                }
            };
            let epoch = || show.inner.lock().unwrap().sequences.announcements.epoch;
            let first = announce();
            assert!(show.apply(first.clone()).accepted);
            let initial = epoch();
            assert!(show.apply(first).accepted);
            assert_eq!(initial != epoch(), same);
            let repeated = epoch();
            assert!(show.apply(announce()).accepted);
            assert_eq!(repeated != epoch(), adjacent);
            let inner = show.inner.lock().unwrap();
            assert_eq!(inner.sequences.audio.epoch, 0);
            assert_eq!(inner.sequences.visual.epoch, 0);
        }
    }

    #[test]
    fn delayed_retriggers_keep_or_replace_the_original_deadline_and_active_clock() {
        use MediaRetrigger::{Always, Automatic, Never};
        let file = tempfile::NamedTempFile::new().unwrap();
        for (mode, looping, resets) in [
            (Automatic, true, false),
            (Automatic, false, true),
            (Always, true, true),
            (Never, false, false),
        ] {
            let mut clip = asset("clip", MediaKind::Video);
            clip.path = file.path().to_string_lossy().into_owned();
            clip.presentation.retrigger = mode;
            clip.looping = looping;
            clip.presentation.delay_ms = 60000;
            for from_slide in [false, true] {
                let show = SharedShow::new(None).unwrap();
                let command = if from_slide {
                    take(Some(&clip))
                } else {
                    play(&clip)
                };
                let deadline = || {
                    show.inner
                        .lock()
                        .unwrap()
                        .sequences
                        .pending_at(Channel::Background)
                };
                assert!(show.apply(command.clone()).accepted);
                let earlier = Instant::now() + Duration::from_secs(10);
                show.inner
                    .lock()
                    .unwrap()
                    .sequences
                    .visual
                    .pending
                    .as_mut()
                    .unwrap()
                    .at = earlier;
                assert!(show.apply(command.clone()).accepted);
                assert_eq!(deadline().unwrap() > earlier, resets);
                if from_slide {
                    let first = deadline();
                    assert!(show.apply(take(Some(&clip))).accepted);
                    if mode != Always {
                        assert_eq!(deadline(), first);
                    }
                }
                assert!(show.snapshot().media.is_none());
                show.inner
                    .lock()
                    .unwrap()
                    .sequences
                    .visual
                    .pending
                    .as_mut()
                    .unwrap()
                    .at = Instant::now();
                show.advance_sequence(Channel::Background, 0, None, &show.media_transport);
                assert_eq!(show.snapshot().media.as_ref(), Some(&clip));
                let replay = if from_slide {
                    Command::Take {
                        presentation_name: "demo".into(),
                        slide: show.snapshot().current.unwrap(),
                        next: None,
                    }
                } else {
                    command
                };
                assert!(show.apply(replay).accepted);
                assert_eq!(deadline().is_some(), resets);
                assert_eq!(show.inner.lock().unwrap().sequences.visual.epoch, 1);
                if let Some(pending) = &mut show.inner.lock().unwrap().sequences.visual.pending {
                    pending.at = Instant::now();
                }
                show.advance_sequence(Channel::Background, 1, None, &show.media_transport);
                assert_eq!(
                    show.inner.lock().unwrap().sequences.visual.epoch,
                    1 + u64::from(resets)
                );
            }
        }
    }

    #[test]
    fn never_reuses_an_identical_snapshot_only_and_cancels_other_delays() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut clip = asset("clip", MediaKind::Video);
        clip.path = file.path().to_string_lossy().into_owned();
        clip.presentation.retrigger = MediaRetrigger::Never;
        let show = SharedShow::new(None).unwrap();
        let epoch = || show.inner.lock().unwrap().sequences.visual.epoch;
        assert!(
            show.apply(Command::CueVideo {
                media: clip.clone()
            })
            .accepted
        );
        let paused = epoch();
        assert!(show.apply(play(&clip)).accepted);
        assert_ne!(epoch(), paused);
        assert!(!show.snapshot().cue_paused);
        let initial = epoch();
        let mut replacement = clip.clone();
        replacement.id = "later".into();
        replacement.presentation.delay_ms = 60000;
        assert!(show.apply(play(&replacement)).accepted);
        assert!(show.apply(play(&clip)).accepted);
        assert_eq!(epoch(), initial);
        assert!(
            show.inner
                .lock()
                .unwrap()
                .sequences
                .visual
                .pending
                .is_none()
        );
        clip.presentation.in_ms = 100;
        assert!(show.apply(play(&clip)).accepted);
        assert_ne!(epoch(), initial);
        let changed = epoch();
        clip.presentation.rate_percent = 150;
        assert!(show.apply(take(Some(&clip))).accepted);
        assert_ne!(epoch(), changed);
        assert_eq!(show.snapshot().media.as_ref(), Some(&clip));
    }

    #[test]
    fn slide_delay_is_owned_by_the_slide_and_never_restarts_an_adjacent_clip() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut video = asset("video", MediaKind::Video);
        video.path = file.path().to_str().unwrap().into();
        let mut delayed = video.clone();
        delayed.id = "later".into();
        delayed.presentation.delay_ms = 60000;
        let show = SharedShow::new(None).unwrap();
        assert!(show.apply(take(Some(&video))).accepted);
        let epoch = show.inner.lock().unwrap().sequences.visual.epoch;
        for cancel in [
            take(None),
            Command::Clear {
                layer: Some(Layer::Slide),
            },
            Command::ClearGroup {
                layers: vec![Layer::Slide],
                audio: false,
            },
        ] {
            assert!(show.apply(take(Some(&delayed))).accepted);
            let live = show.snapshot();
            assert_eq!(live.current.unwrap().media.as_ref(), Some(&delayed));
            assert_eq!(live.media.as_ref(), Some(&video));
            assert!(show.apply(cancel).accepted);
            assert!(
                show.inner
                    .lock()
                    .unwrap()
                    .sequences
                    .visual
                    .pending
                    .is_none()
            );
            assert!(show.apply(take(Some(&video))).accepted);
            assert_eq!(show.inner.lock().unwrap().sequences.visual.epoch, epoch);
        }
        delayed.kind = MediaKind::Audio;
        assert!(show.apply(take(Some(&delayed))).accepted);
        assert!(show.apply(take(None)).accepted);
        assert!(show.inner.lock().unwrap().sequences.audio.pending.is_none());
        assert!(
            show.apply(Command::SetMedia { media: Some(video) })
                .accepted
        );
        assert_ne!(show.inner.lock().unwrap().sequences.visual.epoch, epoch);
    }

    #[test]
    fn slide_and_direct_timing_runs_without_starting_a_bin_sequence() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut photo = asset("photo", MediaKind::Image);
        photo.path = file.path().to_str().unwrap().into();
        photo.presentation.delay_ms = 60000;
        photo.presentation.duration_ms = 100;
        photo.presentation.end = MediaEnd::Clear;
        photo.presentation.next = MediaNext::Next;
        let mut next = photo.clone();
        next.id = "other".into();
        next.presentation.delay_ms = 0;
        for command in [
            take(Some(&photo)),
            Command::SetMedia {
                media: Some(photo.clone()),
            },
        ] {
            let show = SharedShow::new(None).unwrap();
            assert!(show.apply(command).accepted);
            let from_slide = show.snapshot().current.is_some();
            if !from_slide {
                assert!(show.apply(take(None)).accepted);
            }
            show.set_workspace(Workspace::default()).unwrap();
            show.set_workspace(Workspace {
                media: vec![photo.clone(), next.clone()],
                ..Default::default()
            })
            .unwrap();
            assert!(show.snapshot().media.is_none());
            let epoch = {
                let mut inner = show.inner.lock().unwrap();
                let seq = &mut inner.sequences.visual;
                seq.pending.as_mut().unwrap().at = Instant::now();
                seq.epoch
            };
            show.advance_sequence(Channel::Background, epoch, None, &show.media_transport);
            assert_eq!(show.snapshot().media.as_ref(), Some(&photo));
            let active = show.inner.lock().unwrap().sequences.visual.epoch;
            if from_slide {
                assert!(show.apply(take(Some(&photo))).accepted);
                assert_eq!(show.inner.lock().unwrap().sequences.visual.epoch, active);
            }
            show.advance_sequence(
                Channel::Background,
                active,
                Some(Instant::now() - Duration::from_secs(1)),
                &show.media_transport,
            );
            assert!(show.snapshot().media.is_none());
            assert!(show.snapshot().current.is_some());
        }
    }

    #[test]
    fn order_respects_channel_membership_source_identity_and_playlist_order() {
        let mut a = asset("a", MediaKind::Image);
        let b = asset("b", MediaKind::Video);
        let audio = asset("song", MediaKind::Audio);
        let mut workspace = Workspace {
            media: vec![a.clone(), audio, b.clone()],
            media_collections: vec![MediaCollection {
                id: "list".into(),
                name: "list".into(),
                kind: MediaCollectionKind::Media,
                folder: false,
                parent_id: None,
                asset_ids: vec!["b".into(), "song".into(), "a".into()],
            }],
            ..Default::default()
        };
        let all = Order::Bin(None);
        let list = Order::Bin(Some("list".into()));
        a.presentation.next = MediaNext::Next;
        assert_eq!(all.next(&workspace, &a), Some(&b));
        assert_eq!(list.next(&workspace, &a), None);
        a.presentation.next = MediaNext::First;
        assert_eq!(list.next(&workspace, &a), Some(&b));
        assert_eq!(all.next(&workspace, &a), None);
        a.presentation.next = MediaNext::Random;
        assert_eq!(list.next(&workspace, &a), Some(&b));
        workspace.media_collections[0].asset_ids.remove(0);
        assert_eq!(list.next(&workspace, &a), None);
        workspace.media[0].path = "replacement".into();
        assert_eq!(all.next(&workspace, &a), None);
    }

    #[test]
    fn bin_commits_are_atomic_and_explicit_replay_invalidates_earlier_clocks() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut a = asset("a", MediaKind::Image);
        a.path = file.path().to_str().unwrap().into();
        a.presentation.duration_ms = 100;
        a.presentation.end = MediaEnd::Clear;
        let show = SharedShow::new(None).unwrap();
        let request = RuntimeRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: new_id(),
            command: play(&a),
        };
        assert!(show.apply_request(request.clone()).accepted);
        let epoch = || show.inner.lock().unwrap().sequences.visual.epoch;
        let initial = epoch();
        assert!(show.apply_request(request).accepted);
        assert_eq!(initial, epoch());
        let invalid = asset("", MediaKind::Video);
        assert!(
            !show
                .apply_batch(vec![Command::Clear { layer: None }, play(&invalid)])
                .accepted
        );
        assert_eq!(initial, epoch());
        assert_eq!(show.snapshot().media.as_ref(), Some(&a));
        assert!(show.apply(play(&a)).accepted);
        assert_ne!(initial, epoch());
        let previous = Some(Instant::now() - Duration::from_secs(1));
        let advance = |epoch, start| {
            show.advance_sequence(Channel::Background, epoch, start, &show.media_transport)
        };
        advance(initial, previous);
        advance(epoch(), None);
        advance(epoch(), Some(Instant::now()));
        assert!(show.snapshot().media.is_some());
        advance(epoch(), previous);
        assert!(show.snapshot().media.is_none());
    }

    #[test]
    fn delay_does_not_survive_clear_by_group_or_synchronous_media_replacement() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut a = asset("a", MediaKind::Image);
        a.path = file.path().to_str().unwrap().into();
        a.presentation.delay_ms = 1000;
        let mut song = a.clone();
        song.id = "song".into();
        song.kind = MediaKind::Audio;
        let show = SharedShow::new(None).unwrap();
        assert!(show.apply_batch(vec![play(&a), play(&song)]).accepted);
        assert!(show.snapshot().media.is_none());
        assert!(
            show.apply(Command::ClearGroup {
                layers: vec![Layer::Media],
                audio: false
            })
            .accepted
        );
        {
            let inner = show.inner.lock().unwrap();
            assert!(inner.sequences.visual.pending.is_none());
            assert!(inner.sequences.audio.pending.is_some());
        }
        song.presentation.delay_ms = 0;
        assert!(
            show.apply(Command::SetMedia {
                media: Some(song.clone())
            })
            .accepted
        );
        assert!(show.inner.lock().unwrap().sequences.audio.pending.is_none());
        assert_eq!(show.snapshot().audio.as_ref(), Some(&song));
    }

    #[test]
    fn removing_the_origin_during_the_next_delay_cancels_the_transition() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut a = asset("a", MediaKind::Image);
        a.path = file.path().to_str().unwrap().into();
        a.presentation.duration_ms = 10;
        a.presentation.next = MediaNext::Next;
        a.presentation.end = MediaEnd::Black;
        let mut b = a.clone();
        b.id = "b".into();
        b.presentation.delay_ms = 100;
        let show = SharedShow::new(None).unwrap();
        let mut ws = Workspace {
            media: vec![a.clone(), b],
            ..Default::default()
        };
        show.set_workspace(ws.clone()).unwrap();
        assert!(show.apply(play(&a)).accepted);
        let epoch = show.inner.lock().unwrap().sequences.visual.epoch;
        show.advance_sequence(
            Channel::Background,
            epoch,
            Some(Instant::now() - Duration::from_secs(1)),
            &show.media_transport,
        );
        assert!(
            show.inner
                .lock()
                .unwrap()
                .sequences
                .visual
                .pending
                .is_some()
        );
        assert_eq!(
            show.latest_frame
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .pixels
                .data,
            [0, 0, 0, 255].repeat(4)
        );
        ws.media.remove(0);
        show.set_workspace(ws).unwrap();
        assert!(
            show.inner
                .lock()
                .unwrap()
                .sequences
                .visual
                .pending
                .is_none()
        );
        assert!(show.inner.lock().unwrap().live.media.is_none());
        assert_eq!(show.snapshot().media.unwrap().id, "a");
    }

    #[test]
    fn headless_image_timer_starts_after_publication() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("image.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 30, 40, 255]))
            .save(&png)
            .unwrap();
        let mut a = asset("a", MediaKind::Image);
        a.path = png.to_str().unwrap().into();
        a.presentation.duration_ms = 30;
        a.presentation.next = MediaNext::Next;
        let mut b = a.clone();
        b.id = "b".into();
        b.presentation.duration_ms = 0;
        let show = SharedShow::new(None).unwrap();
        show.set_workspace(Workspace {
            media: vec![a.clone(), b.clone()],
            ..Default::default()
        })
        .unwrap();
        assert!(show.apply(play(&a)).accepted);
        let worker = spawn_supervisor(
            show.clone(),
            dir.path().join("unused"),
            dir.path().into(),
            None,
        );
        let deadline = Instant::now() + Duration::from_secs(4);
        while show.snapshot().media.as_ref() != Some(&b) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(3));
        }
        show.shutdown.store(true, Ordering::Release);
        worker.join().unwrap();
        assert_eq!(show.snapshot().media.as_ref(), Some(&b));
        assert!(show.latest_frame.lock().unwrap().is_some());
    }
}
