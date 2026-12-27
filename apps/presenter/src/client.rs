use presenter_core::*;
use presenter_media::transport::{Channel, TransportStatus};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(crate) struct PreviewFrame {
    pub image: Arc<image::RgbaImage>,
    pub presentation: MediaPresentation,
    pub stream: u64,
    pub owner: u32,
}

#[derive(Default, Clone)]
pub struct Connection {
    pub state: LiveState,
    pub connected: bool,
    pub pid: Option<u32>,
    pub displays: DisplayStatus,
    pub capture: presenter_media::capture::CaptureStatus,
    pub workspace_error: Option<String>,
    pub last_failure: Option<(Instant, String)>,
    pub error: Option<String>,
    pub command_error: Option<String>,
    pub preview: Option<PreviewFrame>,
    pub media_transport: TransportStatus,
    pub announcement_preview: Option<PreviewFrame>,
    pub announcement_transport: TransportStatus,
    pub audio_transport: TransportStatus,
    pub automation: serde_json::Value,
    pub automation_status: serde_json::Value,
    pub catalog_busy: bool,
    pub automation_ready: bool,
}
impl Connection {
    pub fn transport(&self, channel: Channel) -> &TransportStatus {
        match channel {
            Channel::Background => &self.media_transport,
            Channel::Announcements => &self.announcement_transport,
            Channel::Audio => &self.audio_transport,
        }
    }
    pub fn asset(&self, channel: Channel) -> Option<&MediaAsset> {
        match channel {
            Channel::Background => self.state.media.as_ref(),
            Channel::Announcements => self.state.announcement_media.as_ref(),
            Channel::Audio => self.state.audio.as_ref(),
        }
    }
    pub fn can_control_automation(&self) -> bool {
        self.connected && self.automation_ready && !self.catalog_busy
    }
    pub fn can_edit_automation(&self) -> bool {
        self.can_control_automation()
            && self.automation_status["engine"]["running"] != true
            && self.automation_status["engine"]["paused"] != true
    }
}
pub enum Outgoing {
    Reconnect,
    Command(Box<Command>),
    Workspace(Box<Workspace>),
    PutJson {
        path: String,
        value: serde_json::Value,
    },
    Post {
        path: String,
    },
}
struct Queued {
    pid: Option<u32>,
    action: Outgoing,
}
pub struct RuntimeClient {
    pub connection: Arc<Mutex<Connection>>,
    tx: mpsc::SyncSender<Queued>,
}
impl RuntimeClient {
    pub fn start(port: u16, instance_id: String, ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Queued>(64);
        let connection = Arc::new(Mutex::new(Connection::default()));
        if port == 0 {
            // Offline editors and headless UI tests have no network peer.
            return Self { connection, tx };
        }
        let shared = connection.clone();
        for channel in [Channel::Background, Channel::Announcements] {
            start_preview_reader(
                port,
                instance_id.clone(),
                ctx.clone(),
                Arc::downgrade(&connection),
                channel,
            );
        }
        std::thread::spawn(move || {
            let base = format!("http://127.0.0.1:{port}");
            let make_agent = || -> ureq::Agent {
                ureq::Agent::config_builder()
                    .proxy(None)
                    .timeout_global(Some(Duration::from_millis(800)))
                    .http_status_as_error(false)
                    .build()
                    .into()
            };
            let mut agent = make_agent();
            let mut last_poll = Instant::now() - Duration::from_secs(1);
            let mut peer = None;
            let mut peer_error = None;
            let mut next_handshake = Instant::now();
            let mut last_displays = Instant::now() - Duration::from_secs(1);
            let mut last_automation = Instant::now() - Duration::from_secs(2);
            loop {
                if peer.is_none() && Instant::now() >= next_handshake {
                    match check_peer(&agent, &base, &instance_id) {
                        Ok(pid) => {
                            peer = Some(pid);
                            peer_error = None;
                            last_poll = Instant::now() - Duration::from_secs(1);
                        }
                        Err(error) => {
                            peer_error = Some(error);
                            next_handshake = Instant::now() + Duration::from_millis(250);
                        }
                    }
                }
                match rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(Queued {
                        pid,
                        action: outgoing,
                    }) => {
                        if matches!(outgoing, Outgoing::Reconnect) {
                            // Drop stale keep-alive sockets and retry the identity
                            // handshake now. Never forward or replay a cue here.
                            agent = make_agent();
                            peer = None;
                            peer_error = None;
                            next_handshake = Instant::now();
                            continue;
                        }
                        let workspace_request = matches!(&outgoing, Outgoing::Workspace(_));
                        let automation_request = matches!(&outgoing,
                            Outgoing::PutJson { path, .. } | Outgoing::Post { path }
                                if path.starts_with("/automation"));
                        let result: Result<(), String> = (|| {
                            if peer.is_none() || peer != pid {
                                return Err(
                                    "The show process for this workspace is not connected".into()
                                );
                            }
                            let (current, capabilities) =
                                peer_capabilities(&agent, &base, &instance_id)?;
                            if Some(current) != pid {
                                peer = None;
                                return Err(
                                    "The show restarted before the command was delivered".into()
                                );
                            }
                            match outgoing {
                                Outgoing::Reconnect => unreachable!(),
                                Outgoing::Command(command) => {
                                    let request = RuntimeRequest {
                                        protocol_version: PROTOCOL_VERSION,
                                        request_id: new_id(),
                                        command: command_for_peer(*command, capabilities)?,
                                    };
                                    let reply: RuntimeReply = agent
                                        .post(format!("{base}/command"))
                                        .send_json(&request)
                                        .map_err(|e| e.to_string())?
                                        .body_mut()
                                        .read_json()
                                        .map_err(|e| e.to_string())?;
                                    if !reply.accepted {
                                        return Err(reply
                                            .error
                                            .unwrap_or_else(|| "Command rejected".into()));
                                    }
                                    shared.lock().unwrap().state = reply.state;
                                }
                                Outgoing::Workspace(ws) => {
                                    capabilities.check_workspace(&ws)?;
                                    let reply = agent
                                        .put(format!("{base}/workspace"))
                                        .send_json(&ws)
                                        .map_err(|e| e.to_string())?;
                                    successful(reply)?;
                                }
                                Outgoing::PutJson { path, value } => {
                                    let reply = agent
                                        .put(format!("{base}{path}"))
                                        .send_json(value)
                                        .map_err(|e| e.to_string())?;
                                    successful(reply)?;
                                    last_automation = Instant::now() - Duration::from_secs(2);
                                }
                                Outgoing::Post { path } => {
                                    let reply = agent
                                        .post(format!("{base}{path}"))
                                        .send_empty()
                                        .map_err(|e| e.to_string())?;
                                    successful(reply)?;
                                    last_automation = Instant::now() - Duration::from_secs(2);
                                }
                            }
                            Ok(())
                        })();
                        // Keep the controls locked until a fresh acknowledged state is loaded.
                        // Otherwise a stale idle snapshot can replace a just-started timeline.
                        if automation_request && peer.is_some() {
                            refresh_automation(&agent, &base, &shared);
                        }
                        let mut c = shared.lock().unwrap();
                        if automation_request {
                            c.catalog_busy = false;
                        }
                        if let Err(error) = &result {
                            c.last_failure = Some((Instant::now(), error.clone()));
                            last_poll = Instant::now() - Duration::from_secs(1);
                        }
                        if workspace_request {
                            c.workspace_error = result.err();
                        } else {
                            c.command_error = result.err();
                        }
                        drop(c);
                        ctx.request_repaint();
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if last_poll.elapsed() >= Duration::from_millis(150) {
                    let result = if peer.is_some() {
                        check_peer(&agent, &base, &instance_id).and_then(|pid| {
                            peer = Some(pid);
                            agent
                                .get(format!("{base}/state"))
                                .call()
                                .and_then(|mut r| r.body_mut().read_json::<LiveState>())
                                .map_err(|e| e.to_string())
                        })
                    } else {
                        Err(peer_error.clone().unwrap_or_else(|| {
                            "Show process identity has not been verified".to_owned()
                        }))
                    };
                    let mut c = shared.lock().unwrap();
                    match result {
                        Ok(state) => {
                            if c.pid != peer {
                                c.preview = None;
                                c.announcement_preview = None;
                                c.command_error = None;
                                c.displays = DisplayStatus::default();
                            }
                            c.state = state;
                            c.pid = peer;
                            c.connected = true;
                            c.error = None;
                        }
                        Err(e) => {
                            c.connected = false;
                            c.automation_ready = false;
                            c.error = Some(e);
                            peer = None;
                            c.pid = None;
                            c.displays = DisplayStatus::default();
                            c.catalog_busy = false;
                        }
                    }
                    if !c.connected
                        || c.state
                            .media
                            .as_ref()
                            .is_none_or(|m| m.kind == MediaKind::Audio)
                    {
                        c.preview = None;
                    }
                    if !c.connected
                        || c.state
                            .announcement_media
                            .as_ref()
                            .is_none_or(|m| m.kind == MediaKind::Audio)
                    {
                        c.announcement_preview = None;
                    }
                    let active =
                        Channel::ALL.map(|channel| c.connected && c.asset(channel).is_some());
                    drop(c);
                    if peer.is_some() && last_displays.elapsed() >= Duration::from_millis(300) {
                        if let Ok(mut reply) = agent.get(format!("{base}/displays")).call()
                            && reply.status().is_success()
                            && let Ok(status) = reply.body_mut().read_json::<DisplayStatus>()
                        {
                            shared.lock().unwrap().displays = status;
                        }
                        if let Ok(mut reply) = agent.get(format!("{base}/capture")).call()
                            && reply.status().is_success()
                            && let Ok(status) = reply
                                .body_mut()
                                .read_json::<presenter_media::capture::CaptureStatus>(
                            )
                        {
                            shared.lock().unwrap().capture = status;
                        }
                        last_displays = Instant::now();
                    }
                    for (channel, running) in Channel::ALL.into_iter().zip(active) {
                        let status = if running {
                            agent
                                .get(format!("{base}{}", channel.transport()))
                                .call()
                                .ok()
                                .filter(|reply| reply.status().is_success())
                                .and_then(|mut r| r.body_mut().read_json::<TransportStatus>().ok())
                                .unwrap_or_default()
                        } else {
                            TransportStatus::default()
                        };
                        let mut c = shared.lock().unwrap();
                        match channel {
                            Channel::Background => c.media_transport = status,
                            Channel::Announcements => c.announcement_transport = status,
                            Channel::Audio => c.audio_transport = status,
                        }
                    }
                    last_poll = Instant::now();
                    ctx.request_repaint();
                    if peer.is_some() && last_automation.elapsed() > Duration::from_secs(1) {
                        refresh_automation(&agent, &base, &shared);
                        last_automation = Instant::now();
                    }
                }
            }
        });
        Self { connection, tx }
    }
    pub fn connected(&self) -> bool {
        self.connection.lock().unwrap().connected
    }
    pub fn retry_connection(&self) {
        let mut c = self.connection.lock().unwrap();
        if c.connected {
            return;
        }
        c.command_error = None;
        c.last_failure = None;
        if self
            .tx
            .try_send(Queued {
                pid: None,
                action: Outgoing::Reconnect,
            })
            .is_err()
        {
            c.command_error = Some("Command queue unavailable. Try again.".to_owned());
        }
    }
    fn queue(&self, action: Outgoing) {
        let mut c = self.connection.lock().unwrap();
        let catalog = matches!(&action,Outgoing::PutJson{path,..}|Outgoing::Post{path} if path.starts_with("/automation"));
        let workspace = matches!(&action, Outgoing::Workspace(_));
        let error = if !c.connected {
            Some("The show process for this workspace is not connected")
        } else {
            self.tx
                .try_send(Queued { pid: c.pid, action })
                .err()
                .map(|_| "Command queue unavailable. Try again.")
        };
        if let Some(error) = error {
            if catalog {
                c.catalog_busy = false;
            }
            if workspace {
                c.workspace_error = Some(error.into());
            } else {
                c.command_error = Some(error.into());
                c.last_failure = Some((Instant::now(), error.into()));
            }
        }
    }
    pub fn command(&self, c: Command) {
        self.queue(Outgoing::Command(Box::new(c)));
    }
    pub fn workspace(&self, w: &Workspace) {
        if self.connected() {
            self.queue(Outgoing::Workspace(Box::new(w.clone())));
        }
    }
    pub fn snapshot(&self) -> Connection {
        self.connection.lock().unwrap().clone()
    }
    pub fn put_json(&self, path: &str, value: serde_json::Value) {
        if matches!(path, "/automation" | "/automation/edit") {
            let mut connection = self.connection.lock().unwrap();
            if !connection.can_edit_automation() {
                return;
            }
            connection.catalog_busy = true;
        }
        self.queue(Outgoing::PutJson {
            path: path.into(),
            value,
        });
    }
    pub fn post(&self, path: &str) {
        if path.starts_with("/automation") {
            let mut connection = self.connection.lock().unwrap();
            if !connection.can_control_automation() {
                return;
            }
            connection.catalog_busy = true;
        }
        self.queue(Outgoing::Post { path: path.into() });
    }
}
fn refresh_automation(agent: &ureq::Agent, base: &str, shared: &Mutex<Connection>) {
    let load = |path: &str| -> Result<serde_json::Value, String> {
        let mut reply = agent
            .get(format!("{base}{path}"))
            .call()
            .map_err(|e| e.to_string())?;
        if !reply.status().is_success() {
            return Err(format!("HTTP {}", reply.status()));
        }
        reply.body_mut().read_json().map_err(|e| e.to_string())
    };
    let catalog = load("/automation");
    let status = load("/automation/status");
    let mut c = shared.lock().unwrap();
    c.automation_ready = false;
    if let (Ok(catalog), Ok(status)) = (catalog, status)
        && catalog["macros"].is_array()
        && catalog["timelines"].is_array()
        && catalog["schedules"].is_array()
        && status["engine"]["running"].is_boolean()
        && status["engine"]["paused"].is_boolean()
    {
        c.automation = catalog;
        c.automation_status = status;
        c.automation_ready = true;
    }
}
fn successful(mut response: ureq::http::Response<ureq::Body>) -> Result<(), String> {
    if response.status().is_success() {
        return Ok(());
    }
    let code = response.status();
    let value = response
        .body_mut()
        .read_json::<serde_json::Value>()
        .unwrap_or_default();
    Err(value["error"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("HTTP {code}")))
}
pub fn instance_id(directory: &std::path::Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    directory
        .canonicalize()
        .unwrap_or_else(|_| directory.to_owned())
        .hash(&mut hash);
    format!("workspace-{:016x}", hash.finish())
}
#[derive(Clone, Copy, Default)]
struct Capabilities {
    bin_playback: bool,
    channel_routing: bool,
    retrigger: bool,
    screen_preview: bool,
    vector_shapes: bool,
}

const MEDIA_UPGRADE: &str =
    "Media changes require the updated show process. Restart the show after the event.";
const SCREEN_UPGRADE: &str =
    "Stage screen previews require the updated show process. Restart the show after the event.";
const SHAPE_UPGRADE: &str =
    "Custom shapes require the updated show process. Restart the show after the event.";

impl Capabilities {
    fn from_health(health: &serde_json::Value) -> Self {
        Self {
            bin_playback: health["media_bin_playback"] == true,
            channel_routing: health["media_channel_routing"] == true,
            retrigger: health["media_retrigger"] == true,
            screen_preview: health["stage_screen_preview"] == true,
            vector_shapes: health["vector_shapes"] == true,
        }
    }
    fn supports(self, m: &MediaAsset) -> bool {
        (self.bin_playback || (m.presentation.is_default() && m.markers.is_empty()))
            && (self.channel_routing || m.presentation.audio == MediaAudio::default())
            && (self.retrigger || m.presentation.retrigger == MediaRetrigger::Automatic)
    }
    fn check_layouts(self, layouts: &[StageLayout]) -> Result<(), String> {
        if !self.screen_preview
            && layouts
                .iter()
                .flat_map(|l| &l.bindings)
                .any(|binding| matches!(binding.source, StageSource::ScreenPreview { .. }))
        {
            return Err(SCREEN_UPGRADE.into());
        }
        self.check_slides(layouts.iter().map(|layout| &layout.slide))
    }
    fn check_slides<'a>(self, slides: impl Iterator<Item = &'a Slide>) -> Result<(), String> {
        if self.vector_shapes && self.bin_playback && self.channel_routing && self.retrigger {
            return Ok(());
        }
        for slide in slides {
            if !self.vector_shapes && slide.objects.iter().any(|o| {
                matches!(&o.content, ObjectContent::Shape { shape, .. } if shape.is_extended())
            }) {
                return Err(SHAPE_UPGRADE.into());
            }
            if slide
                .media
                .as_ref()
                .is_some_and(|asset| !self.supports(asset))
            {
                return Err(MEDIA_UPGRADE.into());
            }
        }
        Ok(())
    }
    fn check_workspace(self, ws: &Workspace) -> Result<(), String> {
        self.check_layouts(&ws.stage_layouts)?;
        self.check_slides(ws.presentations.iter().flat_map(|p| &p.slides))?;
        // Automation and Next may also launch files from a synced catalog.
        if !(self.bin_playback && self.channel_routing && self.retrigger)
            && ws.media.iter().any(|asset| !self.supports(asset))
        {
            return Err(MEDIA_UPGRADE.into());
        }
        Ok(())
    }
}
/// A previous operator may leave its show running during a live upgrade.
/// Plain cues remain usable. Never send a trimmed clip as an untrimmed file.
fn command_for_peer(command: Command, peer: Capabilities) -> Result<Command, String> {
    let unsupported = |m: &MediaAsset| !peer.supports(m);
    let needs_upgrade = match &command {
        Command::PlayBinMedia { media, .. }
        | Command::CueVideo { media }
        | Command::SetMedia { media: Some(media) } => unsupported(media),
        Command::Take { slide, next, .. } => {
            peer.check_slides(std::iter::once(slide).chain(next.iter()))?;
            false
        }
        Command::SetOverlay { slides, .. } => {
            peer.check_slides(slides.iter())?;
            false
        }
        Command::ToggleProp { slide, .. }
        | Command::PresentMessage {
            theme: Some(slide), ..
        } => {
            peer.check_slides(std::iter::once(slide))?;
            false
        }
        Command::SetStageLayouts { layouts, .. } => {
            peer.check_layouts(layouts)?;
            false
        }
        _ => false,
    };
    if needs_upgrade {
        return Err(MEDIA_UPGRADE.into());
    }
    Ok(match command {
        Command::PlayBinMedia { media, .. } if !peer.bin_playback => {
            Command::SetMedia { media: Some(media) }
        }
        other => other,
    })
}
fn check_peer(agent: &ureq::Agent, base: &str, expected: &str) -> Result<u32, String> {
    peer_capabilities(agent, base, expected).map(|(pid, _)| pid)
}
fn peer_capabilities(
    agent: &ureq::Agent,
    base: &str,
    expected: &str,
) -> Result<(u32, Capabilities), String> {
    let health: serde_json::Value = agent
        .get(format!("{base}/health"))
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    if health["service"] != "presenter-runtime" || health["instance_id"] != expected {
        return Err(
            "This port belongs to another service or workspace; use a different --port".into(),
        );
    }
    if health["protocol_version"] != PROTOCOL_VERSION {
        return Err("The running show process uses another version. Restart it after the event, or use a different --port for this build.".into());
    }
    let pid = health["pid"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid != 0)
        .ok_or_else(|| "Missing show process ID".to_owned())?;
    Ok((pid, Capabilities::from_health(&health)))
}

// Reading or decoding a preview must never delay the next slide. The frame
// belongs to a specific show and cue, so a late response cannot revive a clear.
fn start_preview_reader(
    port: u16,
    instance: String,
    ctx: egui::Context,
    connection: std::sync::Weak<Mutex<Connection>>,
    channel: Channel,
) {
    std::thread::spawn(move || {
        let base = format!("http://127.0.0.1:{port}");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(Duration::from_millis(950)))
            .build()
            .into();
        let path = if channel == Channel::Announcements {
            "/preview/announcements"
        } else {
            "/preview/frame"
        };
        let mut last: Option<(u32, MediaAsset, String)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(110));
            let Some(shared) = connection.upgrade() else {
                break;
            };
            let next = {
                let c = shared.lock().unwrap();
                c.pid.zip(
                    c.asset(channel)
                        .filter(|m| m.kind != MediaKind::Audio)
                        .cloned(),
                )
            };
            let Some((pid, media)) = next else {
                last = None;
                continue;
            };
            let mut request = agent
                .get(format!("{base}{path}"))
                .header("Accept", "application/x-ekkya-rgba")
                .header("X-Ekkya-Instance", instance.as_str());
            if let Some((owner, asset, tag)) = &last
                && *owner == pid
                && asset == &media
            {
                request = request.header("If-None-Match", tag);
            }
            let Ok(mut response) = request.call() else {
                continue;
            };
            if !response.status().is_success() {
                continue;
            }
            let tag = response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let number = |key: &str| {
                response
                    .headers()
                    .get(key)?
                    .to_str()
                    .ok()?
                    .parse::<u32>()
                    .ok()
            };
            if number("X-Ekkya-Process") != Some(pid)
                && check_peer(&agent, &base, &instance) != Ok(pid)
            {
                continue;
            }
            let dimensions = number("X-Frame-Width").zip(number("X-Frame-Height"));
            let stream = response
                .headers()
                .get("X-Frame-Stream")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or_default();
            let presentation = response
                .headers()
                .get("X-Frame-Presentation")
                .and_then(|v| serde_json::from_slice::<MediaPresentation>(v.as_bytes()).ok())
                .filter(|p| p.validate().is_ok())
                .unwrap_or(media.presentation);
            let raw = response
                .headers()
                .get("content-type")
                .is_some_and(|t| t == "application/x-ekkya-rgba");
            let Ok(bytes) = response
                .body_mut()
                .with_config()
                .limit(4 * 1024 * 1024)
                .read_to_vec()
            else {
                continue;
            };
            let image = if raw {
                let Some((w @ 1..=640, h @ 1..=360)) = dimensions else {
                    continue;
                };
                if bytes.len() != (w * h * 4) as usize {
                    continue;
                }
                let Some(image) = image::RgbaImage::from_raw(w, h, bytes) else {
                    continue;
                };
                image
            } else {
                let Ok(image) =
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                else {
                    continue;
                };
                image.into_rgba8()
            };
            let mut c = shared.lock().unwrap();
            if c.pid == Some(pid) && c.asset(channel) == Some(&media) {
                let image = Some(PreviewFrame {
                    image: Arc::new(image),
                    presentation,
                    stream,
                    owner: pid,
                });
                if channel == Channel::Announcements {
                    c.announcement_preview = image;
                } else {
                    c.preview = image;
                }
                last = tag.map(|tag| (pid, media, tag));
                drop(c);
                ctx.request_repaint();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn client(connection: Connection) -> (RuntimeClient, mpsc::Receiver<Queued>) {
        let (tx, rx) = mpsc::sync_channel(64);
        (
            RuntimeClient {
                connection: Arc::new(Mutex::new(connection)),
                tx,
            },
            rx,
        )
    }

    #[test]
    fn retained_old_show_plays_plain_media_but_never_untrimmed_clips() {
        let mut asset = MediaAsset {
            markers: Vec::new(),
            id: "a".into(),
            name: "A".into(),
            path: "a.mp4".into(),
            kind: MediaKind::Video,
            muted: false,
            looping: false,
            presentation: Default::default(),
        };
        let play = |media| Command::PlayBinMedia {
            media,
            collection: None,
        };
        assert!(matches!(
            command_for_peer(play(asset.clone()), Capabilities::default()),
            Ok(Command::SetMedia { media: Some(_) })
        ));
        asset.presentation.in_ms = 500;
        assert!(command_for_peer(play(asset.clone()), Capabilities::default()).is_err());
        let basic = Capabilities::from_health(&json!({"media_bin_playback":true}));
        assert!(matches!(
            command_for_peer(play(asset.clone()), basic),
            Ok(Command::PlayBinMedia { .. })
        ));
        asset.presentation.audio.ramp_in_ms = 500;
        assert_eq!(
            command_for_peer(play(asset.clone()), basic).unwrap_err(),
            MEDIA_UPGRADE
        );
        let mut ws = Workspace::default();
        ws.media.push(asset);
        assert!(basic.check_workspace(&ws).is_err());
        let full = Capabilities::from_health(&json!({
            "media_bin_playback":true, "media_channel_routing":true,
            "media_retrigger":true, "stage_screen_preview":true, "vector_shapes":true
        }));
        assert!(full.check_workspace(&ws).is_ok());
        ws.media[0].presentation.audio = MediaAudio::default();
        ws.media[0].presentation.retrigger = MediaRetrigger::Never;
        assert!(basic.check_workspace(&ws).is_err());
        ws.stage_layouts.push(StageLayout {
            id: "new".into(),
            name: "Stage".into(),
            slide: Slide::text("stage", "text", ""),
            bindings: vec![StageBinding {
                object_id: "object".into(),
                source: StageSource::ScreenPreview {
                    output_id: "display".into(),
                },
            }],
        });
        assert_eq!(basic.check_workspace(&ws).unwrap_err(), SCREEN_UPGRADE);
        assert!(full.check_workspace(&ws).is_ok());
        let mut next = Slide::text("next", "text", "");
        next.objects[0].content = ObjectContent::Shape {
            shape: ShapeKind::Diamond,
            fill: [255; 4],
            stroke: [0; 4],
            stroke_width: 0.,
        };
        let take = Command::Take {
            slide: Slide::text("current", "text", ""),
            next: Some(next),
            presentation_name: "demo".into(),
        };
        assert_eq!(
            command_for_peer(take.clone(), basic).unwrap_err(),
            SHAPE_UPGRADE
        );
        assert!(command_for_peer(take, full).is_ok());
    }
    #[test]
    fn reconnect_is_a_fresh_handshake_without_a_cue_or_live_restart() {
        let (client, rx) = client(Connection::default());
        client.command(Command::SetMessage {
            text: "missed".into(),
        });
        assert!(rx.try_recv().is_err());
        client.retry_connection();
        assert!(matches!(
            rx.try_recv().unwrap(),
            Queued {
                pid: None,
                action: Outgoing::Reconnect
            }
        ));
        client.connection.lock().unwrap().connected = true;
        client.retry_connection();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn unloaded_or_disconnected_catalog_cannot_be_replaced() {
        let (client, rx) = client(Connection::default());
        client.put_json(
            "/automation",
            json!({"macros":[],"timelines":[],"schedules":[]}),
        );
        client.post("/automation/timelines/test/start");
        assert!(rx.try_recv().is_err());
        let mut snapshot = client.connection.lock().unwrap();
        snapshot.connected = true;
        assert!(!snapshot.can_control_automation());
        snapshot.automation_ready = true;
        assert!(snapshot.can_control_automation());
        snapshot.connected = false;
        assert!(!snapshot.can_edit_automation());
    }

    #[test]
    fn pending_start_blocks_stale_catalog_edits_until_fresh_status() {
        let (client, rx) = client(Connection {
            connected: true,
            automation_ready: true,
            automation_status: json!({"engine":{"running":false,"paused":false}}),
            ..Default::default()
        });
        client.post("/automation/timelines/test/start");
        assert!(matches!(
            rx.try_recv().unwrap().action,
            Outgoing::Post { .. }
        ));
        client.put_json(
            "/automation",
            json!({"macros":[],"timelines":[],"schedules":[]}),
        );
        assert!(rx.try_recv().is_err());
        let mut snapshot = client.connection.lock().unwrap();
        snapshot.automation_status = json!({"engine":{"running":true,"paused":false}});
        snapshot.catalog_busy = false;
        assert!(!snapshot.can_edit_automation());
        assert!(snapshot.can_control_automation());
        snapshot.automation_status = json!({"engine":{"running":false,"paused":true}});
        assert!(!snapshot.can_edit_automation());
    }
}
