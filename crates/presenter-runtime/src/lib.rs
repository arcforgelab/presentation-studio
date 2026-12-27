//! Independently owned show state and a loopback-only operator protocol.
//!
//! The server has no client lease: an operator disconnect never clears the show.
pub mod automation;
pub mod media;
mod media_sequence;
mod presentation_api;
pub mod recording;

use anyhow::{Context, Result};
use presenter_core::*;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

pub const DEFAULT_PORT: u16 = 18180;

#[cfg(test)]
fn test_client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}
const MAX_BODY: u64 = 16 * 1024 * 1024;

/// A selected cue can be newer than its decoded frame. Keep the sampled
/// pixels and the settings used to display them together across preroll,
/// errors, late-joining windows, preview reads and capture startup.
#[derive(Clone)]
pub struct PublishedFrame {
    pub pixels: Arc<presenter_media::Frame>,
    pub presentation: MediaPresentation,
}
impl PublishedFrame {
    fn new(pixels: presenter_media::Frame, presentation: MediaPresentation) -> Self {
        Self {
            pixels: Arc::new(pixels),
            presentation,
        }
    }
}
pub type FrameSlot = Mutex<Option<PublishedFrame>>;

#[derive(Clone)]
pub struct SharedShow {
    pub instance_id: String,
    pub recording: Arc<recording::Recording>,
    pub inner: Arc<Mutex<ShowState>>,
    pub shutdown: Arc<AtomicBool>,
    /// At most one not-yet-processed media notification for all decoders.
    /// Headless shows never install a callback.
    pub frame_event: Arc<std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>>,
    pub frame_pending: Arc<AtomicBool>,
    pub latest_frame: Arc<FrameSlot>,
    pub announcement_frame: Arc<FrameSlot>,
    pub announcement_transport: Arc<media::TransportControl>,
    pub audio_transport: Arc<media::TransportControl>,
    announcement_preview: Arc<Mutex<Option<CachedPreview>>>,
    pub displays: Arc<Mutex<DisplayStatus>>,
    /// Windowed copies are transient and independent of the live configuration.
    mirrors: Arc<Mutex<std::collections::BTreeMap<String, String>>>,
    pub media_transport: Arc<media::TransportControl>,
    /// Only populated after a complete, paused video frame is available.
    prepared_video: Arc<Mutex<Option<String>>>,
    preview: Arc<Mutex<Option<CachedPreview>>>,
    thumbnails: Arc<presentation_api::ThumbnailService>,
    pub automation: Arc<automation::AutomationController>,
    state_dir: Option<PathBuf>,
    commits: Arc<Mutex<()>>,
}
struct CachedPreview {
    tag: String,
    frame: std::sync::Weak<presenter_media::Frame>,
    png: Option<Vec<u8>>,
    preview: Vec<u8>,
    size: [u32; 2],
}

pub struct ShowState {
    pub live: LiveState,
    pub workspace: Arc<Workspace>,
    pub fonts: WorkspaceFonts,
    requests: VecDeque<(String, Vec<u8>)>,
    clock: Instant,
    build_clock: Instant,
    timer_boundary: bool,
    sequences: media_sequence::Sequences,
}

/// The operator launches its show under <data-dir>/show-state. Never take
/// paths from the loopback workspace request, only IDs in this local store.
fn read_fonts(state_dir: Option<&Path>, workspace: &Workspace) -> Result<WorkspaceFonts> {
    if workspace.font_sources().next().is_none() {
        return Ok(Default::default());
    }
    let directory = state_dir
        .filter(|dir| dir.ends_with("show-state"))
        .and_then(Path::parent)
        .context("No local library for workspace fonts")?;
    Ok(presenter_store::Store::read_fonts(directory, workspace)?)
}

pub(crate) fn preserve_invalid(path: &Path, error: &anyhow::Error) -> Result<String> {
    let backup = path.with_extension(format!("invalid-{}.json", new_id()));
    fs::rename(path, &backup).context("preserve unreadable show data")?;
    let warning = format!(
        "Invalid saved file preserved at {}. {error:#}",
        backup.display()
    );
    let _ = writeln!(std::io::stderr(), "{warning}");
    Ok(warning)
}

fn stage_transport_sample(
    asset: &MediaAsset,
    status: &presenter_media::transport::TransportStatus,
) -> Option<(Option<u64>, Option<StageMediaPosition>)> {
    if !status.available
        || status.media_id.as_ref() != Some(&asset.id)
        || status.error.is_some()
        || !status.position_seconds.is_finite()
    {
        return None;
    }
    let duration = status
        .duration_seconds
        .filter(|t| t.is_finite() && *t >= 0.);
    let position = status.position_seconds.max(0.);
    let remaining = if status.ended {
        Some(0)
    } else {
        duration.map(|t| (t - position).max(0.).ceil() as u64)
    };
    let sample = (!asset.markers.is_empty()).then(|| {
        let end_ms = duration.map(|t| asset.presentation.source_ms(t));
        let source_ms = asset.presentation.source_ms(position);
        StageMediaPosition {
            source_ms: if status.ended {
                end_ms.unwrap_or(source_ms)
            } else {
                source_ms
            },
            end_ms,
        }
    });
    Some((remaining, sample))
}

fn stage_epochs(show: &ShowState) -> [u64; 2] {
    use presenter_media::transport::Channel;
    [Channel::Background, Channel::Audio].map(|channel| show.sequences.epoch(channel))
}

impl SharedShow {
    pub fn notify_frame(&self) {
        if let Some(wake) = self.frame_event.get()
            && !self.frame_pending.swap(true, Ordering::AcqRel)
        {
            wake();
        }
    }
    pub fn new(state_dir: Option<PathBuf>) -> Result<Self> {
        if let Some(dir) = &state_dir {
            fs::create_dir_all(dir)?;
        }
        let mut live = LiveState::default();
        let mut workspace = Workspace::default();
        if let Some(dir) = &state_dir {
            let path = dir.join("show-state.json");
            if path.exists() {
                let bytes = fs::read(&path)?;
                let decoded = (|| -> Result<(LiveState, Workspace)> {
                    let (live, workspace): (LiveState, Workspace) = serde_json::from_slice(&bytes)?;
                    workspace.validate().map_err(anyhow::Error::msg)?;
                    validate_stage_layouts(&live.stage_layouts, &live.stage_assignments)
                        .map_err(anyhow::Error::msg)?;
                    Workspace {
                        outputs: live.outputs.clone(),
                        ..Default::default()
                    }
                    .validate()
                    .map_err(anyhow::Error::msg)?;
                    let mut checked = LiveState::default();
                    if let Some(run) = &live.message_run {
                        run.preset.validate().map_err(anyhow::Error::msg)?;
                        if let Some(theme) = &run.theme {
                            checked
                                .apply(Command::SetOverlay {
                                    layer: Layer::Props,
                                    slides: vec![theme.clone()],
                                })
                                .map_err(anyhow::Error::msg)?;
                        }
                    }
                    for timer in &live.timers {
                        checked
                            .apply(Command::SetTimer {
                                timer: timer.clone(),
                            })
                            .map_err(anyhow::Error::msg)?;
                    }
                    if let Some(slide) = live.current.clone() {
                        checked
                            .apply(Command::Take {
                                presentation_name: live.presentation_name.clone(),
                                slide,
                                next: live.next.clone(),
                            })
                            .map_err(anyhow::Error::msg)?;
                    }
                    for (layer, slides) in &live.overlays {
                        checked
                            .apply(Command::SetOverlay {
                                layer: *layer,
                                slides: slides.clone(),
                            })
                            .map_err(anyhow::Error::msg)?;
                    }
                    Ok((live, workspace))
                })();
                match decoded {
                    Ok(restored) => {
                        (live, workspace) = restored;
                        if live
                            .media
                            .as_ref()
                            .is_some_and(|m| m.kind == MediaKind::Audio)
                            && live.audio.is_none()
                        {
                            live.audio = live.media.take();
                        }
                    }
                    Err(error) => {
                        // Never replace a file written by a newer version with an empty state.
                        if let Ok(value) = serde_json::from_slice::<Value>(&bytes)
                            && value[1]["version"]
                                .as_u64()
                                .is_some_and(|v| v > u64::from(DOCUMENT_VERSION))
                        {
                            anyhow::bail!(
                                "The saved show was written by a newer version. {error:#}"
                            );
                        }
                        live.last_error = Some(preserve_invalid(&path, &error)?);
                    }
                }
                live.test = Default::default();
                // Transport positions and capture sessions cannot survive a restart.
                live.video_remaining_seconds = None;
                live.audio_remaining_seconds = None;
                live.video_position = None;
                live.audio_position = None;
                live.capture_status.clear();
                // A restart cannot account for time spent down; paused timers make this explicit.
                for timer in &mut live.timers {
                    timer.running = false;
                }
            }
        }
        let fonts = read_fonts(state_dir.as_deref(), &workspace).unwrap_or_else(|error| {
            live.last_error = Some(error.to_string());
            Default::default()
        });
        let automation = automation::AutomationController::load(state_dir.as_deref())?;
        if let Some(error) = automation.status().last_error {
            live.last_error = Some(
                live.last_error
                    .map_or_else(|| error.clone(), |previous| format!("{previous}\n{error}")),
            );
        }
        Ok(Self {
            instance_id: "unbound".into(),
            recording: Default::default(),
            inner: Arc::new(Mutex::new(ShowState {
                live,
                workspace: Arc::new(workspace),
                fonts,
                requests: VecDeque::new(),
                clock: Instant::now(),
                build_clock: Instant::now(),
                timer_boundary: false,
                sequences: Default::default(),
            })),
            shutdown: Arc::new(AtomicBool::new(false)),
            frame_event: Default::default(),
            frame_pending: Default::default(),
            latest_frame: Arc::new(Mutex::new(None)),
            announcement_frame: Default::default(),
            announcement_transport: Default::default(),
            audio_transport: Default::default(),
            announcement_preview: Default::default(),
            displays: Arc::new(Mutex::new(DisplayStatus::default())),
            mirrors: Default::default(),
            media_transport: Arc::new(media::TransportControl::default()),
            prepared_video: Default::default(),
            preview: Arc::new(Mutex::new(None)),
            thumbnails: Arc::new(presentation_api::ThumbnailService::new()),
            automation: Arc::new(automation),
            state_dir,
            commits: Default::default(),
        })
    }

    /// Identifies the workspace owner for native client handshakes. This prevents an
    /// operator from accidentally controlling a different workspace on a reused port.
    /// It is an identity check, not an authentication credential.
    pub fn with_instance_id(mut self, id: String) -> Result<Self> {
        if id.is_empty() || id.len() > 256 {
            anyhow::bail!("instance_id must contain 1–256 bytes");
        }
        self.instance_id = id;
        Ok(self)
    }

    pub fn snapshot(&self) -> LiveState {
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.tick();
        let mut live = show.projected_live();
        let epochs = stage_epochs(&show);
        let ru = show.workspace.language == "ru";
        drop(show);
        self.populate_stage_sources(&mut live, epochs, ru);
        live
    }

    // Run without the show lock. These values are derived on the returned copy
    // and never become part of the persisted cue or increment its revision.
    fn populate_stage_sources(&self, live: &mut LiveState, epochs: [u64; 2], ru: bool) {
        let sample =
            |asset: Option<&MediaAsset>, kind, channel: &media::TransportControl, epoch| {
                let asset = asset.filter(|m| m.kind == kind)?;
                let status = channel.selected_snapshot(epoch);
                stage_transport_sample(asset, &status)
            };
        (live.video_remaining_seconds, live.video_position) = sample(
            live.media.as_ref(),
            MediaKind::Video,
            &self.media_transport,
            epochs[0],
        )
        .unwrap_or_default();
        (live.audio_remaining_seconds, live.audio_position) = sample(
            live.audio.as_ref(),
            MediaKind::Audio,
            &self.audio_transport,
            epochs[1],
        )
        .unwrap_or_default();
        let capture = self
            .recording
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (english, russian) = if capture.error.is_some() {
            ("Capture error", "Ошибка захвата")
        } else if capture.finishing {
            ("Finishing", "Завершение")
        } else if !capture.running {
            ("Stopped", "Остановлен")
        } else if capture.frames == 0 {
            ("Starting", "Подготовка")
        } else if capture.streamed {
            ("Streaming", "Трансляция")
        } else {
            ("Recording", "Запись")
        };
        live.capture_status = if ru { russian } else { english }.into();
    }

    pub fn open_mirror(&self, source: &str) -> Result<String> {
        let state = self.snapshot();
        if !state.outputs.iter().any(|o| o.id == source) {
            anyhow::bail!("Choose a configured screen");
        }
        let mut mirrors = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        if mirrors.len() >= 8 {
            anyhow::bail!("At most eight windowed previews can be open at once");
        }
        let id = format!("window-{}", new_id());
        mirrors.insert(id.clone(), source.to_owned());
        drop(mirrors);
        self.notify_frame();
        Ok(id)
    }
    pub fn close_mirror(&self, id: &str) -> bool {
        let removed = self
            .mirrors
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some();
        if removed {
            self.notify_frame();
        }
        removed
    }
    pub fn mirror_source(&self, id: &str) -> Option<String> {
        self.mirrors
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
    }
    /// Render with extra independent surfaces. Never save these windows or
    /// change the role, monitor assignment or enabled flag of their source.
    pub fn display_snapshot(&self) -> LiveState {
        let mut live = self.snapshot();
        let mut copies = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        copies.retain(|_, source| live.outputs.iter().any(|o| o.id == *source));
        for (id, source) in copies.iter() {
            let Some(mut copy) = live.outputs.iter().find(|o| &o.id == source).cloned() else {
                continue;
            };
            if live.outputs.iter().any(|o| o.id == *id) {
                continue;
            }
            copy.id = id.clone();
            let [w, h] = copy.logical_size();
            copy.width = w;
            copy.height = h;
            copy.routing = Default::default();
            copy.calibration = Calibration {
                background: copy.calibration.background,
                ..Default::default()
            };
            copy.enabled = true;
            copy.target = OutputTarget::System {
                monitor: None,
                fullscreen: false,
            };
            if let Some(layout) = live.stage_assignments.get(source).cloned() {
                live.stage_assignments.insert(id.clone(), layout);
            }
            live.outputs.push(copy);
        }
        drop(copies);
        if live.outputs.iter().any(|o| {
            o.device_count() > 1
                || o.routing.key.is_some()
                || o.calibration.target.is_some()
                || o.routing.disabled
        }) {
            let mut ids = live
                .outputs
                .iter()
                .map(|o| o.id.clone())
                .collect::<std::collections::HashSet<_>>();
            let mut windows = Vec::new();
            for mut o in std::mem::take(&mut live.outputs) {
                if o.routing.disabled {
                    o.enabled = false;
                }
                if !o.enabled {
                    windows.push(o);
                    continue;
                }
                for device in o.projected_devices() {
                    if device.id != o.id && !ids.insert(device.id.clone()) {
                        continue;
                    }
                    windows.push(device);
                }
            }
            live.outputs = windows;
        }
        live
    }

    pub fn close_output(&self, id: &str) {
        if self.close_mirror(id) {
            return;
        }
        let _commit = self.commits.lock().unwrap_or_else(|e| e.into_inner());
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let owner = show
            .live
            .outputs
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.id.clone())
            .or_else(|| {
                show.live
                    .outputs
                    .iter()
                    .find(|o| o.projected_devices().iter().any(|w| w.id == id))
                    .map(|o| o.id.clone())
            });
        if let Some(output) = show
            .live
            .outputs
            .iter_mut()
            .find(|o| Some(&o.id) == owner.as_ref() && o.enabled)
        {
            output.enabled = false;
            show.live.revision = show.live.revision.saturating_add(1);
            let snapshot = (show.live.clone(), show.workspace.clone());
            drop(show);
            if let Err(error) = self.persist(&snapshot.0, &snapshot.1) {
                self.set_error(format!("Could not save the closed screen: {error:#}"));
            }
        }
    }

    pub fn apply_request(&self, request: RuntimeRequest) -> RuntimeReply {
        let _commit = self.commits.lock().unwrap_or_else(|e| e.into_inner());
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.tick();
        let payload = serde_json::to_vec(&request.command).unwrap_or_default();
        let error = if request.protocol_version != PROTOCOL_VERSION {
            Some(format!(
                "Unsupported protocol version {}; expected {PROTOCOL_VERSION}",
                request.protocol_version
            ))
        } else if request.request_id.is_empty() || request.request_id.len() > 256 {
            Some("request_id must contain 1–256 bytes".into())
        } else if let Some((_, previous)) = show
            .requests
            .iter()
            .find(|(id, _)| id == &request.request_id)
        {
            let matches = previous == &payload;
            return RuntimeReply {
                accepted: matches,
                error: if matches {
                    None
                } else {
                    Some("request_id was already used for a different command".into())
                },
                state: show.projected_live(),
            };
        } else {
            None
        };
        if let Some(error) = error {
            return RuntimeReply {
                accepted: false,
                error: Some(error),
                state: show.projected_live(),
            };
        }
        match commit_commands(&mut show, std::iter::once(request.command)) {
            Ok(()) => {
                show.requests.push_back((request.request_id, payload));
                let mut bytes: usize = show
                    .requests
                    .iter()
                    .map(|(id, payload)| id.len() + payload.len())
                    .sum();
                while show.requests.len() > 1024 || bytes > MAX_BODY as usize {
                    if let Some((id, payload)) = show.requests.pop_front() {
                        bytes -= id.len() + payload.len();
                    } else {
                        break;
                    }
                }
                self.finish_commit(show)
            }
            Err(error) => RuntimeReply {
                accepted: false,
                error: Some(error),
                state: show.projected_live(),
            },
        }
    }

    pub fn apply(&self, command: Command) -> RuntimeReply {
        self.apply_request(RuntimeRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: new_id(),
            command,
        })
    }

    /// Stages every action before committing. A failing macro/cue cannot partly
    /// clear or replace a show. Media supervisors and output windows see one state.
    pub fn apply_batch(&self, commands: Vec<Command>) -> RuntimeReply {
        let _commit = self.commits.lock().unwrap_or_else(|e| e.into_inner());
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.tick();
        match commit_commands(&mut show, commands) {
            Ok(()) => self.finish_commit(show),
            Err(error) => RuntimeReply {
                accepted: false,
                error: Some(error),
                state: show.projected_live(),
            },
        }
    }

    fn finish_commit(&self, show: std::sync::MutexGuard<'_, ShowState>) -> RuntimeReply {
        let mut state = show.live.clone();
        let terminal = show.sequences.terminal_media().cloned();
        let epochs = stage_epochs(&show);
        let workspace = show.workspace.clone();
        drop(show);
        // Prompt a redraw as soon as the live snapshot is visible. Durable
        // acknowledgement still waits for the crash recovery file.
        self.notify_frame();
        if let Err(error) = self.persist(&state, &workspace) {
            let message = format!("Show is active but state could not be saved: {error:#}");
            self.set_error(&message);
            state.last_error = Some(message);
        }
        state.media = state.media.or(terminal);
        self.populate_stage_sources(&mut state, epochs, workspace.language == "ru");
        RuntimeReply {
            accepted: true,
            error: None,
            state,
        }
    }

    pub fn set_workspace(&self, workspace: Workspace) -> Result<()> {
        workspace.validate().map_err(anyhow::Error::msg)?;
        let _commit = self.commits.lock().unwrap_or_else(|e| e.into_inner());
        let (mut live, reload_fonts) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.tick();
            let reload = inner.workspace.font_sources().ne(workspace.font_sources())
                || (inner.fonts.is_empty() && workspace.font_sources().next().is_some());
            (inner.live.clone(), reload)
        };
        // A lost font must not block syncing slides, timers or output controls.
        let mut font_error = None;
        let fonts = reload_fonts.then(|| {
            read_fonts(self.state_dir.as_deref(), &workspace).unwrap_or_else(|error| {
                font_error = Some(error.to_string());
                Default::default()
            })
        });
        if let Some(error) = &font_error {
            live.last_error = Some(error.clone());
        }
        let preferences = &workspace.settings;
        let credit = if preferences.church_tools && preferences.copyright {
            preferences.copyright_text.clone()
        } else {
            String::new()
        };
        let changed = reload_fonts
            || live.ignore_background != preferences.ignore_background
            || live.stats != preferences.stats
            || live.credit != credit;
        if changed {
            live.ignore_background = preferences.ignore_background;
            live.stats = preferences.stats;
            live.credit = credit;
            live.revision = live.revision.saturating_add(1);
        }
        self.persist(&live, &workspace)?;
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if changed {
            inner.live.ignore_background = live.ignore_background;
            inner.live.stats = live.stats;
            inner.live.credit = live.credit;
            inner.live.revision = live.revision;
        }
        inner.prune_sequences(&workspace);
        inner.workspace = Arc::new(workspace);
        if let Some(fonts) = fonts {
            inner.fonts = fonts;
        }
        if let Some(error) = font_error {
            inner.live.last_error = Some(error);
        }
        drop(inner);
        if changed {
            self.notify_frame();
        }
        Ok(())
    }

    pub fn set_error(&self, error: impl Into<String>) {
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.live.last_error = Some(error.into());
    }

    /// Checkpoint at natural completion and shutdown, even if an operator is
    /// polling continuously. Never serialize to disk on a rendering thread.
    fn checkpoint_timers(&self, exiting: bool) {
        if self.state_dir.is_none() {
            return;
        }
        let Ok(_guard) = self.commits.try_lock() else {
            return;
        };
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !state.timer_boundary
            && !state.live.timers.iter().any(|t| t.running)
            && state.live.message_run.is_none()
            && state.live.prop_runs.is_empty()
        {
            return;
        }
        state.tick();
        if !state.timer_boundary && !exiting {
            return;
        }
        state.timer_boundary = false;
        let snapshot = state.live.clone();
        let workspace = state.workspace.clone();
        drop(state);
        if let Err(error) = self.persist(&snapshot, &workspace) {
            self.set_error(format!("Timer checkpoint failed: {error:#}"));
        }
    }

    fn persist(&self, live: &LiveState, workspace: &Workspace) -> Result<()> {
        if let Some(dir) = &self.state_dir {
            let temporary = tempfile::NamedTempFile::new_in(dir)?;
            {
                let mut writer = std::io::BufWriter::with_capacity(128 * 1024, temporary.as_file());
                serde_json::to_writer(&mut writer, &(live, workspace))?;
                writer.flush()?;
            }
            temporary.as_file().sync_all()?;
            temporary
                .persist(dir.join("show-state.json"))
                .map_err(|e| e.error)?;
        }
        Ok(())
    }
}

fn commit_commands(
    show: &mut ShowState,
    commands: impl IntoIterator<Item = Command>,
) -> std::result::Result<(), String> {
    let mut staged = show.live.clone();
    let mut sequences = show.sequences.clone();
    let mut reset_clock = false;
    for command in commands {
        reset_clock |= matches!(command, Command::Take { .. });
        validate_command(&command)?;
        sequences.apply(&mut staged, command)?;
    }
    show.live = staged;
    show.sequences = sequences;
    if reset_clock {
        show.build_clock = Instant::now();
    }
    Ok(())
}

impl ShowState {
    fn tick(&mut self) {
        let elapsed_ms = self.build_clock.elapsed().as_millis() as u64;
        if self.live.current.as_ref().is_some_and(Slide::has_builds) {
            self.live.builds.advance(elapsed_ms);
        }
        self.build_clock += std::time::Duration::from_millis(elapsed_ms);
        let now = Instant::now();
        let elapsed = now.duration_since(self.clock).as_secs_f64();
        self.clock = now;
        let mut crossed = false;
        for timer in &mut self.live.timers {
            crossed |= timer.advance(elapsed);
        }
        let (changed, boundary) = self.live.advance_controls(elapsed);
        if crossed || changed {
            self.timer_boundary |= crossed || boundary;
            self.live.revision = self.live.revision.saturating_add(1);
        }
    }
    fn active_presentation(&self) -> Option<&Presentation> {
        // Slide UUIDs are authoritative; names are allowed to be duplicated.
        self.live.current.as_ref().and_then(|s| {
            self.workspace
                .presentations
                .iter()
                .find(|p| p.slides.iter().any(|slide| slide.id == s.id))
        })
    }
}

fn validate_command(command: &Command) -> std::result::Result<(), String> {
    match command {
        Command::SetOutputs { outputs } => {
            let mut physical = std::collections::HashSet::new();
            let mut count = 0usize;
            for output in outputs.iter().flat_map(OutputConfig::projected_devices) {
                if let OutputTarget::System { monitor, .. } = &output.target {
                    count += 1;
                    if count > 32 {
                        return Err("Too many active system outputs".into());
                    }
                    if let Some(id) = monitor
                        && !physical.insert(id.clone())
                    {
                        return Err("Monitor already assigned".into());
                    }
                }
                match &output.target {
                    OutputTarget::System { monitor:None,.. } | OutputTarget::Placeholder => {},
                    OutputTarget::System { monitor:Some(_),fullscreen:true } => {},
                    OutputTarget::System { monitor:Some(_),fullscreen:false } => return Err("A named display requires fullscreen output".into()),
                    _ => return Err("NDI, Blackmagic and Syphon output adapters are not implemented in this build".into()),
                }
            }
        }
        Command::SetOverlay {
            layer: Layer::Announcements,
            slides,
        } if slides.iter().any(|s| {
            s.media
                .as_ref()
                .is_some_and(|m| !Path::new(&m.path).is_file())
        }) =>
        {
            return Err(
                "Announcement media file does not exist or is not a regular local file".into(),
            );
        }
        Command::SetMedia { media: Some(media) }
        | Command::CueVideo { media }
        | Command::PlayBinMedia { media, .. } => {
            if !Path::new(&media.path).is_file() {
                return Err("Media file does not exist or is not a regular local file".into());
            }
        }
        Command::SetMessage { text } | Command::SetStageMessage { text }
            if text.len() > 64 * 1024 =>
        {
            return Err("Message exceeds 64 KiB".into());
        }
        Command::Take { slide, next, .. } => {
            if let Some(media) = &slide.media
                && !Path::new(&media.path).is_file()
            {
                return Err(
                    "Slide media file does not exist or is not a regular local file".into(),
                );
            }
            for s in std::iter::once(slide).chain(next.as_ref()) {
                if s.transition_ms > 60_000 {
                    return Err("Transition exceeds 60 seconds".into());
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub struct ServerHandle {
    pub address: SocketAddr,
    pub thread: thread::JoinHandle<()>,
}

/// Binds IPv4 loopback only. The OS rejects a second runtime on the same port.
pub fn start_server(show: SharedShow, port: u16) -> Result<ServerHandle> {
    let server = Server::http(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port))
        .map_err(|e| anyhow::anyhow!("bind runtime loopback listener: {e}"))?;
    let address = server
        .server_addr()
        .to_ip()
        .context("runtime listener is not TCP")?;
    let scheduler = automation::start_scheduler(show.clone());
    let thread = thread::spawn(move || {
        let mut checkpoint = Instant::now();
        while !show.shutdown.load(Ordering::Relaxed) {
            if checkpoint.elapsed() >= Duration::from_millis(100) {
                show.checkpoint_timers(false);
                checkpoint = Instant::now();
            }
            match server.recv_timeout(Duration::from_millis(100)) {
                Ok(Some(request)) => handle_request(request, &show, address.port()),
                Ok(None) => {
                    show.inner.lock().unwrap_or_else(|e| e.into_inner()).tick();
                }
                Err(error) => {
                    show.set_error(format!("Runtime server: {error}"));
                    break;
                }
            }
        }
        show.shutdown.store(true, Ordering::Relaxed);
        let _ = scheduler.join();
        show.checkpoint_timers(true);
    });
    Ok(ServerHandle { address, thread })
}

fn handle_request(mut request: Request, show: &SharedShow, port: u16) {
    // No cross-origin web app may control this local native service. Validating Host
    // also closes DNS rebinding paths to the loopback listener.
    let host = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str());
    let valid_host = host == Some(format!("127.0.0.1:{port}").as_str())
        || host == Some(format!("localhost:{port}").as_str());
    let cross_origin = request.headers().iter().any(|h| {
        h.field.equiv("Origin")
            || (h.field.equiv("Sec-Fetch-Site") && h.value.as_str() == "cross-site")
    });
    if !valid_host || cross_origin {
        return respond(
            request,
            403,
            json!({"error":"Only native local clients are accepted"}),
        );
    }
    let method = request.method().clone();
    let url = request.url().to_owned();
    let path = url.split('?').next().unwrap_or(&url);
    // Chunked streaming endpoints need a real streaming implementation. Return 501
    // rather than a misleading successful one-shot response.
    let mut chunked = None;
    for parameter in url
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or_default()
        .split('&')
    {
        let (name, value) = parameter.split_once('=').unwrap_or((parameter, ""));
        if percent_encoding::percent_decode_str(name).decode_utf8_lossy() == "chunked" {
            if chunked.is_some() {
                return respond(request, 400, json!({"error":"Duplicate chunked parameter"}));
            }
            chunked = Some(match value {
                "false" => false,
                "true" => true,
                _ => {
                    return respond(
                        request,
                        400,
                        json!({"error":"chunked must be true or false"}),
                    );
                }
            });
        }
    }
    if chunked == Some(true) || path.ends_with("/updates") {
        return respond(
            request,
            501,
            json!({"error":"Streaming API updates are not implemented"}),
        );
    }
    let needs_body = matches!(method, Method::Post | Method::Put);
    let mut body = Vec::new();
    if needs_body {
        if request.body_length().is_some_and(|n| n as u64 > MAX_BODY) {
            return respond(request, 413, json!({"error":"Request exceeds 16 MiB"}));
        }
        match request
            .as_reader()
            .take(MAX_BODY + 1)
            .read_to_end(&mut body)
        {
            Ok(_) if body.len() as u64 <= MAX_BODY => {}
            _ => {
                return respond(
                    request,
                    413,
                    json!({"error":"Could not read request within 16 MiB limit"}),
                );
            }
        }
    }
    if let Some(channel) = presenter_media::transport::Channel::ALL
        .into_iter()
        .find(|c| c.transport() == path)
    {
        return media::handle_transport(request, show, method, &body, channel);
    }
    if path == "/capture" || path.starts_with("/capture/") {
        return recording::route(request, show, method, path, &body);
    }
    if path == "/automation" || path.starts_with("/automation/") {
        return automation::handle_route(request, show, method, path, &body);
    }
    match (method, path) {
        (Method::Get, "/health") => respond(
            request,
            200,
            json!({
                "service":"presenter-runtime","protocol_version":PROTOCOL_VERSION,
                "instance_id":show.instance_id,"pid":std::process::id(),
                "revision":show.snapshot().revision,"media_transport":"mmap-planar-double-buffer-v2",
                "media_bin_playback":true,"media_channel_routing":true,
                "media_retrigger":true,"stage_screen_preview":true,"vector_shapes":true,
                "version":env!("CARGO_PKG_VERSION")
            }),
        ),
        (Method::Get, "/state") => {
            respond(request, 200, serde_json::to_value(show.snapshot()).unwrap())
        }
        (Method::Put, "/windowed-outputs") => {
            let data = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
            if let Some(source) = data["source"].as_str() {
                match show.open_mirror(source) {
                    Ok(id) => respond(request, 201, json!({"id":id,"source":source})),
                    Err(e) => respond(request, 422, json!({"error":e.to_string()})),
                }
            } else if let Some(id) = data["close"].as_str() {
                if show.close_mirror(id) {
                    respond(request, 200, json!({"closed":id}));
                } else {
                    respond(request, 404, json!({"error":"Unknown window"}));
                }
            } else {
                respond(request, 400, json!({"error":"Provide source or close"}));
            }
        }
        (Method::Get, "/media/prepared") => {
            let id = show
                .prepared_video
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            respond(request, 200, json!({"media_id":id}))
        }
        (Method::Get, "/displays") => {
            let status = show
                .displays
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            respond(request, 200, json!(status))
        }
        (Method::Get, "/preview/frame" | "/preview/announcements") => {
            if let Some(wanted) = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("X-Ekkya-Instance"))
                && wanted.value.as_str() != show.instance_id
            {
                return respond(
                    request,
                    409,
                    json!({"error":"This show belongs to a different workspace"}),
                );
            }
            let announcements = path == "/preview/announcements";
            let show = show.clone();
            // Native operators request a small uncompressed image. Legacy clients
            // receive PNG. Processing stays outside the command listener.
            thread::spawn(move || respond_preview(request, &show, announcements));
        }
        (Method::Get, "/workspace") => respond(
            request,
            200,
            serde_json::to_value(
                show.inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .workspace
                    .as_ref(),
            )
            .unwrap(),
        ),
        (Method::Put, "/workspace") => match serde_json::from_slice::<Workspace>(&body) {
            Ok(workspace) => match show.set_workspace(workspace) {
                Ok(()) => respond(request, 204, Value::Null),
                Err(e) => respond(request, 400, json!({"error":e.to_string()})),
            },
            Err(error) => respond(request, 400, json!({"error":error.to_string()})),
        },
        (Method::Post, "/command") => match serde_json::from_slice::<RuntimeRequest>(&body) {
            Ok(command) => {
                let reply = show.apply_request(command);
                respond(
                    request,
                    if reply.accepted { 200 } else { 400 },
                    serde_json::to_value(reply).unwrap(),
                );
            }
            Err(error) => respond(
                request,
                400,
                json!({"error":format!("Invalid runtime request: {error}")}),
            ),
        },
        (Method::Post, "/shutdown") => {
            let _ = writeln!(std::io::stderr(), "Shutdown requested by a local client");
            show.shutdown.store(true, Ordering::Relaxed);
            respond(request, 204, Value::Null);
        }
        (Method::Get, "/version") => respond(
            request,
            200,
            json!({"name":"Presenter","platform":if cfg!(target_os="macos") {"mac"} else if cfg!(windows) {"win"} else {"unknown"},"os_version":std::env::consts::OS,"host_description":concat!("Presenter ",env!("CARGO_PKG_VERSION")),"api_version":"v1"}),
        ),
        (Method::Get, "/v1/status/slide") => {
            let live = show.snapshot();
            respond(
                request,
                200,
                json!({"current":live.current.as_ref().map(slide_info),"next":live.next.as_ref().map(slide_info)}),
            );
        }
        (Method::Get, "/v1/status/layers") => {
            let live = show.snapshot();
            let visible = |layer| live.layers.get(&layer).copied().unwrap_or(true);
            respond(
                request,
                200,
                json!({"slide":live.current.is_some()&&visible(Layer::Slide),"media":live.media.is_some()&&visible(Layer::Media),"messages":!live.message.is_empty()&&visible(Layer::Messages),"announcements":live.overlays.get(&Layer::Announcements).is_some_and(|s|!s.is_empty())&&visible(Layer::Announcements),"props":live.overlays.get(&Layer::Props).is_some_and(|s|!s.is_empty())&&visible(Layer::Props),"video_input":false,"audio":live.audio.as_ref().is_some_and(|m|!m.muted)||live.media.as_ref().is_some_and(|m|!m.muted&&m.kind!=MediaKind::Image)}),
            );
        }
        (Method::Get, "/v1/status/screens") => {
            let live = show.snapshot();
            respond(request,200,Value::Array(live.outputs.iter().enumerate().map(|(i,o)|json!({"id":identifier(&o.id,&o.name,i),"size":{"width":o.width,"height":o.height},"screen_type":o.role})).collect()));
        }
        (Method::Get, "/v1/status/audience_screens" | "/v1/status/stage_screens") => {
            let role = if path.contains("audience") {
                ScreenRole::Audience
            } else {
                ScreenRole::Stage
            };
            respond(
                request,
                200,
                json!(
                    show.snapshot()
                        .outputs
                        .iter()
                        .any(|o| o.role == role && o.enabled)
                ),
            );
        }
        (Method::Put, "/v1/status/audience_screens" | "/v1/status/stage_screens") => {
            let Ok(enabled) = serde_json::from_slice::<bool>(&body) else {
                return respond(request, 400, json!({"error":"Expected a JSON boolean"}));
            };
            let role = if path.contains("audience") {
                ScreenRole::Audience
            } else {
                ScreenRole::Stage
            };
            let mut outputs = show.snapshot().outputs;
            if !outputs.iter().any(|o| o.role == role) {
                return respond(
                    request,
                    409,
                    json!({"error":"Configure this output before enabling it"}),
                );
            }
            for output in &mut outputs {
                if output.role == role {
                    output.enabled = enabled;
                }
            }
            respond_command(request, show.apply(Command::SetOutputs { outputs }));
        }
        (Method::Get, "/v1/stage/message") => {
            respond(request, 200, json!(show.snapshot().stage_message))
        }
        (Method::Put, "/v1/stage/message") => match serde_json::from_slice::<String>(&body) {
            Ok(text) => respond_command(request, show.apply(Command::SetStageMessage { text })),
            Err(_) => respond(request, 400, json!({"error":"Expected a JSON string"})),
        },
        (Method::Delete, "/v1/stage/message") => respond_command(
            request,
            show.apply(Command::SetStageMessage {
                text: String::new(),
            }),
        ),
        (Method::Get, "/v1/playlists") => {
            let state = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            respond(
                request,
                200,
                Value::Array(
                    state
                        .workspace
                        .playlists
                        .iter()
                        .enumerate()
                        .map(|(i, p)| json!({"id":identifier(&p.id,&p.name,i),"type":"playlist"}))
                        .collect(),
                ),
            );
        }
        (Method::Get, _) if path.starts_with("/v1/clear/layer/") => {
            let layer = match path.trim_start_matches("/v1/clear/layer/") {
                "slide" => Layer::Slide,
                "media" => Layer::Media,
                "audio" => return respond_command(request, show.apply(Command::ClearAudio)),
                "messages" => Layer::Messages,
                "announcements" => Layer::Announcements,
                "props" => Layer::Props,
                _ => {
                    return respond(
                        request,
                        501,
                        json!({"error":"This clear layer is not implemented"}),
                    );
                }
            };
            respond_command(request, show.apply(Command::Clear { layer: Some(layer) }));
        }
        (Method::Get, _) if path.starts_with("/v1/presentation/") => {
            presentation_api::handle(request, show, &url)
        }
        (Method::Get, _) if path.starts_with("/v1/playlist/") => {
            playlist_route(request, show, path)
        }
        (_, _) if path.starts_with("/v1/") => respond(
            request,
            501,
            json!({"error":"This endpoint is not implemented"}),
        ),
        _ => respond(request, 404, json!({"error":"Unknown route"})),
    }
}

fn respond_preview(request: Request, show: &SharedShow, announcements: bool) {
    use image::ImageEncoder;
    let slot = if announcements {
        &show.announcement_frame
    } else {
        &show.latest_frame
    };
    let cache = if announcements {
        &show.announcement_preview
    } else {
        &show.preview
    };
    let frame = slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(PublishedFrame {
        pixels: frame,
        presentation,
    }) = frame
    else {
        return respond(request, 404, json!({"error":"No media frame is available"}));
    };
    let Ok(mut cache) = cache.try_lock() else {
        return respond(
            request,
            503,
            json!({"error":"Preview encoding is busy; retry later"}),
        );
    };
    if cache
        .as_ref()
        .is_none_or(|cached| !cached.frame.ptr_eq(&Arc::downgrade(&frame)))
    {
        let scale = (640. / frame.width as f64)
            .min(360. / frame.height as f64)
            .min(1.);
        let width = (frame.width as f64 * scale).max(1.) as u32;
        let height = (frame.height as f64 * scale).max(1.) as u32;
        let image = frame.preview(width, height);
        *cache = Some(CachedPreview {
            tag: format!("\"{}\"", new_id()),
            frame: Arc::downgrade(&frame),
            png: None,
            preview: image,
            size: [width, height],
        });
    }
    let cached = cache.as_mut().unwrap();
    let etag = Header::from_bytes("ETag", cached.tag.as_bytes()).unwrap();
    if request
        .headers()
        .iter()
        .any(|h| h.field.equiv("If-None-Match") && h.value.as_str() == cached.tag)
    {
        drop(cache);
        let _ = request.respond(Response::empty(304).with_header(etag));
        return;
    }
    let raw = request
        .headers()
        .iter()
        .any(|h| h.field.equiv("Accept") && h.value.as_str() == "application/x-ekkya-rgba");
    let [width, height] = cached.size;
    let (body, kind) = if raw {
        (cached.preview.clone(), "application/x-ekkya-rgba")
    } else {
        if cached.png.is_none() {
            let mut png = Vec::new();
            if let Err(error) = image::codecs::png::PngEncoder::new(&mut png).write_image(
                &cached.preview,
                width,
                height,
                image::ExtendedColorType::Rgba8,
            ) {
                return respond(request, 500, json!({"error":error.to_string()}));
            }
            cached.png = Some(png);
        }
        (cached.png.clone().unwrap(), "image/png")
    };
    drop(cache);
    let response = Response::from_data(body)
        .with_chunked_threshold(4 * 1024 * 1024 + 1)
        .with_header(etag)
        .with_header(Header::from_bytes("Vary", "Accept").unwrap())
        .with_header(Header::from_bytes("X-Ekkya-Process", std::process::id().to_string()).unwrap())
        .with_header(Header::from_bytes("Content-Type", kind).unwrap())
        .with_header(Header::from_bytes("X-Frame-Width", width.to_string()).unwrap())
        .with_header(Header::from_bytes("X-Frame-Height", height.to_string()).unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
        .with_header(Header::from_bytes("X-Frame-Sequence", frame.sequence.to_string()).unwrap())
        .with_header(Header::from_bytes("X-Frame-Stream", frame.stream_id.to_string()).unwrap())
        .with_header(
            Header::from_bytes(
                "X-Frame-Presentation",
                serde_json::to_vec(&presentation).unwrap(),
            )
            .unwrap(),
        )
        .with_header(
            Header::from_bytes("X-Frame-Timestamp-Ns", frame.timestamp_ns.to_string()).unwrap(),
        );
    respond_buffered(request, response);
}

fn slide_info(slide: &Slide) -> Value {
    json!({"uuid":slide.id,"text":slide.plain_text(),"notes":slide.notes})
}
fn identifier(id: &str, name: &str, index: usize) -> Value {
    json!({"uuid":id,"name":name,"index":index})
}

fn playlist_route(request: Request, show: &SharedShow, path: &str) {
    let parts: Vec<_> = path
        .trim_start_matches("/v1/playlist/")
        .split('/')
        .collect();
    let decoded = match percent_encoding::percent_decode_str(parts[0]).decode_utf8() {
        Ok(id) => id,
        Err(_) => {
            return respond(
                request,
                400,
                json!({"error":"Playlist identifier is not valid UTF-8"}),
            );
        }
    };
    let playlist_id: &str = decoded.as_ref();
    let state = show.inner.lock().unwrap_or_else(|e| e.into_inner());
    let found = state
        .workspace
        .playlists
        .iter()
        .enumerate()
        .find(|(_, p)| p.id == playlist_id)
        .or_else(|| {
            state
                .workspace
                .playlists
                .iter()
                .enumerate()
                .find(|(_, p)| p.name == playlist_id)
        })
        .or_else(|| {
            playlist_id
                .parse::<usize>()
                .ok()
                .and_then(|i| state.workspace.playlists.get(i).map(|p| (i, p)))
        });
    let Some((index, playlist)) = found else {
        return respond(request, 404, json!({"error":"Playlist not found"}));
    };
    let presentations: Vec<_> = playlist
        .presentation_ids
        .iter()
        .filter_map(|id| state.workspace.presentations.iter().find(|p| &p.id == id))
        .cloned()
        .collect();
    if parts.len() == 1 {
        return respond(
            request,
            200,
            json!({"id":identifier(&playlist.id,&playlist.name,index),"items":presentations.iter().enumerate().map(|(i,p)|json!({"id":identifier(&p.id,&p.name,i),"type":"presentation","is_hidden":false,"is_pco":false,"target_uuid":p.id,"presentation_info":{"presentation_uuid":p.id,"arrangement_name":""}})).collect::<Vec<_>>()}),
        );
    }
    drop(state);
    if parts.last() == Some(&"trigger") && matches!(parts.len(), 2 | 3) {
        let item = if parts.get(1) == Some(&"trigger") {
            0
        } else {
            match parts.get(1).and_then(|n| n.parse::<usize>().ok()) {
                Some(i) => i,
                None => {
                    return respond(request, 400, json!({"error":"Invalid playlist item index"}));
                }
            }
        };
        let Some(p) = presentations.get(item) else {
            return respond(request, 404, json!({"error":"Playlist item not found"}));
        };
        return trigger(request, show, p, 0);
    }
    respond(
        request,
        501,
        json!({"error":"This playlist operation is not implemented"}),
    );
}

fn trigger(request: Request, show: &SharedShow, presentation: &Presentation, index: usize) {
    let slides = presentation_api::slides(presentation);
    let Some(slide) = slides.get(index) else {
        return respond(request, 404, json!({"error":"Slide index out of range"}));
    };
    respond_command(
        request,
        show.apply(presentation.cue(slide, slides.get(index + 1).copied())),
    );
}
fn respond_command(request: Request, reply: RuntimeReply) {
    if reply.accepted {
        respond(request, 204, Value::Null)
    } else {
        respond(request, 400, json!({"error":reply.error}))
    }
}
fn respond(request: Request, status: u16, value: Value) {
    let data = if status == 204 {
        Vec::new()
    } else {
        serde_json::to_vec(&value)
            .unwrap_or_else(|_| b"{\"error\":\"Serialization failed\"}".to_vec())
    };
    let response = Response::from_data(data)
        .with_status_code(StatusCode(status))
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
        .with_header(Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap());
    respond_buffered(request, response);
}

/// tiny_http uses a 1 KiB socket buffer. A small header written separately
/// from a medium-size reply can wait for a delayed TCP ACK on loopback. Let
/// tiny_http generate and validate HTTP as usual, coalescing the first 32 KiB.
/// Memory is bounded independent of the size of the document or video.
fn respond_buffered(request: Request, response: Response<std::io::Cursor<Vec<u8>>>) {
    let version = request.http_version().clone();
    let headers = request.headers().to_vec();
    let head = request.method() == &Method::Head;
    let mut writer = std::io::BufWriter::with_capacity(32 * 1024, request.into_writer());
    if response
        .raw_print(&mut writer, version, &headers, head, None)
        .is_ok()
    {
        let _ = writer.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_marker_transport_sample_checks_selection_duration_and_trim() {
        use presenter_media::transport::TransportStatus;
        let mut asset = MediaAsset {
            markers: vec![PlaybackMarker {
                id: "mark".into(),
                name: "Verse".into(),
                color: [255; 4],
                source_ms: 6000,
                actions: Vec::new(),
            }],
            presentation: MediaPresentation {
                in_ms: 2000,
                out_ms: Some(10000),
                rate_percent: 50,
                ..Default::default()
            },
            id: "clip".into(),
            name: "Clip".into(),
            path: "synthetic".into(),
            kind: MediaKind::Audio,
            looping: false,
            muted: true,
        };
        let mut status = TransportStatus {
            available: true,
            media_id: Some(asset.id.clone()),
            position_seconds: 4.5,
            ..Default::default()
        };
        assert_eq!(
            stage_transport_sample(&asset, &status),
            Some((
                None,
                Some(StageMediaPosition {
                    source_ms: 4250,
                    end_ms: None
                })
            ))
        );
        status.duration_seconds = Some(16.);
        assert_eq!(
            stage_transport_sample(&asset, &status),
            Some((
                Some(12),
                Some(StageMediaPosition {
                    source_ms: 4250,
                    end_ms: Some(10000)
                })
            ))
        );
        status.ended = true;
        assert_eq!(
            stage_transport_sample(&asset, &status),
            Some((
                Some(0),
                Some(StageMediaPosition {
                    source_ms: 10000,
                    end_ms: Some(10000)
                })
            ))
        );
        asset.markers.clear();
        assert_eq!(
            stage_transport_sample(&asset, &status),
            Some((Some(0), None))
        );
        status.media_id = Some("other".into());
        assert_eq!(stage_transport_sample(&asset, &status), None);
    }

    #[test]
    fn workspace_fonts_are_restored_and_dropped_on_switch() {
        let root = tempfile::tempdir().unwrap();
        let state_dir = root.path().join("show-state");
        let store = presenter_store::Store::open(root.path()).unwrap();
        let id = new_id();
        let bytes = include_bytes!("../../presenter-render/assets/DejaVuSans.ttf");
        store.save_native(&id, bytes).unwrap();
        let mut workspace = Workspace::default();
        workspace.native_sources.push(NativeSource {
            id,
            name: "Default.ttf".into(),
            kind: "font".into(),
        });
        let first = SharedShow::new(Some(state_dir.clone())).unwrap();
        first.set_workspace(workspace.clone()).unwrap();
        let fonts = first.inner.lock().unwrap().fonts.clone();
        assert_eq!(fonts[0].as_slice(), bytes);
        first.set_workspace(workspace).unwrap();
        assert!(Arc::ptr_eq(&fonts, &first.inner.lock().unwrap().fonts));
        drop(first);
        let second = SharedShow::new(Some(state_dir)).unwrap();
        assert_eq!(second.inner.lock().unwrap().fonts[0].as_slice(), bytes);
        second.set_workspace(Workspace::default()).unwrap();
        assert!(second.inner.lock().unwrap().fonts.is_empty());
    }

    #[test]
    fn invalid_protocol_and_duplicate_delivery_do_not_mutate_show() {
        let show = SharedShow::new(None).unwrap();
        let mut request = RuntimeRequest {
            protocol_version: 1, // Previous build must not silently ignore text metadata.
            request_id: "r".into(),
            command: Command::SetMessage {
                text: "hello".into(),
            },
        };
        assert!(!show.apply_request(request.clone()).accepted);
        assert_eq!(show.snapshot().revision, 0);
        request.protocol_version = PROTOCOL_VERSION;
        assert!(show.apply_request(request.clone()).accepted);
        assert!(show.apply_request(request.clone()).accepted);
        assert_eq!(show.snapshot().revision, 1);
        request.command = Command::SetMessage {
            text: "different".into(),
        };
        assert!(!show.apply_request(request).accepted);
        assert_eq!(show.snapshot().message, "hello");
    }
    #[test]
    fn invalid_state_and_automation_are_preserved_but_do_not_block_a_clean_show() {
        let directory = tempfile::tempdir().unwrap();
        for file in ["show-state.json", "automation.json"] {
            fs::write(directory.path().join(file), b"{truncated").unwrap();
        }
        let show = SharedShow::new(Some(directory.path().into())).unwrap();
        assert!(show.snapshot().outputs.is_empty());
        assert!(show.snapshot().last_error.unwrap().contains("preserved"));
        assert_eq!(
            fs::read_dir(directory.path())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.file_name().to_string_lossy().contains(".invalid-")
                    && fs::read(e.path()).unwrap() == b"{truncated")
                .count(),
            2
        );
        assert!(
            show.apply(Command::SetMessage {
                text: "recovered".into()
            })
            .accepted
        );
        assert_eq!(
            SharedShow::new(Some(directory.path().into()))
                .unwrap()
                .snapshot()
                .message,
            "recovered"
        );
    }
    #[test]
    fn newer_saves_are_left_untouched_and_failed_catalog_writes_are_atomic() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("show-state.json");
        let bytes = serde_json::to_vec(&json!([{},{"version":DOCUMENT_VERSION+1}])).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(SharedShow::new(Some(directory.path().into())).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_file(&path).unwrap();
        let show = SharedShow::new(Some(directory.path().into())).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(show.set_workspace(Workspace::demo()).is_err());
        assert!(
            show.inner
                .lock()
                .unwrap()
                .workspace
                .presentations
                .is_empty()
        );
        assert!(
            show.apply(Command::SetMessage {
                text: "still live".into()
            })
            .accepted
        );
        assert_eq!(show.snapshot().message, "still live");
        assert!(show.snapshot().last_error.is_some());
    }
    #[test]
    fn countdown_stops_exactly_at_zero_and_can_be_deleted() {
        let show = SharedShow::new(None).unwrap();
        assert!(
            show.apply(Command::SetTimer {
                timer: ShowTimer {
                    timing: Default::default(),
                    local_minute: None,
                    id: "t".into(),
                    name: "T".into(),
                    duration_seconds: 1.,
                    remaining_seconds: 0.1,
                    running: true
                }
            })
            .accepted
        );
        show.inner.lock().unwrap().clock = Instant::now() - Duration::from_secs(1);
        let timer = &show.snapshot().timers[0];
        assert_eq!(timer.remaining_seconds, 0.);
        assert!(!timer.running);
        assert!(show.apply(Command::RemoveTimer { id: "t".into() }).accepted);
        assert!(show.snapshot().timers.is_empty());
    }
    #[test]
    fn timer_expiration_survives_recovery_and_pauses_the_other_timer() {
        let dir = tempfile::tempdir().unwrap();
        let show = SharedShow::new(Some(dir.path().to_owned())).unwrap();
        let mut one = ShowTimer::countdown("First", 1.);
        one.running = true;
        let mut two = ShowTimer::countdown("Other", 900.);
        two.running = true;
        assert!(
            show.apply_batch(vec![
                Command::SetTimer { timer: one },
                Command::SetTimer { timer: two }
            ])
            .accepted
        );
        let previous = show.snapshot().revision;
        show.inner.lock().unwrap().clock = Instant::now() - Duration::from_secs(2);
        let live = show.snapshot();
        assert!(live.revision > previous && live.timers[0].finished());
        show.checkpoint_timers(false);
        let stored = SharedShow::new(Some(dir.path().to_owned()))
            .unwrap()
            .snapshot();
        assert!(stored.timers[0].finished() && stored.timers[0].remaining_seconds == 0.);
        assert!(!stored.timers[1].running && stored.timers[1].remaining_seconds < 899.);
    }
    #[test]
    fn running_edit_does_not_rewind_and_late_stop_is_atomic() {
        let show = SharedShow::new(None).unwrap();
        let mut timer = ShowTimer::countdown("Test", 100.);
        assert!(show.apply(timer.command(TimerAction::Start)).accepted);
        show.inner.lock().unwrap().clock = Instant::now() - Duration::from_secs(15);
        timer.duration_seconds = 25.;
        assert!(show.apply(timer.command(TimerAction::Configure)).accepted);
        assert!(show.apply(timer.command(TimerAction::Pause)).accepted);
        let stopped = show.snapshot().timers.remove(0);
        assert!(!stopped.running && (84.0..=85.0).contains(&stopped.remaining_seconds));
        assert_eq!(stopped.duration_seconds, 25.);
        assert!(show.apply(timer.command(TimerAction::Reset)).accepted);
        assert_eq!(show.snapshot().timers[0].remaining_seconds, 25.);
    }
    #[test]
    fn restore_last_slide_and_pauses_timer() {
        let directory = tempfile::tempdir().unwrap();
        let show = SharedShow::new(Some(directory.path().into())).unwrap();
        show.apply(Command::Take {
            presentation_name: "Example".into(),
            slide: Slide::text("one", "Stable frame", "Verse"),
            next: None,
        });
        show.apply(Command::SetTimer {
            timer: ShowTimer {
                timing: Default::default(),
                local_minute: None,
                id: "t".into(),
                name: "Timer".into(),
                duration_seconds: 60.0,
                remaining_seconds: 42.0,
                running: true,
            },
        });
        drop(show);
        let restored = SharedShow::new(Some(directory.path().into()))
            .unwrap()
            .snapshot();
        assert_eq!(restored.current.unwrap().plain_text(), "Stable frame");
        assert!(!restored.timers[0].running);
    }
    #[test]
    fn operator_disconnect_and_bad_request_preserve_show() {
        let show = SharedShow::new(None).unwrap();
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let request = RuntimeRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: "take".into(),
            command: Command::Take {
                presentation_name: "Service".into(),
                slide: Slide::text("one", "Still live", "Verse"),
                next: None,
            },
        };
        crate::test_client()
            .post(format!("{url}/command"))
            .send_json(&request)
            .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let live: LiveState = crate::test_client()
            .get(format!("{url}/state"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(live.current.unwrap().plain_text(), "Still live");
        assert!(
            crate::test_client()
                .post(format!("{url}/command"))
                .send("bad-json")
                .is_err()
        );
        assert_eq!(show.snapshot().revision, 1);
        let status: Value = crate::test_client()
            .get(format!("{url}/v1/status/slide"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(status["current"]["text"], "Still live");
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }
    #[test]
    fn transient_windows_do_not_change_or_survive_the_live_output_configuration() {
        let store = tempfile::tempdir().unwrap();
        let show = SharedShow::new(Some(store.path().into())).unwrap();
        let a = OutputConfig::placeholder("Screen", ScreenRole::Audience);
        let b = OutputConfig::placeholder("Stage", ScreenRole::Stage);
        let originals = vec![a.clone(), b.clone()];
        assert!(
            show.apply(Command::SetOutputs {
                outputs: originals.clone()
            })
            .accepted
        );
        let revision = show.snapshot().revision;
        let w1 = show.open_mirror(&a.id).unwrap();
        let w2 = show.open_mirror(&b.id).unwrap();
        assert_ne!(w1, w2);
        assert_eq!(show.display_snapshot().outputs.len(), 4);
        assert!(
            show.display_snapshot()
                .outputs
                .iter()
                .any(|o| o.id == w2 && o.role == ScreenRole::Stage && o.enabled)
        );
        assert!(!show.close_mirror(&a.id));
        show.close_output(&w1);
        assert!(show.mirror_source(&w1).is_none());
        assert_eq!(show.mirror_source(&w2), Some(b.id));
        assert_eq!(show.snapshot().outputs, originals);
        assert_eq!(show.snapshot().revision, revision);
        assert_eq!(
            SharedShow::new(Some(store.path().into()))
                .unwrap()
                .display_snapshot()
                .outputs,
            originals
        );
        assert!(show.open_mirror("missing").is_err());
    }
    #[test]
    fn unimplemented_adapter_is_rejected() {
        let show = SharedShow::new(None).unwrap();
        let mut output = OutputConfig::placeholder("NDI", ScreenRole::Audience);
        output.enabled = true;
        output.target = OutputTarget::Ndi;
        assert!(
            !show
                .apply(Command::SetOutputs {
                    outputs: vec![output]
                })
                .accepted
        );
        assert!(show.snapshot().outputs.is_empty());
    }
    #[test]
    fn preview_is_bounded_and_browser_origins_cannot_control_show() {
        let show = SharedShow::new(None).unwrap();
        let presentation = MediaPresentation {
            scale: MediaScale::Fill,
            flip_x: true,
            ..Default::default()
        };
        *show.latest_frame.lock().unwrap() = Some(PublishedFrame::new(
            presenter_media::Frame {
                stream_id: presenter_media::Frame::new_stream_id(),
                sequence: 17,
                width: 1280,
                height: 720,
                timestamp_ns: 9000,
                format: Default::default(),
                data: vec![255; 1280 * 720 * 4],
            },
            presentation,
        ));
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let mut response = crate::test_client()
            .get(format!("{url}/preview/frame"))
            .call()
            .unwrap();
        assert_eq!(response.headers().get("x-frame-sequence").unwrap(), "17");
        assert_eq!(
            serde_json::from_slice::<MediaPresentation>(
                response.headers()["x-frame-presentation"].as_bytes()
            )
            .unwrap(),
            presentation
        );
        assert!(
            response.headers()["x-frame-stream"]
                .to_str()
                .unwrap()
                .parse::<u64>()
                .unwrap()
                > 0
        );
        let png = response.body_mut().read_to_vec().unwrap();
        let image = image::load_from_memory(&png).unwrap();
        assert_eq!((image.width(), image.height()), (640, 360));
        let mut response = crate::test_client()
            .get(format!("{url}/preview/frame"))
            .header("Accept", "application/x-ekkya-rgba")
            .call()
            .unwrap();
        assert_eq!(response.headers()["x-frame-width"], "640");
        assert_eq!(response.headers()["x-frame-height"], "360");
        let tag = response.headers()["etag"].to_str().unwrap().to_owned();
        assert_eq!(
            response.body_mut().read_to_vec().unwrap(),
            image.to_rgba8().into_raw()
        );
        let unchanged = crate::test_client()
            .get(format!("{url}/preview/frame"))
            .header("Accept", "application/x-ekkya-rgba")
            .header("If-None-Match", &tag)
            .call()
            .unwrap();
        assert_eq!(unchanged.status(), 304);
        let result = crate::test_client()
            .post(format!("{url}/shutdown"))
            .header("Origin", "https://example.com")
            .send_empty();
        assert!(matches!(result, Err(ureq::Error::StatusCode(403))));
        assert!(!show.shutdown.load(Ordering::Relaxed));
        let unsupported = crate::test_client()
            .get(format!("{url}/v1/not_implemented"))
            .call();
        assert!(matches!(unsupported, Err(ureq::Error::StatusCode(501))));
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }
    #[test]
    fn api_resolves_encoded_playlist_names_and_rejects_extra_trigger_segments() {
        let show = SharedShow::new(None).unwrap();
        let mut workspace = Workspace::demo();
        workspace.playlists[0].name = "Воскресенье / зал".into();
        let id = workspace.playlists[0].id.clone();
        let name = percent_encoding::utf8_percent_encode(
            &workspace.playlists[0].name,
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string();
        show.set_workspace(workspace).unwrap();
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let playlist: Value = crate::test_client()
            .get(format!("{url}/v1/playlist/{name}"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(playlist["id"]["uuid"], id);
        let unsupported = crate::test_client()
            .get(format!("{url}/v1/playlist/{id}/0/unexpected/trigger"))
            .call();
        assert!(matches!(unsupported, Err(ureq::Error::StatusCode(501))));
        assert_eq!(show.snapshot().revision, 0);
        crate::test_client()
            .get(format!("{url}/v1/playlist/{id}/0/trigger"))
            .call()
            .unwrap();
        crate::test_client()
            .get(format!("{url}/v1/presentation/active/1/trigger"))
            .call()
            .unwrap();
        assert_eq!(show.snapshot().current.unwrap().name, "Together");
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }
}

#[cfg(test)]
mod stage_tests {
    use super::*;
    #[test]
    fn stage_configuration_survives_disconnect_restart_and_rejected_update() {
        let directory = tempfile::tempdir().unwrap();
        let show = SharedShow::new(Some(directory.path().into())).unwrap();
        let slide = Slide::text("Stage", "placeholder", "");
        let layout = StageLayout {
            id: "stage-layout".into(),
            name: "Speaker".into(),
            bindings: vec![StageBinding {
                object_id: slide.objects[0].id.clone(),
                source: StageSource::StageMessage,
            }],
            slide,
        };
        let assignments = [("stage-screen".into(), layout.id.clone())]
            .into_iter()
            .collect();
        assert!(
            show.apply(Command::SetStageLayouts {
                layouts: vec![layout.clone()],
                assignments
            })
            .accepted
        );
        assert!(
            show.apply(Command::SetStageMessage {
                text: "Keep speaking".into()
            })
            .accepted
        );
        let mut bad = layout.clone();
        bad.bindings[0].object_id = "missing".into();
        assert!(
            !show
                .apply(Command::SetStageLayouts {
                    layouts: vec![bad],
                    assignments: Default::default()
                })
                .accepted
        );
        assert_eq!(show.snapshot().stage_layouts, vec![layout.clone()]);
        drop(show);
        let restored = SharedShow::new(Some(directory.path().into()))
            .unwrap()
            .snapshot();
        assert_eq!(restored.stage_layouts, vec![layout]);
        assert_eq!(restored.stage_assignments["stage-screen"], "stage-layout");
        let resolved = resolve_stage(&restored.stage_layouts[0], &restored, StageClock::default());
        assert_eq!(resolved.slide.plain_text(), "Keep speaking");
    }
}
