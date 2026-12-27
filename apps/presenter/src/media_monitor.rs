//! The inspector owns a decoder independent of every show channel. The UI
//! reads a single replaceable snapshot and never waits on a process or pipe.
use anyhow::{Context, Result, bail, ensure};
use image::RgbaImage;
use presenter_core::{AudioMix, MediaAsset, MediaKind, MediaPresentation};
use presenter_media::{
    Frame, FrameReader, Layout,
    transport::{MAX_TRANSPORT_LINE, TRANSPORT_QUEUE_CAPACITY, TransportAction, TransportStatus},
};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(30);
// Cold plugin discovery can take substantially longer than a normal preroll.
// The supervisor remains cancellable during both phases.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(45);
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(serde::Serialize)]
#[serde(untagged)]
enum Control {
    Transport(TransportAction),
    Edit {
        clip: MediaPresentation,
        output_db: f32,
    },
}

#[derive(serde::Deserialize)]
struct Telemetry {
    #[serde(flatten)]
    status: TransportStatus,
    raw_duration_seconds: Option<f64>,
    #[serde(default)]
    source_peak_db: Vec<f64>,
    source_channels: Option<usize>,
}

#[derive(Clone, Default)]
struct Snapshot {
    source_peak_db: Vec<f64>,
    source_channels: Option<usize>,
    raw_duration: Option<f64>,
    status: TransportStatus,
    frame: Option<Arc<RgbaImage>>,
    size: Option<[u32; 2]>,
}

struct Session {
    asset: MediaAsset,
    mix: AudioMix,
    controls: mpsc::SyncSender<Control>,
    latest: Arc<Mutex<Snapshot>>,
    // Disconnecting this channel also wakes the supervisor during a paused wait.
    _cancel: mpsc::Sender<()>,
}

#[derive(Default)]
pub(crate) struct MediaMonitor {
    session: Option<Session>,
    current: Snapshot,
}

impl MediaMonitor {
    pub(crate) fn update(&mut self, ctx: &egui::Context, asset: &MediaAsset, mix: &AudioMix) {
        if asset.kind == MediaKind::Image {
            self.clear();
            return;
        }
        let same_source = self
            .session
            .as_ref()
            .is_some_and(|s| s.asset.path == asset.path && s.asset.kind == asset.kind);
        if !same_source
            || self.session.as_ref().is_some_and(|s| {
                s.asset.muted != asset.muted
                    || s.asset.looping != asset.looping
                    || !same_route(&s.mix, mix)
            })
        {
            // A new physical device or channel layout needs a new sink.
            // Gain edits alone go to the running decoder without seeking.
            let resume = same_source.then_some((
                self.current.status.position_seconds,
                self.current.status.playing,
            ));
            self.clear();
            self.session = Some(Session::start(ctx, asset, mix));
            if let Some((seconds, playing)) = resume {
                if seconds > 0. {
                    self.command(TransportAction::Seek { seconds });
                }
                if playing {
                    self.command(TransportAction::Play);
                }
            }
        }
        if let Some(session) = &mut self.session {
            let old = session.asset.presentation;
            let clip = asset.presentation;
            if (old.in_ms, old.out_ms, old.rate_percent, old.gain_db)
                != (clip.in_ms, clip.out_ms, clip.rate_percent, clip.gain_db)
                || old.audio != clip.audio
                || session.mix.gain_db != mix.gain_db
            {
                match session.controls.try_send(Control::Edit {
                    clip,
                    output_db: mix.gain_db,
                }) {
                    Ok(()) => {
                        session.asset.presentation = clip;
                        session.mix.gain_db = mix.gain_db;
                    }
                    Err(mpsc::TrySendError::Full(_)) => ctx.request_repaint(),
                    Err(mpsc::TrySendError::Disconnected(_)) => {}
                }
            }
            if let Ok(latest) = session.latest.try_lock() {
                self.current.clone_from(&latest);
                self.current.status.media_id = Some(asset.id.clone());
            } else {
                ctx.request_repaint();
            }
        }
    }

    pub(crate) fn frame(&self) -> Option<&Arc<RgbaImage>> {
        self.current.frame.as_ref()
    }

    pub(crate) fn size(&self) -> Option<[u32; 2]> {
        self.current.size
    }

    pub(crate) fn source_peak_db(&self) -> &[f64] {
        if self.current.status.playing {
            &self.current.source_peak_db
        } else {
            &[]
        }
    }

    pub(crate) fn source_channels(&self) -> Option<usize> {
        self.current.source_channels
    }

    pub(crate) fn raw_duration(&self) -> Option<f64> {
        self.current.raw_duration
    }

    pub(crate) fn status(&self) -> &TransportStatus {
        &self.current.status
    }

    pub(crate) fn command(&mut self, action: TransportAction) {
        if let Some(session) = &self.session
            && action.validate().is_ok()
            && let Err(mpsc::TrySendError::Full(_)) =
                session.controls.try_send(Control::Transport(action))
        {
            self.current.status.error = Some("Preview control queue is full".into());
        }
    }

    pub(crate) fn clear(&mut self) {
        self.session = None;
        self.current = Snapshot::default();
    }
}

impl Drop for MediaMonitor {
    fn drop(&mut self) {
        self.clear();
    }
}

fn same_route(a: &AudioMix, b: &AudioMix) -> bool {
    a.device == b.device
        && a.channels == b.channels
        && a.matrix == b.matrix
        && a.mute == b.mute
        && a.solo == b.solo
        && a.fade_ms == b.fade_ms
        && a.delay_ms == b.delay_ms
}

impl Session {
    fn start(ctx: &egui::Context, asset: &MediaAsset, mix: &AudioMix) -> Self {
        let (controls, input) = mpsc::sync_channel(TRANSPORT_QUEUE_CAPACITY);
        let (cancel, stopped) = mpsc::channel();
        let latest = Arc::new(Mutex::new(Snapshot::default()));
        let out = latest.clone();
        let source = asset.clone();
        let mut output = mix.clone();
        if asset.kind != MediaKind::Audio {
            output.fade_ms = 0;
        }
        let viewport = ctx.viewport_id();
        let ctx = ctx.clone();
        let start = thread::Builder::new()
            .name("inspector-media".into())
            .spawn(move || {
                let repaint = || ctx.request_repaint_of(viewport);
                if let Err(error) = monitor(&source, &output, input, stopped, &out, repaint) {
                    out.lock().unwrap().status = TransportStatus {
                        error: Some(error.to_string()),
                        ..Default::default()
                    };
                    repaint();
                }
            });
        if let Err(error) = start {
            latest.lock().unwrap().status.error = Some(error.to_string());
        }
        Self {
            asset: asset.clone(),
            mix: mix.clone(),
            controls,
            latest,
            _cancel: cancel,
        }
    }
}

fn monitor(
    asset: &MediaAsset,
    mix: &AudioMix,
    input: mpsc::Receiver<Control>,
    stopped: mpsc::Receiver<()>,
    out: &Mutex<Snapshot>,
    repaint: impl Fn(),
) -> Result<()> {
    if stopped.try_recv() != Err(mpsc::TryRecvError::Empty) {
        return Ok(());
    }
    let mut decoder = Decoder::spawn(&asset.path, Some((input, asset, mix)))?;
    let mut reader = None;
    let mut spare = Vec::new();
    let mut current = Snapshot::default();
    loop {
        let mut changed = false;
        if let Some(telemetry) = decoder.poll()?
            && (current.status != telemetry.status
                || current.source_peak_db != telemetry.source_peak_db
                || current.source_channels != telemetry.source_channels
                || current.raw_duration != telemetry.raw_duration_seconds)
        {
            current.status = telemetry.status;
            current.source_channels = telemetry.source_channels;
            current.source_peak_db = telemetry.source_peak_db;
            current.raw_duration = telemetry.raw_duration_seconds;
            changed = true;
        }
        if asset.kind == MediaKind::Video {
            if reader.is_none() {
                reader = FrameReader::open(&decoder.path).ok();
            }
            if let Some(reader) = reader.as_mut()
                && let Some(mut frame) = reader.latest_reusing(&mut spare)?
            {
                current.size = Some([frame.width, frame.height]);
                current.frame = Some(Arc::new(preview(&mut frame)?));
                spare = frame.data;
                changed = true;
            }
        }
        if changed {
            out.lock().unwrap().clone_from(&current);
            repaint();
        }
        if stopped.recv_timeout(TICK) != Err(mpsc::RecvTimeoutError::Timeout) {
            return Ok(());
        }
    }
}

fn preview(frame: &mut Frame) -> Result<RgbaImage> {
    let (w, h) = (frame.width, frame.height);
    let scale = (1280.0 / f64::from(w)).min(720.0 / f64::from(h)).min(1.0);
    let dimension = |v| (f64::from(v) * scale).round().max(1.) as u32;
    let (width, height) = (dimension(w), dimension(h));
    let pixels = if scale == 1. && frame.format.layout == Layout::Rgba {
        std::mem::take(&mut frame.data)
    } else {
        frame.preview(width, height)
    };
    RgbaImage::from_raw(width, height, pixels).context("Invalid preview frame")
}

// Only a supervisor thread owns this guard. Neither a full stdin pipe nor
// a decoder hung before its first status can prevent cancellation and reaping.
struct Decoder {
    child: Child,
    statuses: mpsc::Receiver<Telemetry>,
    deadline: Instant,
    path: PathBuf,
    _directory: tempfile::TempDir,
}

impl Decoder {
    fn spawn(
        path: &str,
        input: Option<(mpsc::Receiver<Control>, &MediaAsset, &AudioMix)>,
    ) -> Result<Self> {
        let exe = std::env::current_exe()?.with_file_name(format!(
            "presenter-media-worker{}",
            std::env::consts::EXE_SUFFIX
        ));
        #[cfg(test)]
        let exe = std::env::var_os("EKKYA_MONITOR_WORKER")
            .map(PathBuf::from)
            .unwrap_or(exe);
        let directory = tempfile::Builder::new()
            .prefix("ekkya-monitor-")
            .tempdir()?;
        let mapping = directory.path().join("preview.rgba");
        let mut command = Command::new(exe);
        command
            .args(["--parented", "--paused", "--mmap"])
            .arg(&mapping)
            .arg("--file")
            .arg(path)
            .env_remove("EKKYA_HD_PROJECTION")
            .env("EKKYA_FORCE_RGBA", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some((_, asset, mix)) = &input {
            command
                .arg("--inspector")
                .arg("--audio-mix")
                .arg(serde_json::to_string(mix)?)
                .arg("--clip")
                .arg(serde_json::to_string(&asset.presentation)?);
            if asset.looping {
                command.arg("--loop");
            }
        }
        if input.as_ref().is_none_or(|(_, asset, _)| asset.muted) {
            command.arg("--mute");
        } else if std::env::var_os("EKKYA_TEST_SILENT").is_some() {
            command.arg("--silent-output");
        }
        let plugins = std::env::var_os("PRESENTER_GST_PLUGIN_PATH").map(PathBuf::from);
        presenter_media::configure_decoder(&mut command, plugins.as_deref())?;
        let (output, statuses) = mpsc::sync_channel(2);
        let mut decoder = Self {
            child: command.spawn().context("Could not start preview decoder")?,
            statuses,
            deadline: Instant::now() + STARTUP_TIMEOUT,
            path: mapping,
            _directory: directory,
        };
        if let Some((input, _, _)) = input {
            let mut stdin = decoder
                .child
                .stdin
                .take()
                .context("Missing preview control pipe")?;
            thread::Builder::new()
                .name("inspector-control".into())
                .spawn(move || {
                    for action in input {
                        if serde_json::to_writer(&mut stdin, &action).is_err()
                            || stdin.write_all(b"\n").is_err()
                        {
                            break;
                        }
                    }
                })?;
        }
        let stdout = decoder
            .child
            .stdout
            .take()
            .context("Missing preview status pipe")?;
        thread::Builder::new()
            .name("inspector-status".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                let mut line = Vec::new();
                loop {
                    line.clear();
                    if reader
                        .by_ref()
                        .take((MAX_TRANSPORT_LINE + 1) as u64)
                        .read_until(b'\n', &mut line)
                        .is_err()
                        || line.len() > MAX_TRANSPORT_LINE
                        || !line.ends_with(b"\n")
                    {
                        break;
                    }
                    if let Ok(status) = serde_json::from_slice(&line)
                        && output.send(status).is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(decoder)
    }

    fn poll(&mut self) -> Result<Option<Telemetry>> {
        if let Some(status) = self.statuses.try_iter().last() {
            self.deadline = Instant::now() + STATUS_TIMEOUT;
            return Ok(Some(status));
        }
        if let Some(exit) = self.child.try_wait()? {
            bail!("Preview decoder exited ({exit})");
        }
        ensure!(Instant::now() < self.deadline, "Preview decoder timed out");
        Ok(None)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// One finite batch per sort request, with at most one silent decoder at a time.
// Dropping the batch or starting another one retires its private result channel.
#[derive(Default)]
pub(crate) struct MediaDurations {
    pending: Option<Batch>,
    seconds: HashMap<String, f64>,
}

struct Batch {
    _cancel: mpsc::Sender<()>,
    result: mpsc::Receiver<HashMap<String, f64>>,
}

impl MediaDurations {
    pub(crate) fn start(&mut self, ctx: &egui::Context, assets: &[MediaAsset]) {
        self.clear();
        let mut paths = assets
            .iter()
            .filter(|a| a.kind != MediaKind::Image)
            .map(|a| a.path.clone())
            .collect::<Vec<_>>();
        paths.sort_unstable();
        paths.dedup();
        if paths.is_empty() {
            return;
        }
        let (cancel, stopped) = mpsc::channel();
        let (done, result) = mpsc::sync_channel(1);
        let viewport = ctx.viewport_id();
        let ctx = ctx.clone();
        let start = thread::Builder::new()
            .name("media-durations".into())
            .spawn(move || {
                let mut seconds = HashMap::new();
                for path in paths {
                    if stopped.try_recv() != Err(mpsc::TryRecvError::Empty) {
                        return;
                    }
                    if let Ok(duration) = probe(&path, &stopped) {
                        seconds.insert(path, duration);
                    }
                }
                if done.send(seconds).is_ok() {
                    ctx.request_repaint_of(viewport);
                }
            });
        if start.is_ok() {
            self.pending = Some(Batch {
                _cancel: cancel,
                result,
            });
        }
    }

    pub(crate) fn poll(&mut self) {
        if let Some(batch) = &self.pending {
            match batch.result.try_recv() {
                Ok(seconds) => self.seconds = seconds,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
    }

    pub(crate) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn raw_seconds(&self, asset: &MediaAsset) -> Option<f64> {
        self.seconds.get(&asset.path).copied()
    }

    pub(crate) fn seconds(&self, asset: &MediaAsset) -> Option<f64> {
        let raw = self.raw_seconds(asset)?;
        let clip = asset.presentation;
        let start = f64::from(clip.in_ms) / 1000.;
        let end = clip.out_ms.map_or(raw, |t| raw.min(f64::from(t) / 1000.));
        (end > start && (25..=400).contains(&clip.rate_percent))
            .then(|| (end - start) * 100. / f64::from(clip.rate_percent))
    }

    pub(crate) fn clear(&mut self) {
        self.pending = None;
        self.seconds.clear();
    }
}

fn probe(path: &str, stopped: &mpsc::Receiver<()>) -> Result<f64> {
    let mut decoder = Decoder::spawn(path, None)?;
    let mut ready = None;
    loop {
        if let Some(telemetry) = decoder.poll()? {
            if let Some(duration) = telemetry.status.duration_seconds
                && duration.is_finite()
                && duration > 0.
            {
                return Ok(duration);
            }
            if ready.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(3) {
                break;
            }
        }
        if stopped.recv_timeout(TICK) != Err(mpsc::RecvTimeoutError::Timeout) {
            break;
        }
    }
    bail!("Duration unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_preserves_alpha_and_bounds_both_dimensions() {
        for (w, h, target) in [(8, 7, (8, 7)), (1440, 9, (1280, 8)), (20, 1440, (10, 720))] {
            let mut frame = Frame {
                stream_id: 0,
                format: Default::default(),
                sequence: 1,
                width: w,
                height: h,
                timestamp_ns: 0,
                data: [1, 2, 3, 127].repeat((w * h) as usize),
            };
            let image = preview(&mut frame).unwrap();
            assert_eq!(image.dimensions(), target);
            assert!(image.pixels().all(|p| p.0 == [1, 2, 3, 127]));
        }
    }

    fn until(mut predicate: impl FnMut() -> bool) {
        let start = Instant::now();
        while !predicate() {
            assert!(start.elapsed() < STARTUP_TIMEOUT + Duration::from_secs(2));
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn only_changes_to_the_route_require_a_new_sink() {
        let mix = AudioMix::default();
        let mut edited = mix.clone();
        edited.gain_db = -17.5;
        assert!(same_route(&mix, &edited));
        edited.mute[1] = true;
        assert!(!same_route(&mix, &edited));
        edited.mute[1] = false;
        edited.device = Some("synthetic-device".into());
        assert!(!same_route(&mix, &edited));
    }

    #[test]
    #[ignore = "requires the generated sine wave and silent output in verify_media_monitor.sh"]
    fn clip_gain_and_inspector_gain_change_without_restarting_playback() {
        assert_eq!(std::env::var("EKKYA_TEST_SILENT").as_deref(), Ok("1"));
        let root = PathBuf::from(std::env::var_os("EKKYA_MONITOR_FIXTURES").unwrap());
        let first = MediaAsset {
            markers: Vec::new(),
            id: "quiet".into(),
            name: "Quiet".into(),
            path: root.join("clip.wav").to_string_lossy().into_owned(),
            kind: MediaKind::Audio,
            muted: false,
            looping: true,
            presentation: MediaPresentation {
                gain_db: -6,
                ..Default::default()
            },
        };
        let mut other = first.clone();
        other.id = "loud".into();
        other.presentation.gain_db = 6;
        let mut mix = AudioMix {
            device: Some("synthetic-output".into()),
            gain_db: -3.,
            mute: vec![false, true],
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut player = MediaMonitor::default();
        player.update(&ctx, &first, &mix);
        let initial = Arc::downgrade(&player.session.as_ref().unwrap().latest);
        player.command(TransportAction::Play);
        // The generated sine has a peak of 1/8 full scale, or -18.06 dBFS.
        let mut check = |asset: &MediaAsset, mix: &AudioMix, expected: f64| {
            until(|| {
                player.update(&ctx, asset, mix);
                let status = player.status();
                assert!(status.error.is_none(), "{status:?}");
                status.playing
                    && player.source_channels() == Some(1)
                    && matches!(player.source_peak_db(), [raw] if (*raw + 18.06).abs() < 0.5)
                    && matches!(status.audio_peak_db.as_slice(),
                    [left, right] if (*left - expected).abs() < 0.5 && *right < -100.)
            });
            assert!(Arc::ptr_eq(
                &initial.upgrade().unwrap(),
                &player.session.as_ref().unwrap().latest
            ));
        };
        check(&first, &mix, -27.06);
        check(&other, &mix, -15.06);
        mix.gain_db = -9.;
        check(&other, &mix, -21.06);
        other.presentation.audio.channels[0].gain_db = 12;
        check(&other, &mix, -9.06);
        other.presentation.audio.channels[0].muted = true;
        check(&other, &mix, -120.);
        mix.gain_db = -3.;
        check(&first, &mix, -27.06);
        player.command(TransportAction::Pause);
        until(|| {
            player.update(&ctx, &first, &mix);
            !player.status().playing
        });
        assert!(player.source_peak_db().is_empty());
        assert!(player.status().audio_peak_db.is_empty());
        assert_eq!(first.presentation.gain_db, -6);
        assert_eq!(other.presentation.gain_db, 6);
        drop(player);
        until(|| initial.upgrade().is_none());
    }

    // Point EKKYA_MONITOR_WORKER at a built presenter-media-worker. Supply a 4 s
    // moving 1920x1080 clip.mp4 and a 3 s non-silent clip.wav in this directory.
    #[test]
    #[ignore = "requires EKKYA_MONITOR_FIXTURES, EKKYA_TEST_SILENT=1 and the media worker"]
    fn isolated_decoder_transport_and_batch() {
        assert_eq!(std::env::var("EKKYA_TEST_SILENT").as_deref(), Ok("1"));
        let root = PathBuf::from(std::env::var_os("EKKYA_MONITOR_FIXTURES").unwrap());
        let asset = |name: &str, kind| MediaAsset {
            markers: Vec::new(),
            id: name.into(),
            name: name.into(),
            path: root.join(name).to_string_lossy().into_owned(),
            muted: kind == MediaKind::Video,
            looping: false,
            kind,
            presentation: Default::default(),
        };
        let mut video = asset("clip.mp4", MediaKind::Video);
        let mut audio = asset("clip.wav", MediaKind::Audio);
        audio.presentation.in_ms = 500;
        audio.presentation.out_ms = Some(2500);
        audio.presentation.rate_percent = 200;
        let bad = asset("missing.wav", MediaKind::Audio);
        let ctx = egui::Context::default();
        let mut player = MediaMonitor::default();
        let mix = AudioMix::default();
        let wait = |player: &mut MediaMonitor,
                    asset: &MediaAsset,
                    ready: &dyn Fn(&MediaMonitor) -> bool| {
            until(|| {
                player.update(&ctx, asset, &mix);
                assert!(player.status().error.is_none(), "{:?}", player.status());
                ready(player)
            });
        };
        wait(&mut player, &video, &|p| {
            p.status().available && p.frame().is_some()
        });
        assert!(!player.status().playing);
        assert_eq!(player.status().duration_seconds, Some(4.));
        assert_eq!(player.size(), Some([1920, 1080]));
        let first = player.frame().unwrap().clone();
        assert_eq!(first.dimensions(), (1280, 720));
        player.command(TransportAction::Seek { seconds: 2. });
        wait(&mut player, &video, &|p| {
            (p.status().position_seconds - 2.).abs() < 0.05 && p.frame() != Some(&first)
        });
        assert!(!player.status().playing);
        let second = player.frame().unwrap().clone();
        video.presentation.flip_x = true;
        player.update(&ctx, &video, &mix);
        assert!(Arc::ptr_eq(&second, player.frame().unwrap()));
        let session = Arc::downgrade(&player.session.as_ref().unwrap().latest);
        video.presentation.in_ms = 1000;
        video.presentation.out_ms = Some(3000);
        video.presentation.rate_percent = 200;
        wait(&mut player, &video, &|p| {
            p.status().duration_seconds == Some(1.)
                && (p.status().position_seconds - 0.5).abs() < 0.05
        });
        assert_eq!(player.raw_duration(), Some(4.));
        video.presentation.rate_percent = 50;
        wait(&mut player, &video, &|p| {
            p.status().duration_seconds == Some(4.)
                && (p.status().position_seconds - 2.).abs() < 0.05
        });
        assert!(!player.status().playing);
        assert!(Arc::ptr_eq(
            &session.upgrade().unwrap(),
            &player.session.as_ref().unwrap().latest
        ));
        player.command(TransportAction::Play);
        wait(&mut player, &video, &|p| {
            p.status().playing && p.status().position_seconds > 2.2
        });
        player.command(TransportAction::Pause);
        wait(&mut player, &video, &|p| !p.status().playing);
        player.command(TransportAction::Seek { seconds: 0. });
        wait(&mut player, &video, &|p| p.status().position_seconds < 0.05);

        // Starting a new trimmed clip must suppress the file's frame zero.
        player.clear();
        video.presentation.in_ms = 2000;
        wait(&mut player, &video, &|p| p.frame().is_some());
        assert!(player.frame() == Some(&second));

        let old = Arc::downgrade(&player.session.as_ref().unwrap().latest);
        player.update(&ctx, &audio, &mix);
        assert!(player.frame().is_none() && player.size().is_none());
        assert!(!player.status().playing);
        assert_eq!(player.status().media_id, Some(audio.id.clone()));
        until(|| old.upgrade().is_none());
        wait(&mut player, &audio, &|p| {
            p.status().available && p.status().has_audio
        });
        assert!(player.status().audio_peak_db.is_empty());
        assert_eq!(player.status().duration_seconds, Some(1.));
        assert_eq!(player.raw_duration(), Some(3.));
        player.command(TransportAction::Play);
        wait(&mut player, &audio, &|p| {
            p.status().playing && !p.status().audio_peak_db.is_empty()
        });

        let mut durations = MediaDurations::default();
        durations.start(
            &ctx,
            &[video.clone(), bad.clone(), audio.clone(), video.clone()],
        );
        assert!(durations.pending());
        until(|| {
            durations.poll();
            !durations.pending()
        });
        assert_eq!(durations.raw_seconds(&audio), Some(3.));
        assert_eq!(durations.raw_seconds(&video), Some(4.));
        assert_eq!(durations.seconds(&audio), Some(1.));
        assert_eq!(durations.seconds(&video), Some(2.));
        assert_eq!(durations.seconds(&bad), None);
        durations.start(&ctx, std::slice::from_ref(&video));
        durations.clear();
        assert!(!durations.pending() && durations.seconds(&video).is_none());

        let supervisor = Arc::downgrade(&player.session.as_ref().unwrap().latest);
        drop(player);
        until(|| supervisor.upgrade().is_none());

        let mut invalid = MediaMonitor::default();
        until(|| {
            invalid.update(&ctx, &bad, &mix);
            invalid.status().error.is_some()
        });
        assert!(!invalid.status().available);
        invalid.clear();
        assert_eq!(*invalid.status(), TransportStatus::default());
    }
}
