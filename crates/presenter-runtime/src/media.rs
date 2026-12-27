//! Supervises an isolated decoder without tying its lifetime to the operator UI.
#[path = "media_markers.rs"]
mod media_markers;
use crate::{PublishedFrame, SharedShow};
use presenter_core::{AudioPolicy, MediaAsset, MediaKind};
use presenter_media::{
    Frame, FrameReader,
    transport::{
        Channel, MAX_TRANSPORT_LINE, TRANSPORT_QUEUE_CAPACITY, TransportAction, TransportRequest,
        TransportStatus,
    },
};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

// Plugin discovery can recur after cache eviction. It happens before the
// decoder opens its frame channel. Keep the actual first-frame deadline short.
const DECODER_STARTUP_SECS: u64 = if cfg!(windows) { 90 } else { 35 };

/// Commands and status have independent bounded channels; decoder stalls never
/// lock the show-state mutex or its command listener.
#[derive(Default)]
pub struct TransportControl {
    state: Mutex<TransportStatus>,
    markers: Mutex<media_markers::Playback>,
    commands: Mutex<VecDeque<TransportRequest>>,
    generation: AtomicU64,
    // A new selection can reuse an id before the old decoder has exited.
    selection_epoch: AtomicU64,
    manual_edits: AtomicU64,
    retry: std::sync::atomic::AtomicBool,
    retry_play: std::sync::atomic::AtomicBool,
}
impl TransportControl {
    pub fn snapshot(&self) -> TransportStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub(crate) fn selected_snapshot(&self, epoch: u64) -> TransportStatus {
        if self.selection_epoch.load(Ordering::Acquire) == epoch {
            self.snapshot()
        } else {
            TransportStatus::default()
        }
    }
    pub(crate) fn ended(&self, id: &str) -> bool {
        let status = self.state.lock().unwrap_or_else(|e| e.into_inner());
        status.available
            && status.ended
            && !status.playing
            && status.error.is_none()
            && status.media_id.as_deref() == Some(id)
            // The decoder may have reported EOS between two supervisor
            // polls. Deliver its last markers before advancing a playlist.
            && self.markers.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }
    fn available(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .available
    }
    pub fn enqueue(&self, request: TransportRequest) -> Result<(), String> {
        request.action.validate()?;
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.available || state.media_id.as_deref() != Some(&request.media_id) {
            return Err("The selected media decoder is not ready or has changed".into());
        }
        let mut commands = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        if commands.len() >= TRANSPORT_QUEUE_CAPACITY {
            return Err("Media transport queue is full".into());
        }
        if matches!(
            request.action,
            TransportAction::Play | TransportAction::Pause
        ) {
            self.manual_edits.fetch_add(1, Ordering::AcqRel);
        }
        commands.push_back(request);
        Ok(())
    }
    pub(crate) fn request_restart(&self) {
        self.retry.store(true, Ordering::Release);
    }
    fn reset(&self, id: Option<String>) {
        self.retry.store(false, Ordering::Release);
        self.generation.fetch_add(1, Ordering::Relaxed);
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = TransportStatus {
            media_id: id,
            ..Default::default()
        };
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
    fn update(&self, id: &str, generation: u64, status: TransportStatus) {
        self.update_telemetry(
            id,
            generation,
            media_markers::Telemetry {
                status,
                ..Default::default()
            },
        );
    }
    fn update_telemetry(&self, id: &str, generation: u64, telemetry: media_markers::Telemetry) {
        let mut current = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(Ordering::Relaxed) == generation
            && current.media_id.as_deref() == Some(id)
        {
            self.markers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(&telemetry);
            let mut status = telemetry.status;
            status.media_id = Some(id.into());
            *current = status;
        }
    }
    fn fail(&self, id: &str, error: String) {
        self.fail_generation(id, self.generation.load(Ordering::Acquire), error);
    }
    fn fail_generation(&self, id: &str, generation: u64, error: String) {
        let mut status = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(Ordering::Acquire) == generation
            && status.media_id.as_deref() == Some(id)
        {
            self.generation.fetch_add(1, Ordering::AcqRel);
            status.available = false;
            status.playing = false;
            status.audio_peak_db.clear();
            status.audio_rms_db.clear();
            status.error = Some(error);
        }
    }
    fn drain(&self) -> Vec<TransportRequest> {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect()
    }
}

fn selected_media(state: &presenter_core::LiveState, channel: Channel) -> Option<&MediaAsset> {
    match channel {
        Channel::Background => state.media.as_ref(),
        Channel::Announcements => state.announcement_media.as_ref(),
        Channel::Audio => state.audio.as_ref(),
    }
}
fn controller(show: &SharedShow, channel: Channel) -> &Arc<TransportControl> {
    match channel {
        Channel::Background => &show.media_transport,
        Channel::Announcements => &show.announcement_transport,
        Channel::Audio => &show.audio_transport,
    }
}

pub(crate) fn handle_transport(
    request: tiny_http::Request,
    show: &SharedShow,
    method: tiny_http::Method,
    body: &[u8],
    channel: Channel,
) {
    let transport = controller(show, channel);
    match method {
        tiny_http::Method::Get => {
            let inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            let status = transport.selected_snapshot(inner.sequences.epoch(channel));
            drop(inner);
            crate::respond(request, 200, serde_json::to_value(status).unwrap())
        }
        tiny_http::Method::Put => match serde_json::from_slice::<TransportRequest>(body) {
            Ok(control) => {
                if let Err(error) = control.action.validate() {
                    return crate::respond(request, 400, serde_json::json!({"error":error}));
                }
                let mut inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
                if transport.selection_epoch.load(Ordering::Acquire)
                    != inner.sequences.epoch(channel)
                    || !selected_media(&inner.live, channel)
                        .is_some_and(|m| m.id == control.media_id)
                {
                    drop(inner);
                    return crate::respond(
                        request,
                        409,
                        serde_json::json!({"error":"The active media has changed"}),
                    );
                }
                let status = transport.snapshot();
                if matches!(control.action, TransportAction::Play)
                    && status.media_id.as_deref() == Some(&control.media_id)
                    && !status.available
                    && status.error.is_some()
                {
                    transport.retry_play.store(true, Ordering::Release);
                    transport.request_restart();
                    inner.sequences.manual_control(channel, status.ended);
                    drop(inner);
                    return crate::respond(request, 202, serde_json::json!({"accepted":true}));
                }
                let result = transport.enqueue(control);
                if result.is_ok() {
                    inner.sequences.manual_control(channel, status.ended);
                }
                drop(inner);
                match result {
                    Ok(()) => crate::respond(request, 202, serde_json::json!({"accepted":true})),
                    Err(error) => crate::respond(request, 409, serde_json::json!({"error":error})),
                }
            }
            Err(error) => {
                crate::respond(request, 400, serde_json::json!({"error":error.to_string()}))
            }
        },
        _ => crate::respond(
            request,
            405,
            serde_json::json!({"error":"Use GET or PUT for media transport"}),
        ),
    }
}

// Only resume an audio decoder that this policy paused. A new music track,
// manual override or decoder restart invalidates an earlier resume claim.
#[derive(Default)]
struct Foreground {
    previous: [Option<u64>; 2],
    resume: Option<(u64, u64)>,
}
impl Foreground {
    fn refresh(
        &mut self,
        show: &SharedShow,
        control: &TransportControl,
        session: &Session,
        music: &MediaAsset,
    ) {
        let mut playing = [None, None];
        let mut clear = false;
        let mut pause = false;
        let mut begin_pause = false;
        {
            let inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.live.audio.as_ref() != Some(music) {
                return;
            }
            for (i, channel) in [Channel::Background, Channel::Announcements]
                .into_iter()
                .enumerate()
            {
                let policy = inner.workspace.settings.foreground[i];
                if policy == AudioPolicy::Keep {
                    continue;
                }
                let Some(video) =
                    selected_media(&inner.live, channel).filter(|m| m.kind == MediaKind::Video)
                else {
                    continue;
                };
                let source = controller(show, channel);
                if source.selection_epoch.load(Ordering::Acquire) != inner.sequences.epoch(channel)
                {
                    continue;
                }
                let status = source.state.lock().unwrap_or_else(|e| e.into_inner());
                if !status.playing
                    || !status.available
                    || status.ended
                    || status.media_id.as_ref() != Some(&video.id)
                {
                    continue;
                }
                if matches!(
                    policy,
                    AudioPolicy::PauseIfAudible | AudioPolicy::ClearIfAudible
                ) && (video.muted || !status.has_audio)
                {
                    continue;
                }
                let token = source.generation.load(Ordering::Acquire);
                playing[i] = Some(token);
                let new = self.previous[i] != Some(token);
                match policy {
                    AudioPolicy::Clear | AudioPolicy::ClearIfAudible => clear |= new,
                    AudioPolicy::Pause | AudioPolicy::PauseIfAudible => {
                        pause = true;
                        begin_pause |= new;
                    }
                    _ => {}
                }
            }
        }
        let generation = control.generation.load(Ordering::Acquire);
        let edits = control.manual_edits.load(Ordering::Acquire);
        if self.resume != Some((generation, edits)) {
            self.resume = None;
        }
        if clear {
            let _commit = show.commits.lock().unwrap_or_else(|e| e.into_inner());
            let mut inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.live.audio.as_ref() == Some(music)
                && control.selection_epoch.load(Ordering::Acquire)
                    == inner.sequences.epoch(Channel::Audio)
                && crate::commit_commands(&mut inner, [presenter_core::Command::ClearAudio]).is_ok()
            {
                show.finish_commit(inner);
            }
            self.resume = None;
        } else if pause && begin_pause && self.resume.is_none() {
            let audio = control.state.lock().unwrap_or_else(|e| e.into_inner());
            if !audio.available {
                return;
            }
            if audio.playing
                && !audio.ended
                && session.controls.try_send(TransportAction::Pause).is_ok()
            {
                self.resume = Some((generation, edits));
            }
        } else if !pause
            && self.resume.is_some()
            && session.controls.try_send(TransportAction::Play).is_ok()
        {
            self.resume = None;
        }
        self.previous = playing;
    }
}

pub fn spawn_supervisor(
    show: SharedShow,
    worker: PathBuf,
    channel_dir: PathBuf,
    plugin_path: Option<PathBuf>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let threads = Channel::ALL.map(|channel| {
            let (show, worker, channel_dir, plugin_path) = (
                show.clone(),
                worker.clone(),
                channel_dir.clone(),
                plugin_path.clone(),
            );
            thread::spawn(move || {
                supervise_channel(show, worker, channel_dir, plugin_path, channel)
            })
        });
        for thread in threads {
            let _ = thread.join();
        }
    })
}

// Exactly one paused decoder may be staged for the following slide. Its
// audio tap, transport and first frame stay private until the matching Take.
// The show never blocks waiting for it. Failed or stale cues fall back to
// opening the selected file normally.
type StatusRoute = Arc<Mutex<(Arc<TransportControl>, u64)>>;
struct Prepared {
    asset: MediaAsset,
    mix: presenter_core::AudioMix,
    modified: Option<std::time::SystemTime>,
    audio: Mutex<Option<presenter_media::pcm::Reader>>,
    session: Session,
    first: Option<Frame>,
}
impl Prepared {
    fn ready(&mut self) -> anyhow::Result<bool> {
        let session = &mut self.session;
        if session.child.try_wait()?.is_some() {
            anyhow::bail!("Preload exited");
        }
        if self.first.is_some() {
            return Ok(true);
        }
        if session.started.elapsed() > Duration::from_secs(DECODER_STARTUP_SECS) {
            anyhow::bail!("Preload timeout");
        }
        // Video preroll may finish before the audio sink and the transport.
        // A prepared cue promises both a first frame and working controls.
        if !session
            .route
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .available()
        {
            return Ok(false);
        }
        if session.reader.is_none() {
            if let Ok(reader) = FrameReader::open(&session.path) {
                session.reader = Some(reader)
            } else {
                return Ok(false);
            }
        }
        self.first = session.reader.as_mut().unwrap().latest()?;
        Ok(self.first.is_some())
    }
    fn promote(
        mut self,
        transport: &Arc<TransportControl>,
        reader: &Mutex<Option<presenter_media::pcm::Reader>>,
        frames: &crate::FrameSlot,
        paused: bool,
    ) -> Option<Session> {
        if self.session.child.try_wait().ok()?.is_some()
            || self.modified != fs::metadata(&self.asset.path).ok()?.modified().ok()
        {
            return None;
        }
        {
            let mut route = self.session.route.lock().unwrap_or_else(|e| e.into_inner());
            let status = route.0.snapshot();
            if status.error.is_some() {
                return None;
            }
            if !paused {
                self.session.controls.try_send(TransportAction::Play).ok()?;
            }
            let generation = transport.generation.load(Ordering::Acquire);
            if status.available {
                transport.update(&self.asset.id, generation, status);
            }
            *route = (transport.clone(), generation);
        }
        *reader.lock().unwrap_or_else(|e| e.into_inner()) =
            self.audio.into_inner().unwrap_or_else(|e| e.into_inner());
        if let Some(first) = self.first.take() {
            self.session.saw_frame = true;
            *frames.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(PublishedFrame::new(first, self.asset.presentation));
        }
        Some(self.session)
    }
}

#[derive(Default)]
struct Preload {
    previous: Option<MediaAsset>,
    inflight: Option<Prepared>,
    requested: Option<Instant>,
}
impl Preload {
    fn clear(&mut self, show: &SharedShow) {
        *show
            .prepared_video
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        self.inflight = None;
    }
    fn refresh(
        &mut self,
        show: &SharedShow,
        worker: &PathBuf,
        dir: &PathBuf,
        plugins: Option<&std::path::Path>,
    ) {
        let request = {
            let inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            let live = &inner.live;
            live.next
                .as_ref()
                .and_then(|s| s.media.as_ref())
                .filter(|asset| {
                    asset.kind == MediaKind::Video && Some(*asset) != live.media.as_ref()
                })
                .cloned()
        };
        if request != self.previous {
            self.clear(show);
            self.previous = request;
            self.requested = self.previous.as_ref().map(|_| Instant::now());
        }
        if let Some(when) = self.requested
            && when.elapsed() >= Duration::from_millis(90)
        {
            self.requested = None;
            let Some(asset) = self.previous.clone() else {
                return;
            };
            let Ok(info) = fs::metadata(&asset.path) else {
                return;
            };
            if !info.is_file() {
                return;
            }
            let mix = show
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .workspace
                .settings
                .main_audio
                .clone();
            let audio = Mutex::new(None);
            let control = Arc::new(TransportControl::default());
            control.reset(Some(asset.id.clone()));
            if let Ok(session) = Session::spawn(
                worker,
                dir,
                &asset,
                plugins,
                control,
                &mix,
                &audio,
                true,
                scale_for_hd(show),
            ) {
                self.inflight = Some(Prepared {
                    asset,
                    mix,
                    session,
                    audio,
                    first: None,
                    modified: info.modified().ok(),
                });
            }
        }
        if let Some(active) = self.inflight.as_mut() {
            match active.ready() {
                Ok(true) => {
                    let mut ready = show
                        .prepared_video
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if ready.as_ref() != Some(&active.asset.id) {
                        *ready = Some(active.asset.id.clone());
                    }
                }
                Ok(false) => {}
                Err(_) => self.clear(show),
            }
        }
    }
    fn take(
        &mut self,
        show: &SharedShow,
        asset: &MediaAsset,
        mix: &presenter_core::AudioMix,
    ) -> Option<Prepared> {
        if self.inflight.as_ref().is_some_and(|p| {
            p.asset == *asset && p.mix == *mix && (!p.session.hd || scale_for_hd(show))
        }) {
            *show
                .prepared_video
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            self.previous = None;
            self.inflight.take()
        } else {
            None
        }
    }
}

fn supervise_channel(
    show: SharedShow,
    worker: PathBuf,
    channel_dir: PathBuf,
    plugin_path: Option<PathBuf>,
    channel: Channel,
) {
    let transport = controller(&show, channel);
    let audio_frame = Mutex::new(None);
    let frames = match channel {
        Channel::Background => &*show.latest_frame,
        Channel::Announcements => &*show.announcement_frame,
        Channel::Audio => &audio_frame,
    };
    let mut selected: Option<MediaAsset> = None;
    let mut session: Option<Session> = None;
    let mut spare = Vec::new();
    let mut retired: VecDeque<Arc<Frame>> = VecDeque::new();
    let mut cued = false;
    let mut policy = Foreground::default();
    let mut next_policy = Instant::now();
    let mut preload = Preload::default();
    let mut full_size_retry = false;
    let mut next_preload = Instant::now();
    let mut epoch = 0;
    let mut image_since = None;
    while !show.shutdown.load(Ordering::Relaxed) {
        if let Some(asset) = selected.as_ref().filter(|asset| !asset.markers.is_empty()) {
            media_markers::dispatch(&show, channel, epoch, asset, transport);
        }
        show.advance_sequence(channel, epoch, image_since, transport);
        let retry = transport.retry.swap(false, Ordering::AcqRel);
        let selection = {
            let inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            let current = selected_media(&inner.live, channel);
            let paused = channel == Channel::Background && inner.live.cue_paused;
            let next_epoch = inner.sequences.epoch(channel);
            let changed = epoch != next_epoch || cued != paused || current != selected.as_ref();
            // Marker actions are owned snapshots and can be large. Copy the
            // selection only when opening a decoder, not on every frame poll.
            (changed || retry).then(|| {
                (
                    current.cloned(),
                    paused,
                    next_epoch,
                    channel == Channel::Background && inner.sequences.terminal_media().is_some(),
                    changed,
                )
            })
        };
        if let Some((media, paused, next_epoch, terminal, changed)) = selection {
            if changed {
                full_size_retry = false;
            }
            image_since = None;
            epoch = next_epoch;
            let explicit_play = transport.retry_play.swap(false, Ordering::AcqRel);
            let start_paused = paused && !(explicit_play && !changed && retry);
            cued = paused;
            policy.resume = None;
            *show
                .recording
                .reader(channel)
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            session = None; // Kill and reap only the decoder being replaced.
            selected = media.clone();
            transport.reset(media.as_ref().map(|m| m.id.clone()));
            transport
                .markers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .arm(media.as_ref().is_some_and(|m| !m.markers.is_empty()));
            transport.selection_epoch.store(epoch, Ordering::Release);
            // Reaping an old worker may have taken longer than the next
            // operator action. Do not start a decoder for a superseded cue.
            {
                let inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
                if inner.sequences.epoch(channel) != epoch
                    || selected_media(&inner.live, channel) != media.as_ref()
                {
                    continue;
                }
            }
            match media {
                None => {
                    if !terminal {
                        *frames.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                    spare = vec![];
                    retired.clear();
                    let cache = match channel {
                        Channel::Announcements => Some(&show.announcement_preview),
                        Channel::Background => Some(&show.preview),
                        Channel::Audio => None,
                    };
                    if let Some(cache) = cache {
                        *cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                }
                Some(asset) if asset.kind == MediaKind::Image => match load_image(&asset.path) {
                    Ok(frame) => {
                        let inner = show.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if inner.sequences.epoch(channel) != epoch
                            || selected_media(&inner.live, channel) != Some(&asset)
                        {
                            continue;
                        }
                        *frames.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(PublishedFrame::new(frame, asset.presentation));
                        image_since = Some(Instant::now());
                        drop(inner);
                        show.notify_frame();
                    }
                    Err(error) => {
                        let message =
                            format!("Image failed; retaining the last stable frame: {error:#}");
                        transport.fail(&asset.id, message.clone());
                        show.set_error(message);
                    }
                },
                Some(asset) => {
                    if asset.kind == MediaKind::Audio {
                        *frames.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                    let mix = show
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .workspace
                        .settings
                        .main_audio
                        .clone();
                    let warm = if channel == Channel::Background {
                        preload.take(&show, &asset, &mix).and_then(|prepared| {
                            prepared.promote(
                                transport,
                                show.recording.reader(channel),
                                frames,
                                start_paused,
                            )
                        })
                    } else {
                        None
                    };
                    if let Some(prepared) = warm {
                        session = Some(prepared);
                        show.notify_frame();
                    } else {
                        match Session::spawn(
                            &worker,
                            &channel_dir,
                            &asset,
                            plugin_path.as_deref(),
                            transport.clone(),
                            &mix,
                            show.recording.reader(channel),
                            start_paused,
                            !full_size_retry && scale_for_hd(&show),
                        ) {
                            Ok(active) => session = Some(active),
                            Err(error) => {
                                let message = format!(
                                    "Decoder could not start; retaining the last stable frame: {error:#}"
                                );
                                transport.fail(&asset.id, message.clone());
                                show.set_error(message);
                            }
                        }
                    }
                }
            }
        }
        if channel == Channel::Background && Instant::now() >= next_preload {
            preload.refresh(&show, &worker, &channel_dir, plugin_path.as_deref());
            next_preload = Instant::now() + Duration::from_millis(25);
        }
        if let Some(active) = session.as_mut() {
            if channel == Channel::Audio
                && !active.finished
                && Instant::now() >= next_policy
                && let Some(asset) = selected.as_ref()
            {
                policy.refresh(&show, transport, active, asset);
                next_policy = Instant::now() + Duration::from_millis(30);
            }
            for request in transport.drain() {
                if selected.as_ref().is_some_and(|m| m.id == request.media_id)
                    && active.controls.try_send(request.action).is_err()
                {
                    transport.fail(
                        &request.media_id,
                        "Decoder control channel is full or disconnected".into(),
                    );
                }
            }
            if active.reader.is_none()
                && active.path.exists()
                && let Ok(reader) = FrameReader::open(&active.path)
            {
                // The first-frame timeout starts after plug-in discovery, which
                // can take longer than ten seconds on a cold workstation.
                active.started = Instant::now();
                active.reader = Some(reader);
            }
            if let Some(reader) = &mut active.reader {
                if spare.is_empty()
                    && let Some(index) = retired
                        .iter()
                        .position(|frame| Arc::strong_count(frame) == 1)
                    && let Ok(frame) = Arc::try_unwrap(retired.remove(index).unwrap())
                {
                    spare = frame.data;
                }
                match reader.latest_reusing(&mut spare) {
                    Ok(Some(frame)) => {
                        let Some(asset) = selected.as_ref() else {
                            continue;
                        };
                        active.saw_frame = true;
                        let old = frames
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .replace(PublishedFrame::new(frame, asset.presentation));
                        show.notify_frame();
                        if let Some(previous) = old {
                            if retired.len() >= 2 {
                                retired.pop_front();
                            }
                            retired.push_back(previous.pixels);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => show.set_error(format!(
                        "Rejected a media frame; retaining the last stable frame: {error:#}"
                    )),
                }
            }
            if !active.finished {
                if !active.initialized
                    && active.reader.is_some()
                    && (active.saw_frame || channel == Channel::Audio)
                {
                    active.initialized = transport.available();
                }
                match active.child.try_wait() {
                    Ok(Some(status))
                        if !status.success()
                            && active.hd
                            && !active.saw_frame
                            && !full_size_retry =>
                    {
                        // GPU allocation or negotiation may fail on one driver.
                        // Retry once with normal playbin negotiation, before Take.
                        active.finished = true;
                        full_size_retry = true;
                        transport.request_restart();
                    }
                    Ok(Some(status)) => {
                        active.finished = true;
                        if let Some(asset) = &selected {
                            transport.fail(&asset.id, format!("Media decoder exited ({status})"));
                        }
                        if !status.success() {
                            let diagnostic = String::from_utf8_lossy(
                                &active.diagnostic.lock().unwrap_or_else(|e| e.into_inner()),
                            )
                            .to_string();
                            show.set_error(format!(
                                "Media decoder exited ({status}); last stable frame retained. {}",
                                diagnostic.trim()
                            ));
                        }
                    }
                    Ok(None)
                        if !active.initialized
                            && active.started.elapsed()
                                > Duration::from_secs(if active.reader.is_none() {
                                    DECODER_STARTUP_SECS
                                } else {
                                    10
                                }) =>
                    {
                        if active.hd && !active.saw_frame && !full_size_retry {
                            full_size_retry = true;
                            active.finished = true;
                            transport.request_restart();
                            continue;
                        }
                        let message = if active.reader.is_none() {
                            "Media decoder initialization timed out"
                        } else if channel != Channel::Audio && !active.saw_frame {
                            "Media decoder has not returned a frame after 10 seconds"
                        } else {
                            "Media transport has not become ready after 10 seconds"
                        };
                        show.set_error(message);
                        if let Some(asset) = &selected {
                            transport.fail(&asset.id, message.into());
                        }
                        active.finished = true;
                        let _ = active.child.kill();
                        let _ = active.child.wait();
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let message = format!("Decoder status failed: {error}");
                        if let Some(asset) = &selected {
                            transport.fail(&asset.id, message.clone());
                        }
                        show.set_error(message);
                        active.finished = true;
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(
            if session.as_ref().is_some_and(|s| !s.finished) {
                3
            } else {
                15
            },
        ));
    }
}

fn load_image(path: &str) -> anyhow::Result<Frame> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(presenter_media::MAX_WIDTH);
    limits.max_image_height = Some(presenter_media::MAX_HEIGHT);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?.into_rgba8();
    Ok(Frame {
        stream_id: Frame::new_stream_id(),
        sequence: 1,
        width: image.width(),
        height: image.height(),
        timestamp_ns: 0,
        format: Default::default(),
        data: image.into_raw(),
    })
}

/// A larger live audience target always wins. A prepared decoder is never
/// promoted if the required resolution changed while the next cue was paused.
fn scale_for_hd(show: &SharedShow) -> bool {
    if !cfg!(target_os = "linux") || std::env::var("EKKYA_VA_SCALE").as_deref() != Ok("auto") {
        return false;
    }
    let state = show.inner.lock().unwrap_or_else(|e| e.into_inner());
    let mut audience = false;
    for output in &state.live.outputs {
        if output.width > 1920 || output.height > 1080 {
            return false;
        }
        audience |= output.role == presenter_core::ScreenRole::Audience && output.enabled;
    }
    if !audience {
        return false;
    }
    drop(state);
    !show
        .displays
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .windows
        .values()
        .any(|w| w.width > 1920 || w.height > 1080)
}
struct Session {
    hd: bool,
    route: StatusRoute,
    child: Child,
    path: PathBuf,
    reader: Option<FrameReader>,
    diagnostic: Arc<Mutex<Vec<u8>>>,
    started: Instant,
    initialized: bool,
    finished: bool,
    saw_frame: bool,
    controls: mpsc::SyncSender<TransportAction>,
}
impl Session {
    #[allow(clippy::too_many_arguments)]
    fn spawn(
        worker: &PathBuf,
        channel_dir: &PathBuf,
        asset: &MediaAsset,
        plugin_path: Option<&std::path::Path>,
        transport: Arc<TransportControl>,
        mix: &presenter_core::AudioMix,
        reader: &Mutex<Option<presenter_media::pcm::Reader>>,
        paused: bool,
        hd: bool,
    ) -> anyhow::Result<Self> {
        fs::create_dir_all(channel_dir)?;
        let path = channel_dir.join(format!("{}.rgba", presenter_core::new_id()));
        let mut command = Command::new(worker);
        command
            .args(["--parented", "--mmap"])
            .arg(&path)
            .arg("--file")
            .arg(&asset.path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        presenter_media::configure_decoder(&mut command, plugin_path)?;
        command.env_remove("EKKYA_HD_PROJECTION");
        if hd && asset.kind == MediaKind::Video {
            command.env("EKKYA_HD_PROJECTION", "1");
        }
        if asset.looping {
            command.arg("--loop");
        }
        let clip = &asset.presentation;
        if clip.in_ms != 0
            || clip.out_ms.is_some()
            || clip.rate_percent != 100
            || clip.gain_db != 0
            || clip.audio != Default::default()
        {
            command.arg("--clip").arg(serde_json::to_string(clip)?);
        }
        if paused {
            command.arg("--paused");
        }
        let pcm_path = path.with_extension("pcm");
        let pcm = if asset.muted {
            command.arg("--mute");
            None
        } else {
            let pcm = presenter_media::pcm::Reader::create(&pcm_path)?;
            command.arg("--pcm").arg(&pcm_path);
            if std::env::var_os("EKKYA_TEST_SILENT").is_some() {
                command.arg("--silent-output");
            }
            Some(pcm)
        };
        if *mix != presenter_core::AudioMix::default() {
            let mut config = mix.clone();
            if asset.kind != MediaKind::Audio {
                config.fade_ms = 0;
            }
            command
                .arg("--audio-mix")
                .arg(serde_json::to_string(&config)?);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                drop(pcm);
                let _ = fs::remove_file(pcm_path);
                return Err(e.into());
            }
        };
        *reader.lock().unwrap_or_else(|e| e.into_inner()) = pcm;
        let mut stdin = child.stdin.take().expect("stdin was piped");
        let stdout = child.stdout.take().expect("stdout was piped");
        let mut stderr = child.stderr.take().expect("stderr was piped");
        let (controls, control_rx) = mpsc::sync_channel(TRANSPORT_QUEUE_CAPACITY);
        std::thread::spawn(move || {
            for action in control_rx {
                if serde_json::to_writer(&mut stdin, &action).is_err()
                    || stdin.write_all(b"\n").and_then(|_| stdin.flush()).is_err()
                {
                    break;
                }
            }
        });
        let asset_id = asset.id.clone();
        let generation = transport.generation.load(Ordering::Relaxed);
        let route = Arc::new(Mutex::new((transport, generation)));
        let current = route.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                match reader
                    .by_ref()
                    .take((MAX_TRANSPORT_LINE + 1) as u64)
                    .read_until(b'\n', &mut line)
                {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.len() > MAX_TRANSPORT_LINE || !line.ends_with(b"\n") => {
                        let route = current.lock().unwrap_or_else(|e| e.into_inner());
                        route.0.fail_generation(
                            &asset_id,
                            route.1,
                            "Decoder telemetry exceeded the bounded message limit".into(),
                        );
                        break;
                    }
                    Ok(_) => {
                        if let Ok(status) =
                            serde_json::from_slice::<media_markers::Telemetry>(&line)
                        {
                            let route = current.lock().unwrap_or_else(|e| e.into_inner());
                            route.0.update_telemetry(&asset_id, route.1, status);
                        }
                    }
                }
            }
        });
        let diagnostic = Arc::new(Mutex::new(Vec::new()));
        let output = diagnostic.clone();
        thread::spawn(move || {
            let mut chunk = [0; 1024];
            while let Ok(length) = stderr.read(&mut chunk) {
                if length == 0 {
                    break;
                }
                let mut buffer = output.lock().unwrap_or_else(|e| e.into_inner());
                buffer.extend_from_slice(&chunk[..length]);
                if buffer.len() > 4096 {
                    let remove = buffer.len() - 4096;
                    buffer.drain(..remove);
                }
            }
        });
        Ok(Self {
            route,
            child,
            path,
            reader: None,
            diagnostic,
            started: Instant::now(),
            initialized: false,
            hd: hd && asset.kind == MediaKind::Video,
            finished: false,
            saw_frame: false,
            controls,
        })
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.reader = None;
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.path.with_extension("pcm"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_audio_and_capture_snapshot_tracks_live_transport_without_opening_devices() {
        use presenter_core::{Command, LiveState, Workspace};
        let dir = tempfile::tempdir().unwrap();
        let show = SharedShow::new(Some(dir.path().to_owned())).unwrap();
        // Cue validation requires a regular file. No decoder or capture worker is started.
        let track = dir.path().join("synthetic-track");
        fs::write(&track, []).unwrap();
        let cue = Command::SetMedia {
            media: Some(MediaAsset {
                markers: Vec::new(),
                presentation: Default::default(),
                id: "track".into(),
                kind: MediaKind::Audio,
                path: track.to_string_lossy().into_owned(),
                name: "Track".into(),
                muted: true,
                looping: false,
            }),
        };
        assert!(show.apply(cue.clone()).accepted);
        let epoch = show.inner.lock().unwrap().sequences.epoch(Channel::Audio);
        let audio = &show.audio_transport;
        audio.selection_epoch.store(epoch, Ordering::Release);
        *audio.state.lock().unwrap() = TransportStatus {
            media_id: Some("track".into()),
            available: true,
            position_seconds: 12.25,
            duration_seconds: Some(87.5),
            ..Default::default()
        };
        {
            let mut capture = show.recording.status.lock().unwrap();
            capture.running = true;
            capture.frames = 2;
            capture.path = Some("private-capture-path".into());
        }
        let reply = show.apply(Command::SetStageMessage { text: "Cue".into() });
        assert!(reply.accepted);
        let server = crate::start_server(show.clone(), 0).unwrap();
        let response = crate::test_client()
            .get(format!("http://{}/state", server.address))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
        assert!(!response.contains("private-capture-path"));
        let state: LiveState = serde_json::from_str(&response).unwrap();
        for live in [reply.state, state, show.display_snapshot()] {
            assert_eq!(live.audio_remaining_seconds, Some(76));
            assert_eq!(live.video_remaining_seconds, None);
            assert_eq!(live.capture_status, "Запись");
        }
        let saved = fs::read_to_string(dir.path().join("show-state.json")).unwrap();
        assert!(!saved.contains("audio_remaining_seconds"));
        assert!(!saved.contains("capture_status"));
        let restored = SharedShow::new(Some(dir.path().to_owned()))
            .unwrap()
            .snapshot();
        assert_eq!(restored.audio_remaining_seconds, None);
        assert_eq!(restored.capture_status, "Остановлен");

        let revision = show.snapshot().revision;
        audio.state.lock().unwrap().position_seconds = 87.4;
        assert_eq!(show.snapshot().audio_remaining_seconds, Some(1));
        audio.state.lock().unwrap().ended = true;
        assert_eq!(show.snapshot().audio_remaining_seconds, Some(0));
        audio.state.lock().unwrap().ended = false;
        audio.state.lock().unwrap().duration_seconds = None;
        assert_eq!(show.snapshot().audio_remaining_seconds, None);
        audio.state.lock().unwrap().duration_seconds = Some(150.);
        audio.state.lock().unwrap().media_id = Some("old-track".into());
        assert_eq!(show.snapshot().audio_remaining_seconds, None);
        audio.state.lock().unwrap().media_id = Some("track".into());
        assert_eq!(show.snapshot().revision, revision);
        assert!(show.apply(cue).accepted);
        assert_eq!(
            show.snapshot().audio_remaining_seconds,
            None,
            "re-cue of same ID must wait for its decoder"
        );
        assert!(show.apply(Command::ClearAudio).accepted);
        assert_eq!(show.display_snapshot().audio_remaining_seconds, None);

        show.set_workspace(Workspace {
            language: "en".into(),
            ..Default::default()
        })
        .unwrap();
        for (running, streamed, finishing, frames, failed, expected) in [
            (true, false, false, 0, false, "Starting"),
            (true, true, false, 1, false, "Streaming"),
            (true, false, false, 7, false, "Recording"),
            (true, true, true, 45, false, "Finishing"),
            (false, false, false, 0, true, "Capture error"),
            (false, true, false, 45, false, "Stopped"),
        ] {
            {
                let mut capture = show.recording.status.lock().unwrap();
                capture.running = running;
                capture.streamed = streamed;
                capture.finishing = finishing;
                capture.frames = frames;
                capture.error = failed.then(|| "Private encoder details".into());
            }
            assert_eq!(show.display_snapshot().capture_status, expected);
        }
    }

    #[test]
    fn transport_rejects_stale_assets_and_limits_queued_commands() {
        let transport = TransportControl::default();
        transport.reset(Some("clip".into()));
        let generation = transport.generation.load(Ordering::Relaxed);
        transport.update(
            "clip",
            generation,
            TransportStatus {
                available: true,
                playing: true,
                ..Default::default()
            },
        );
        assert!(transport.selected_snapshot(0).available);
        assert!(!transport.selected_snapshot(1).available);
        assert!(
            transport
                .enqueue(TransportRequest {
                    media_id: "old".into(),
                    action: TransportAction::Pause
                })
                .is_err()
        );
        for _ in 0..TRANSPORT_QUEUE_CAPACITY {
            transport
                .enqueue(TransportRequest {
                    media_id: "clip".into(),
                    action: TransportAction::Pause,
                })
                .unwrap();
        }
        assert!(
            transport
                .enqueue(TransportRequest {
                    media_id: "clip".into(),
                    action: TransportAction::Play
                })
                .is_err()
        );
        assert_eq!(transport.drain().len(), TRANSPORT_QUEUE_CAPACITY);
        transport.reset(Some("clip".into()));
        transport.update(
            "clip",
            generation,
            TransportStatus {
                available: true,
                ..Default::default()
            },
        );
        assert!(
            !transport.snapshot().available,
            "late telemetry from an old decoder cannot revive it"
        );
        assert!(transport.drain().is_empty());
    }
    #[test]
    fn transport_api_is_read_only_until_decoder_ready_and_rejects_bad_commands() {
        let show = SharedShow::new(None).unwrap();
        let server = crate::start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}/media/transport", server.address);
        let state: TransportStatus = crate::test_client()
            .get(&url)
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert!(!state.available);
        assert!(matches!(
            crate::test_client()
                .put(&url)
                .send_json(serde_json::json!({"media_id":"clip","action":"pause"})),
            Err(ureq::Error::StatusCode(409))
        ));
        assert!(matches!(
            crate::test_client()
                .put(&url)
                .send_json(serde_json::json!({"media_id":"clip","action":"seek","seconds":-1})),
            Err(ureq::Error::StatusCode(400))
        ));
        assert!(matches!(
            crate::test_client()
                .put(&url)
                .send_json(serde_json::json!({"action":"pause"})),
            Err(ureq::Error::StatusCode(400))
        ));
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }
    #[test]
    fn image_background_does_not_need_a_decoder_process() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
            .save(&path)
            .unwrap();
        let frame = load_image(path.to_str().unwrap()).unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(&frame.data[..4], &[1, 2, 3, 255]);
    }
}
