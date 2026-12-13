//! Supervises an isolated decoder without tying its lifetime to the operator UI.
use crate::SharedShow;
use presenter_core::{MediaAsset, MediaKind};
use presenter_media::{
    Frame, FrameReader,
    transport::{
        MAX_TRANSPORT_LINE, TRANSPORT_QUEUE_CAPACITY, TransportAction, TransportRequest,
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

/// Commands and status have independent bounded channels; decoder stalls never
/// lock the show-state mutex or its command listener.
#[derive(Default)]
pub struct TransportControl {
    state: Mutex<TransportStatus>,
    commands: Mutex<VecDeque<TransportRequest>>,
    generation: AtomicU64,
}
impl TransportControl {
    pub fn snapshot(&self) -> TransportStatus {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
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
        commands.push_back(request);
        Ok(())
    }
    fn reset(&self, id: Option<String>) {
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
    fn update(&self, id: &str, generation: u64, mut status: TransportStatus) {
        let mut current = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(Ordering::Relaxed) == generation
            && current.media_id.as_deref() == Some(id)
        {
            status.media_id = Some(id.into());
            *current = status;
        }
    }
    fn fail(&self, id: &str, error: String) {
        let mut status = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if status.media_id.as_deref() == Some(id) {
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

pub(crate) fn handle_transport(
    request: tiny_http::Request,
    show: &SharedShow,
    method: tiny_http::Method,
    body: &[u8],
) {
    match method {
        tiny_http::Method::Get => crate::respond(
            request,
            200,
            serde_json::to_value(show.media_transport.snapshot()).unwrap(),
        ),
        tiny_http::Method::Put => match serde_json::from_slice::<TransportRequest>(body) {
            Ok(control) => {
                if let Err(error) = control.action.validate() {
                    return crate::respond(request, 400, serde_json::json!({"error":error}));
                }
                if !show
                    .snapshot()
                    .media
                    .as_ref()
                    .is_some_and(|m| m.id == control.media_id && m.kind != MediaKind::Image)
                {
                    return crate::respond(
                        request,
                        409,
                        serde_json::json!({"error":"The active media has changed"}),
                    );
                }
                match show.media_transport.enqueue(control) {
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

pub fn spawn_supervisor(
    show: SharedShow,
    worker: PathBuf,
    channel_dir: PathBuf,
    plugin_path: Option<PathBuf>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut selected: Option<MediaAsset> = None;
        let mut session: Option<Session> = None;
        while !show.shutdown.load(Ordering::Relaxed) {
            let media = show.snapshot().media;
            if media != selected {
                session = None; // Kill and reap only the decoder being replaced.
                selected = media.clone();
                show.media_transport
                    .reset(media.as_ref().map(|m| m.id.clone()));
                match media {
                    None => *show.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) = None,
                    Some(asset) if asset.kind == MediaKind::Image => {
                        match load_image(&asset.path) {
                            Ok(frame) => {
                                *show.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) =
                                    Some(Arc::new(frame))
                            }
                            Err(error) => show.set_error(format!(
                                "Image failed; retaining the last stable frame: {error:#}"
                            )),
                        }
                    }
                    Some(asset) => {
                        if asset.kind == MediaKind::Audio {
                            *show.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        }
                        match Session::spawn(&worker,&channel_dir,&asset,plugin_path.as_deref(),show.media_transport.clone()) {
                            Ok(active)=>session=Some(active),
                            Err(error)=>show.set_error(format!("Decoder could not start; retaining the last stable frame: {error:#}")),
                        }
                    }
                }
            }
            if let Some(active) = session.as_mut() {
                for request in show.media_transport.drain() {
                    if selected.as_ref().is_some_and(|m| m.id == request.media_id)
                        && active.controls.try_send(request.action).is_err()
                    {
                        show.media_transport.fail(
                            &request.media_id,
                            "Decoder control channel is full or disconnected".into(),
                        );
                    }
                }
                if active.reader.is_none()
                    && active.path.exists()
                    && let Ok(reader) = FrameReader::open(&active.path)
                {
                    active.reader = Some(reader);
                }
                if let Some(reader) = &mut active.reader {
                    match reader.latest() {
                        Ok(Some(frame)) => {
                            *show.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(Arc::new(frame))
                        }
                        Ok(None) => {}
                        Err(error) => show.set_error(format!(
                            "Rejected a media frame; retaining the last stable frame: {error:#}"
                        )),
                    }
                }
                if !active.finished {
                    match active.child.try_wait() {
                        Ok(Some(status)) => {
                            active.finished = true;
                            if let Some(asset) = &selected {
                                show.media_transport
                                    .fail(&asset.id, format!("Media decoder exited ({status})"));
                            }
                            if !status.success() {
                                let diagnostic = String::from_utf8_lossy(
                                    &active.diagnostic.lock().unwrap_or_else(|e| e.into_inner()),
                                )
                                .to_string();
                                show.set_error(format!("Media decoder exited ({status}); last stable frame retained. {}",diagnostic.trim()));
                            }
                        }
                        Ok(None)
                            if active.started.elapsed() > Duration::from_secs(10)
                                && active.reader.is_none() =>
                        {
                            show.set_error(
                                "Media decoder has not created its frame channel after 10 seconds",
                            );
                            active.finished = true;
                            let _ = active.child.kill();
                            let _ = active.child.wait();
                        }
                        Ok(None) => {}
                        Err(error) => {
                            show.set_error(format!("Decoder status failed: {error}"));
                            active.finished = true;
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(16));
        }
    })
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
        sequence: 1,
        width: image.width(),
        height: image.height(),
        timestamp_ns: 0,
        rgba: image.into_raw(),
    })
}

struct Session {
    child: Child,
    path: PathBuf,
    reader: Option<FrameReader>,
    diagnostic: Arc<Mutex<Vec<u8>>>,
    started: Instant,
    finished: bool,
    controls: mpsc::SyncSender<TransportAction>,
}
impl Session {
    fn spawn(
        worker: &PathBuf,
        channel_dir: &PathBuf,
        asset: &MediaAsset,
        plugin_path: Option<&std::path::Path>,
        transport: Arc<TransportControl>,
    ) -> anyhow::Result<Self> {
        fs::create_dir_all(channel_dir)?;
        let path = channel_dir.join(format!("{}.rgba", presenter_core::new_id()));
        let mut command = Command::new(worker);
        command
            .args(["--mmap"])
            .arg(&path)
            .arg("--file")
            .arg(&asset.path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Only the decoder and its plugin scanner need bundled media libraries.
        // The operator and renderer keep the host graphics/font stack unchanged.
        #[cfg(target_os = "linux")]
        if let Some(libraries) = std::env::var_os("PRESENTER_MEDIA_LIBRARY_PATH") {
            let mut paths = std::env::split_paths(&libraries).collect::<Vec<_>>();
            if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
                paths.extend(std::env::split_paths(&existing));
            }
            command.env("LD_LIBRARY_PATH", std::env::join_paths(paths)?);
        }
        if let Some(scanner) = std::env::var_os("PRESENTER_GST_PLUGIN_SCANNER") {
            command
                .env("GST_PLUGIN_SCANNER", &scanner)
                .env("GST_PLUGIN_SCANNER_1_0", &scanner);
        }
        if asset.looping {
            command.arg("--loop");
        }
        if asset.muted {
            command.arg("--mute");
        }
        if let Some(path) = plugin_path {
            let mut paths = vec![path.to_owned()];
            if let Some(existing) = std::env::var_os("GST_PLUGIN_PATH_1_0") {
                paths.extend(std::env::split_paths(&existing));
            }
            command.env("GST_PLUGIN_PATH_1_0", std::env::join_paths(paths)?);
        }
        let mut child = command.spawn()?;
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
                        transport.fail(
                            &asset_id,
                            "Decoder telemetry exceeded the bounded message limit".into(),
                        );
                        break;
                    }
                    Ok(_) => {
                        if let Ok(status) = serde_json::from_slice::<TransportStatus>(&line) {
                            transport.update(&asset_id, generation, status);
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
            child,
            path,
            reader: None,
            diagnostic,
            started: Instant::now(),
            finished: false,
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let state: TransportStatus = ureq::get(&url)
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        assert!(!state.available);
        assert!(matches!(
            ureq::put(&url).send_json(serde_json::json!({"media_id":"clip","action":"pause"})),
            Err(ureq::Error::StatusCode(409))
        ));
        assert!(matches!(
            ureq::put(&url)
                .send_json(serde_json::json!({"media_id":"clip","action":"seek","seconds":-1})),
            Err(ureq::Error::StatusCode(400))
        ));
        assert!(matches!(
            ureq::put(&url).send_json(serde_json::json!({"action":"pause"})),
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
        assert_eq!(&frame.rgba[..4], &[1, 2, 3, 255]);
    }
}
