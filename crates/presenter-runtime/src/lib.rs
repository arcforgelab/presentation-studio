//! Independently owned show state and a loopback-only operator protocol.
//!
//! The server has no client lease: an operator disconnect never clears the show.
pub mod automation;
pub mod media;
mod presentation_api;

use anyhow::{Context, Result};
use presenter_core::*;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    io::Read,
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
const MAX_BODY: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct SharedShow {
    pub instance_id: String,
    pub inner: Arc<Mutex<ShowState>>,
    pub shutdown: Arc<AtomicBool>,
    pub latest_frame: Arc<Mutex<Option<Arc<presenter_media::Frame>>>>,
    pub media_transport: Arc<media::TransportControl>,
    preview: Arc<Mutex<Option<CachedPreview>>>,
    thumbnails: Arc<presentation_api::ThumbnailService>,
    pub automation: Arc<automation::AutomationController>,
    state_dir: Option<PathBuf>,
}
struct CachedPreview {
    frame: Arc<presenter_media::Frame>,
    png: Vec<u8>,
}

pub struct ShowState {
    pub live: LiveState,
    pub workspace: Workspace,
    requests: VecDeque<(String, Vec<u8>)>,
    clock: Instant,
}

impl SharedShow {
    pub fn new(state_dir: Option<PathBuf>) -> Result<Self> {
        if let Some(dir) = &state_dir {
            fs::create_dir_all(dir)?;
        }
        let mut live = LiveState::default();
        let mut workspace = Workspace::default();
        if let Some(dir) = &state_dir {
            let path = dir.join("show-state.json");
            if path.exists() {
                let restored: (LiveState, Workspace) = serde_json::from_slice(&fs::read(&path)?)
                    .context("saved runtime state is invalid; preserve it for recovery")?;
                restored.1.validate().map_err(anyhow::Error::msg)?;
                validate_stage_layouts(&restored.0.stage_layouts, &restored.0.stage_assignments)
                    .map_err(anyhow::Error::msg)?;
                live = restored.0;
                workspace = restored.1;
                // A restart cannot account for time spent down; paused timers make this explicit.
                for timer in &mut live.timers {
                    timer.running = false;
                }
            }
        }
        Ok(Self {
            instance_id: "unbound".into(),
            inner: Arc::new(Mutex::new(ShowState {
                live,
                workspace,
                requests: VecDeque::new(),
                clock: Instant::now(),
            })),
            shutdown: Arc::new(AtomicBool::new(false)),
            latest_frame: Arc::new(Mutex::new(None)),
            media_transport: Arc::new(media::TransportControl::default()),
            preview: Arc::new(Mutex::new(None)),
            thumbnails: Arc::new(presentation_api::ThumbnailService::new()),
            automation: Arc::new(automation::AutomationController::load(
                state_dir.as_deref(),
            )?),
            state_dir,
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
        show.live.clone()
    }

    pub fn apply_request(&self, request: RuntimeRequest) -> RuntimeReply {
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
                state: show.live.clone(),
            };
        } else {
            None
        };
        if let Some(error) = error {
            return RuntimeReply {
                accepted: false,
                error: Some(error),
                state: show.live.clone(),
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
                if let Err(error) = self.persist(&show) {
                    show.live.last_error = Some(format!(
                        "Show is active but state could not be saved: {error:#}"
                    ));
                }
                RuntimeReply {
                    accepted: true,
                    error: None,
                    state: show.live.clone(),
                }
            }
            Err(error) => RuntimeReply {
                accepted: false,
                error: Some(error),
                state: show.live.clone(),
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
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.tick();
        match commit_commands(&mut show, commands) {
            Ok(()) => {
                if let Err(error) = self.persist(&show) {
                    show.live.last_error = Some(format!(
                        "Show is active but state could not be saved: {error:#}"
                    ));
                }
                RuntimeReply {
                    accepted: true,
                    error: None,
                    state: show.live.clone(),
                }
            }
            Err(error) => RuntimeReply {
                accepted: false,
                error: Some(error),
                state: show.live.clone(),
            },
        }
    }

    pub fn set_workspace(&self, workspace: Workspace) -> Result<()> {
        workspace.validate().map_err(anyhow::Error::msg)?;
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.workspace = workspace;
        self.persist(&show)
    }

    pub fn set_error(&self, error: impl Into<String>) {
        let mut show = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        show.live.last_error = Some(error.into());
    }

    fn persist(&self, show: &ShowState) -> Result<()> {
        if let Some(dir) = &self.state_dir {
            let temporary = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer(temporary.as_file(), &(&show.live, &show.workspace))?;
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
    for command in commands {
        validate_command(&command)?;
        staged.apply(command)?;
    }
    show.live = staged;
    Ok(())
}

impl ShowState {
    fn tick(&mut self) {
        let elapsed = self.clock.elapsed().as_secs_f64();
        self.clock = Instant::now();
        for timer in &mut self.live.timers {
            if timer.running {
                timer.remaining_seconds -= elapsed;
            }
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
            for output in outputs.iter().filter(|o| o.enabled) {
                match &output.target {
                    OutputTarget::System { monitor:None,.. } | OutputTarget::Placeholder => {},
                    OutputTarget::System { monitor:Some(_),.. } => return Err("Specific monitor binding is not implemented yet; use a windowed system output".into()),
                    _ => return Err("NDI, Blackmagic and Syphon output adapters are not implemented in this build".into()),
                }
            }
        }
        Command::SetMedia { media: Some(media) } => {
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
        while !show.shutdown.load(Ordering::Relaxed) {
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
    if path == "/media/transport" {
        return media::handle_transport(request, show, method, &body);
    }
    if path == "/automation" || path.starts_with("/automation/") {
        return automation::handle_route(request, show, method, path, &body);
    }
    match (method, path) {
        (Method::Get, "/health") => respond(
            request,
            200,
            json!({"service":"presenter-runtime","protocol_version":PROTOCOL_VERSION,"instance_id":show.instance_id,"pid":std::process::id(),"revision":show.snapshot().revision,"media_transport":"mmap-rgba-double-buffer-v1"}),
        ),
        (Method::Get, "/state") => {
            respond(request, 200, serde_json::to_value(show.snapshot()).unwrap())
        }
        (Method::Get, "/preview/frame") => {
            let show = show.clone();
            // PNG is a low-resolution operator preview only. Encoding runs outside the
            // command listener and never holds show-state or render locks.
            thread::spawn(move || respond_preview(request, &show));
        }
        (Method::Get, "/workspace") => respond(
            request,
            200,
            serde_json::to_value(
                &show
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .workspace,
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
                json!({"slide":live.current.is_some()&&visible(Layer::Slide),"media":live.media.is_some()&&visible(Layer::Media),"messages":!live.message.is_empty()&&visible(Layer::Messages),"announcements":live.overlays.get(&Layer::Announcements).is_some_and(|s|!s.is_empty())&&visible(Layer::Announcements),"props":live.overlays.get(&Layer::Props).is_some_and(|s|!s.is_empty())&&visible(Layer::Props),"video_input":false,"audio":live.media.as_ref().is_some_and(|m|!m.muted&&m.kind!=MediaKind::Image)}),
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
            json!({"error":"This ProPresenter endpoint is not implemented"}),
        ),
        _ => respond(request, 404, json!({"error":"Unknown route"})),
    }
}

fn respond_preview(request: Request, show: &SharedShow) {
    use image::ImageEncoder;
    let frame = show
        .latest_frame
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(frame) = frame else {
        return respond(request, 404, json!({"error":"No media frame is available"}));
    };
    let Ok(mut cache) = show.preview.try_lock() else {
        return respond(
            request,
            503,
            json!({"error":"Preview encoding is busy; retry later"}),
        );
    };
    if cache
        .as_ref()
        .is_none_or(|cached| !Arc::ptr_eq(&cached.frame, &frame))
    {
        let Some(image) = image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(
            frame.width,
            frame.height,
            &frame.rgba,
        ) else {
            return respond(request, 500, json!({"error":"Invalid preview frame"}));
        };
        let scale = (640.0 / frame.width as f64)
            .min(360.0 / frame.height as f64)
            .min(1.0);
        let image = image::imageops::resize(
            &image,
            (frame.width as f64 * scale).max(1.0) as u32,
            (frame.height as f64 * scale).max(1.0) as u32,
            image::imageops::FilterType::Triangle,
        );
        let mut png = Vec::new();
        if let Err(error) = image::codecs::png::PngEncoder::new(&mut png).write_image(
            &image,
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        ) {
            return respond(request, 500, json!({"error":error.to_string()}));
        }
        *cache = Some(CachedPreview {
            frame: frame.clone(),
            png,
        });
    }
    let png = cache.as_ref().unwrap().png.clone();
    drop(cache);
    let response = Response::from_data(png)
        .with_header(Header::from_bytes("Content-Type", "image/png").unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
        .with_header(Header::from_bytes("X-Frame-Sequence", frame.sequence.to_string()).unwrap())
        .with_header(
            Header::from_bytes("X-Frame-Timestamp-Ns", frame.timestamp_ns.to_string()).unwrap(),
        );
    let _ = request.respond(response);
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
        show.apply(Command::Take {
            presentation_name: presentation.name.clone(),
            slide: (*slide).clone(),
            next: slides.get(index + 1).copied().cloned(),
        }),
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
    let _ = request.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;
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
        ureq::post(format!("{url}/command"))
            .send_json(&request)
            .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let live: LiveState = ureq::get(format!("{url}/state"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(live.current.unwrap().plain_text(), "Still live");
        assert!(
            ureq::post(format!("{url}/command"))
                .send("bad-json")
                .is_err()
        );
        assert_eq!(show.snapshot().revision, 1);
        let status: Value = ureq::get(format!("{url}/v1/status/slide"))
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
        *show.latest_frame.lock().unwrap() = Some(Arc::new(presenter_media::Frame {
            sequence: 17,
            width: 1280,
            height: 720,
            timestamp_ns: 9000,
            rgba: vec![255; 1280 * 720 * 4],
        }));
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let mut response = ureq::get(format!("{url}/preview/frame")).call().unwrap();
        assert_eq!(response.headers().get("x-frame-sequence").unwrap(), "17");
        let png = response.body_mut().read_to_vec().unwrap();
        let image = image::load_from_memory(&png).unwrap();
        assert_eq!((image.width(), image.height()), (640, 360));
        let result = ureq::post(format!("{url}/shutdown"))
            .header("Origin", "https://example.com")
            .send_empty();
        assert!(matches!(result, Err(ureq::Error::StatusCode(403))));
        assert!(!show.shutdown.load(Ordering::Relaxed));
        let unsupported = ureq::get(format!("{url}/v1/not_implemented")).call();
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
        let playlist: Value = ureq::get(format!("{url}/v1/playlist/{name}"))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert_eq!(playlist["id"]["uuid"], id);
        let unsupported = ureq::get(format!("{url}/v1/playlist/{id}/0/unexpected/trigger")).call();
        assert!(matches!(unsupported, Err(ureq::Error::StatusCode(501))));
        assert_eq!(show.snapshot().revision, 0);
        ureq::get(format!("{url}/v1/playlist/{id}/0/trigger"))
            .call()
            .unwrap();
        ureq::get(format!("{url}/v1/presentation/active/1/trigger"))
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
