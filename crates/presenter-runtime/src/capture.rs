//! Record a logical output with the same wgpu paint routines used by the
//! projector. A dedicated renderer and encoder keep all readback, network I/O
//! and encoding off the presentation thread. No desktop or microphone access.
use super::*;
use eframe::egui_wgpu::{self as gpu, wgpu};
use presenter_media::capture::{CaptureRequest, CaptureSpec, Destination, ENCODER_READY, samples};
use std::{
    collections::VecDeque,
    io::{Read, Write},
    path::Path,
    process::{Child, Command as Process, Stdio},
    sync::mpsc,
    thread,
};

struct Stage {
    ctx: egui::Context,
    state: gpu::RenderState,
    paint: PaintState,
    uploads: [Option<video::Upload>; 2],
    target: wgpu::Texture,
    output: wgpu::TextureView,
    read: wgpu::Buffer,
    size: [u32; 2],
    stride: u32,
    post: Option<calibration::Post>,
}
impl Stage {
    fn renderer() -> Result<gpu::RenderState> {
        let create = |config: gpu::WgpuConfiguration| {
            let instance = pollster::block_on(config.wgpu_setup.new_instance());
            pollster::block_on(gpu::RenderState::create(
                &config,
                &instance,
                None,
                Default::default(),
            ))
        };
        let result = create(gpu::WgpuConfiguration::default());
        // On Linux the headless GL adapter can fail to open a device even
        // when Vulkan software rendering is available. Retry only on device
        // creation failure, without changing the viewer or explicit choices.
        #[cfg(target_os = "linux")]
        if let Err(error @ gpu::WgpuError::RequestDeviceError(_)) = &result
            && std::env::var_os("WGPU_BACKEND").is_none()
        {
            let mut fallback = gpu::WgpuConfiguration::default();
            if let gpu::WgpuSetup::CreateNew(setup) = &mut fallback.wgpu_setup {
                setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
                let state = create(fallback).with_context(|| {
                    format!("Recorder device failed ({error}), Vulkan retry failed")
                })?;
                let _ = writeln!(
                    std::io::stderr(),
                    "Recorder device failed ({error}), using Vulkan on {}",
                    state.adapter.get_info().name
                );
                return Ok(state);
            }
        }
        Ok(result?)
    }

    fn new(size: [u32; 2]) -> Result<Self> {
        let state = Self::renderer()?;
        anyhow::ensure!(
            state.target_format == wgpu::TextureFormat::Rgba8Unorm,
            "Unsupported recorder framebuffer"
        );
        let [width, height] = size;
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let target = state.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Ekkya logical capture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let output = target.create_view(&Default::default());
        let read = state.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Recorder readback"),
            size: u64::from(height) * u64::from(stride),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Ok(Self {
            ctx: egui::Context::default(),
            state,
            paint: PaintState::default(),
            uploads: [None, None],
            target,
            output,
            read,
            size,
            stride,
            post: None,
        })
    }
    fn draw(
        &mut self,
        show: &SharedShow,
        spec: &CaptureSpec,
        mut live: LiveState,
    ) -> Result<Vec<u8>> {
        let mut output = live
            .outputs
            .iter()
            .find(|o| o.id == spec.source)
            .context("Recording source removed")?
            .clone();
        // Record the complete logical screen before tiling it across devices.
        if output.device_count() > 1 || output.calibration.target.is_some() {
            let [w, h] = output.logical_size();
            output.width = w;
            output.height = h;
            output.calibration = Calibration {
                background: output.calibration.background,
                ..Default::default()
            };
            output.routing = Default::default();
        }
        let (ws, fonts) = {
            let state = show.inner.lock().unwrap_or_else(|e| e.into_inner());
            (state.workspace.clone(), state.fonts.clone())
        };
        self.paint.renderer.set_workspace_fonts(fonts);
        if output.role == ScreenRole::Audience && (live.current.is_some() || output.mask.is_some())
        {
            ws.compose_look(&mut live, &output);
        }
        if output.role == ScreenRole::Audience || stage_uses_screens(&live, &output) {
            for (index, slot, media, fade) in [
                (0, &show.latest_frame, &live.media, live.media_transition_ms),
                (1, &show.announcement_frame, &live.announcement_media, 0),
            ] {
                let latest = slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let (Some(frame), Some(_)) = (latest, media) {
                    video::Upload::update(
                        &mut self.uploads[index],
                        &self.state,
                        &frame.pixels,
                        frame.presentation,
                        fade,
                    );
                } else {
                    self.uploads[index] = None;
                }
            }
        }
        let [w, h] = self.size;
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w as f32, h as f32));
        let input = egui::RawInput {
            screen_rect: Some(rect),
            max_texture_side: Some(self.state.device.limits().max_texture_dimension_2d as usize),
            ..Default::default()
        };
        let mut frame = self.ctx.run_ui(input, |ui| {
            ui.painter().rect_filled(rect, 0., Color32::BLACK);
            match output.role {
                ScreenRole::Audience => self.paint.audience(ui, &live, &output, &self.uploads),
                ScreenRole::Stage => {
                    self.paint
                        .stage(ui, &live, &output, &ws, &live.outputs, &self.uploads)
                }
            }
            if live.test.matches(&output) && (live.test.shown || live.test.identify) {
                self.paint.renderer.test_card(
                    ui,
                    fit_rect(rect, output.width as f32, output.height as f32),
                    &live.test,
                    &output,
                    ui.input(|i| i.time as f32),
                );
            }
        });
        let mut shapes = self.ctx.tessellate(frame.shapes, frame.pixels_per_point);
        let state = &self.state;
        if calibration::enabled(&output.calibration) {
            let delay = output.calibration.delay_frames;
            anyhow::ensure!(
                (u64::from(delay) + 2) * u64::from(w) * u64::from(h) * 4 <= 384 * 1024 * 1024,
                "Capture delay exceeds frame budget"
            );
            if self
                .post
                .as_ref()
                .is_none_or(|p| !p.matches(self.size, delay))
            {
                self.post = Some(calibration::Post::new(state.clone(), self.size, delay));
            }
            if let Some(post) = &mut self.post {
                shapes = post.apply(&output, &shapes, &mut frame.textures_delta);
            }
        } else {
            self.post = None;
        }
        let mut encoder = state.device.create_command_encoder(&Default::default());
        let screen = gpu::ScreenDescriptor {
            size_in_pixels: self.size,
            pixels_per_point: 1.,
        };
        let mut renderer = state.renderer.write();
        for (id, updates) in frame.textures_delta.set.drain() {
            for change in updates {
                renderer.update_texture(&state.device, &state.queue, id, &change);
            }
        }
        let commands =
            renderer.update_buffers(&state.device, &state.queue, &mut encoder, &shapes, &screen);
        {
            let mut pass = calibration::target(&mut encoder, &self.output).forget_lifetime();
            renderer.render(&mut pass, &shapes, &screen);
        }
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: Some(h),
                },
            },
            self.target.size(),
        );
        let submission = state
            .queue
            .submit(commands.into_iter().chain([encoder.finish()]));
        for id in &frame.textures_delta.free {
            renderer.free_texture(id);
        }
        drop(renderer);
        let (tx, rx) = mpsc::sync_channel(1);
        self.read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.try_send(r);
            });
        state.device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(4)),
        })?;
        rx.recv_timeout(Duration::from_secs(1))??;
        let data = self.read.slice(..).get_mapped_range()?;
        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
        for row in data.chunks_exact(self.stride as usize) {
            bytes.extend_from_slice(&row[..(w * 4) as usize]);
        }
        drop(data);
        self.read.unmap();
        Ok(bytes)
    }
}

#[derive(Default)]
struct Mixer {
    pending: [VecDeque<f32>; 3],
}
impl Mixer {
    fn frame(&mut self, show: &SharedShow, spec: &CaptureSpec, n: u64) -> Vec<u8> {
        let count = samples(n, spec.fps);
        let mut mixed = vec![0f32; count * 2];
        for (ring, queue) in show.recording.audio.iter().zip(&mut self.pending) {
            if let Ok(mut ring) = ring.try_lock() {
                if let Some(reader) = ring.as_mut() {
                    queue.extend(reader.drain());
                } else {
                    queue.clear();
                }
            }
            if queue.len() > 24000 {
                queue.drain(..queue.len() - count * 2);
            }
            for v in &mut mixed {
                *v += queue.pop_front().unwrap_or(0.);
            }
        }
        let mut bytes = Vec::with_capacity(count * 8);
        for &[left, right] in mixed.as_chunks::<2>().0 {
            for (&a, &b) in spec.audio[0].iter().zip(&spec.audio[1]) {
                let value = if a { left } else { 0. } + if b { right } else { 0. };
                bytes.extend_from_slice(&value.clamp(-1., 1.).to_le_bytes());
            }
        }
        bytes
    }
}
struct Packet {
    frame: Option<Vec<u8>>,
    pcm: Vec<u8>,
}
// GStreamer discovery and loading the worker on a cold machine can take
// longer than the in-flight frame budget. Do not accumulate any video or
// audio debt during startup. Stop must also work if the child never reads.
fn wait_for_encoder(
    ready: mpsc::Receiver<u8>,
    stopping: impl Fn() -> bool,
    budget: Duration,
) -> Result<bool> {
    let start = Instant::now();
    loop {
        if stopping() {
            return Ok(false);
        }
        let left = budget.saturating_sub(start.elapsed());
        anyhow::ensure!(!left.is_zero(), "Encoder startup timed out");
        match ready.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(ENCODER_READY) => return Ok(!stopping()),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => bail!("Encoder could not start"),
        }
    }
}
fn finish(child: &mut Child) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(13);
    loop {
        if let Some(exit) = child.try_wait()? {
            anyhow::ensure!(
                exit.success(),
                "Encoder failed. Check the selected codec, output directory or stream endpoint."
            );
            return Ok(());
        }
        if Instant::now() >= until {
            bail!("Encoder did not finalize in time");
        }
        thread::sleep(Duration::from_millis(15));
    }
}

// Decouple GPU readback from the audio and encoder clock. The clock requests
// one image at a time. While that image is rendering it can send a repeat
// with fresh PCM on each tick without building up a queue of stale images.
fn render_frames(
    show: &SharedShow,
    spec: &CaptureSpec,
    ticks: mpsc::Receiver<()>,
    images: &mpsc::SyncSender<Result<Option<Vec<u8>>>>,
) -> Result<()> {
    let mut surface = Stage::new([spec.width, spec.height])?;
    let mut last = None;
    let mut last_clock = None;
    while ticks.recv().is_ok() {
        let live = show.snapshot();
        let output = live
            .outputs
            .iter()
            .find(|o| o.id == spec.source)
            .context("Recording source removed")?;
        let stage = output.role == ScreenRole::Stage;
        let preview = stage_uses_screens(&live, output);
        let now = chrono::Local::now().timestamp();
        // Image decoding is asynchronous. A revision may reach us before
        // the pixels do, so a new still frame also invalidates a repeat.
        let fresh = |index: usize, slot: &presenter_runtime::FrameSlot| {
            let latest = slot.lock().unwrap_or_else(|e| e.into_inner());
            latest.as_ref().is_some_and(|image| {
                surface.uploads[index]
                    .as_ref()
                    .is_none_or(|upload| !upload.last.ptr_eq(&Arc::downgrade(&image.pixels)))
            })
        };
        let dynamic = ((!stage || preview)
            && (live
                .media
                .as_ref()
                .is_some_and(|m| m.kind == MediaKind::Video)
                || live
                    .announcement_media
                    .as_ref()
                    .is_some_and(|m| m.kind == MediaKind::Video)
                || live.media.is_some() && fresh(0, &show.latest_frame)
                || live.announcement_media.is_some() && fresh(1, &show.announcement_frame)))
            || live.test.shown && live.test.pattern.animated()
            || live.timers.iter().any(|t| t.running)
            || live.prop_animating()
            || stage && last_clock != Some(now)
            || preview && surface.paint.screens.values().any(PaintState::animating)
            || !stage
                && (surface.paint.animating()
                    || surface.paint.previous.is_some()
                    || surface.paint.look.start.is_some())
            || stage && live.video_remaining_seconds.is_some();
        let changed = last != Some(live.revision);
        last = Some(live.revision);
        last_clock = Some(now);

        let frame = if changed || dynamic {
            Some(surface.draw(show, spec, live)?)
        } else {
            None
        };
        if images.send(Ok(frame)).is_err() {
            break;
        }
    }
    Ok(())
}

fn capture_frames(
    show: &SharedShow,
    spec: &CaptureSpec,
    tx: &mpsc::SyncSender<Packet>,
    ticks: mpsc::SyncSender<()>,
    images: mpsc::Receiver<Result<Option<Vec<u8>>>>,
) -> Result<()> {
    let stopping =
        || show.recording.stopping.load(Ordering::Acquire) || show.shutdown.load(Ordering::Acquire);
    let mut mixer = Mixer::default();
    let mut n = 0;
    let mut repeated = 0;
    let mut start = Instant::now();
    let mut pending_since = None;
    while !stopping() {
        if pending_since.is_none() {
            ticks.send(()).context("Capture renderer stopped")?;
            pending_since = Some(Instant::now());
        }
        let next = start + Duration::from_secs_f64(n as f64 / spec.fps as f64);
        let budget = if n == 0 {
            Duration::from_millis(50)
        } else {
            next.saturating_duration_since(Instant::now())
        };
        let mut image = match images.recv_timeout(budget) {
            Ok(result) => {
                pending_since = None;
                result?
            }
            Err(mpsc::RecvTimeoutError::Timeout) if n == 0 => {
                anyhow::ensure!(
                    start.elapsed() < Duration::from_secs(15),
                    "Capture renderer startup timed out"
                );
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if pending_since.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) {
                    bail!("Capture renderer stopped");
                }
                None
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Capture renderer stopped"),
        };
        if n == 0 {
            anyhow::ensure!(image.is_some(), "No source frame was received");
            start = Instant::now();
        } else {
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        if stopping() {
            break;
        }
        let deadline = if n == 0 {
            0
        } else {
            (start.elapsed().as_secs_f64() * spec.fps as f64).floor() as u64
        };
        // A temporary burst of CPU load can delay several seconds of video.
        // Allow a progressing encoder to catch up with explicit repeats. The
        // per-packet deadline below still detects a blocked pipe separately.
        if deadline > n + u64::from(spec.fps) * 10 {
            bail!("Encoder is not keeping up");
        }
        while n <= deadline {
            if stopping() {
                return Ok(());
            }
            let frame = if n == deadline { image.take() } else { None };
            if frame.is_none() {
                repeated += 1;
            }
            let mut packet = Packet {
                frame,
                pcm: mixer.frame(show, spec, n),
            };
            let queued_at = Instant::now();
            loop {
                match tx.try_send(packet) {
                    Ok(()) => break,
                    Err(mpsc::TrySendError::Disconnected(_)) => {
                        bail!("Encoder stopped accepting frames")
                    }
                    Err(mpsc::TrySendError::Full(p)) => {
                        if queued_at.elapsed() > Duration::from_secs(3) {
                            bail!("Encoder is not keeping up");
                        }
                        packet = p;
                        thread::sleep(Duration::from_millis(3));
                    }
                }
            }
            n += 1;
            let mut status = show
                .recording
                .status
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            status.frames = n;
            status.repeated = repeated;
        }
    }
    Ok(())
}
fn record(
    show: &SharedShow,
    request: CaptureRequest,
    worker: &Path,
    plugins: Option<&Path>,
) -> Result<Option<PathBuf>> {
    let spec = &request.spec;
    let video = if spec.target == Destination::Disk || spec.local_copy {
        Some(
            tempfile::Builder::new()
                .prefix(".ekkya-")
                .suffix(".part")
                .tempfile_in(&spec.directory)?,
        )
    } else {
        None
    };
    let path = video.as_ref().map(|temp| temp.path().to_owned());
    let header = serde_json::to_vec(&(&request, &path))?;
    let mut cmd = Process::new(worker);
    cmd.arg("--encode-ready")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    presenter_media::configure_decoder(&mut cmd, plugins)?;
    let mut child = cmd.spawn()?;
    let mut input = child.stdin.take().context("No encoder stdin")?;
    let mut output = child.stdout.take().context("No encoder stdout")?;
    let (signal, ready) = mpsc::sync_channel(1);
    let (tx, rx) = mpsc::sync_channel::<Packet>(2);
    let writer = thread::spawn(move || -> std::io::Result<()> {
        input.write_all(&header)?;
        input.write_all(b"\n")?;
        let mut reply = [0];
        output.read_exact(&mut reply)?;
        let _ = signal.send(reply[0]);
        drop(signal);
        for packet in rx {
            if let Some(image) = packet.frame {
                input.write_all(&[1])?;
                input.write_all(&image)?;
            } else {
                input.write_all(&[2])?;
            }
            input.write_all(&packet.pcm)?;
        }
        input.write_all(&[0])
    });
    let run = (|| -> Result<()> {
        let stopping = || {
            show.recording.stopping.load(Ordering::Acquire) || show.shutdown.load(Ordering::Acquire)
        };
        if !wait_for_encoder(ready, stopping, Duration::from_secs(15))? {
            return Ok(());
        }
        thread::scope(|scope| {
            let (tick, ticks) = mpsc::sync_channel(1);
            let (images, rx) = mpsc::sync_channel(1);
            scope.spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    render_frames(show, spec, ticks, &images)
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Capture renderer stopped")));
                if let Err(error) = result {
                    let _ = images.send(Err(error));
                }
            });
            capture_frames(show, spec, &tx, tick, rx)
        })
    })();
    drop(tx);
    // If rendering was interrupted after capture began, still send EOS and
    // let the muxer finalize the existing packets. Never publish a partial
    // stream if the writer, encoder or file finalization itself failed.
    let has_frames = {
        let mut status = show
            .recording
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        status.finishing = true;
        status.frames > 0
    };
    let finalized = if has_frames {
        finish(&mut child)
    } else {
        Ok(())
    };
    if !has_frames || finalized.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let written = writer.join();
    if !has_frames {
        run?;
        return Ok(None);
    }
    finalized?;
    written.map_err(|_| anyhow::anyhow!("Capture writer stopped"))??;
    let Some(file) = video else {
        run?;
        return Ok(None);
    };
    anyhow::ensure!(file.as_file().metadata()?.len() > 0, "No video recorded");
    file.as_file().sync_all()?;
    let dest = spec.directory.join(format!(
        "Ekkya-{}-{}.{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        &new_id()[..8],
        spec.codec.extension()
    ));
    file.persist_noclobber(&dest).map_err(|e| e.error)?;
    if let Err(error) = run {
        show.recording
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .path = Some(dest);
        return Err(error);
    }
    Ok(Some(dest))
}
pub(crate) fn spawn(
    show: SharedShow,
    worker: PathBuf,
    plugins: Option<PathBuf>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !show.shutdown.load(Ordering::Acquire) {
            let req = show
                .recording
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(request) = req {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    record(&show, request, &worker, plugins.as_deref())
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Capture renderer stopped")));
                let mut status = show
                    .recording
                    .status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                status.running = false;
                status.finishing = false;
                match result {
                    Ok(path) => status.path = path,
                    Err(e) => status.error = Some(e.to_string()),
                }
            } else {
                thread::sleep(Duration::from_millis(50));
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_render_repeats_video_with_new_pcm_and_recovers_without_a_frame_backlog() {
        let show = SharedShow::new(None).unwrap();
        let spec = CaptureSpec {
            fps: 30,
            ..Default::default()
        };
        let (ticks, requests) = mpsc::sync_channel(1);
        let (ready, images) = mpsc::sync_channel(1);
        let (writer, packets) = mpsc::sync_channel(2);
        thread::scope(|scope| {
            let run = scope.spawn(|| capture_frames(&show, &spec, &writer, ticks, images));
            let next = || packets.recv_timeout(Duration::from_secs(5)).unwrap();
            requests.recv_timeout(Duration::from_secs(5)).unwrap();
            ready.send(Ok(Some(vec![1]))).unwrap();
            assert_eq!(next().frame, Some(vec![1]));
            requests.recv_timeout(Duration::from_secs(5)).unwrap();
            for i in 1..=4 {
                let packet = next();
                assert!(packet.frame.is_none());
                assert_eq!(packet.pcm.len(), samples(i, spec.fps) * 8);
            }
            assert!(requests.try_recv().is_err());
            ready.send(Ok(Some(vec![2]))).unwrap();
            assert_eq!((0..60).find_map(|_| next().frame), Some(vec![2]));
            show.recording.stopping.store(true, Ordering::Release);
            run.join().unwrap().unwrap();
        });
    }

    #[test]
    fn encoder_must_confirm_readiness_before_starting_the_frame_clock() {
        let (send, ready) = mpsc::sync_channel(1);
        send.send(ENCODER_READY).unwrap();
        assert!(wait_for_encoder(ready, || false, Duration::from_secs(1)).unwrap());
        let (send, ready) = mpsc::sync_channel(1);
        send.send(0).unwrap();
        assert!(wait_for_encoder(ready, || false, Duration::from_secs(1)).is_err());
        let (send, ready) = mpsc::sync_channel(1);
        drop(send);
        assert!(wait_for_encoder(ready, || false, Duration::from_secs(1)).is_err());
    }

    #[test]
    fn pending_encoder_can_be_cancelled_and_cannot_hang_the_show() {
        let (_send, ready) = mpsc::sync_channel(1);
        assert!(!wait_for_encoder(ready, || true, Duration::from_secs(1)).unwrap());
        let (_send, ready) = mpsc::sync_channel(1);
        let error = wait_for_encoder(ready, || false, Duration::from_millis(5)).unwrap_err();
        assert_eq!(error.to_string(), "Encoder startup timed out");
    }
}
