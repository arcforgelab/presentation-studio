use anyhow::{Context, Result, bail};
use gstreamer::{self as gst, prelude::*};
use gstreamer_app::AppSink;
use gstreamer_video::{VideoFrameExt, VideoFrameRef, VideoInfo};
use presenter_media::{
    FrameWriter,
    transport::{MAX_TRANSPORT_LINE, TRANSPORT_QUEUE_CAPACITY, TransportAction, TransportStatus},
};
use std::{
    io::{BufRead, Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[path = "../clip_audio.rs"]
mod clip_audio;
#[path = "../encode.rs"]
mod encode;
#[cfg(target_os = "linux")]
#[path = "../hd_projection.rs"]
mod hd_projection;
fn audio_envelope(position: f64, remaining: f64, fade: f64, looping: bool) -> f64 {
    if fade <= 0. {
        return 1.;
    }
    let edge = if looping {
        position
    } else {
        position.min(remaining)
    };
    (edge / fade).clamp(0., 1.)
}
// Seek positions exposed to operators are elapsed playback seconds, including
// speed. GStreamer itself uses the source file's untrimmed timeline.
#[derive(Clone, Copy, serde::Deserialize)]
struct Clip {
    in_ms: u32,
    out_ms: Option<u32>,
    rate_percent: u16,
    #[serde(default)]
    gain_db: i16,
    #[serde(default)]
    audio: presenter_core::MediaAudio,
}

impl Clip {
    fn full() -> Self {
        Self {
            in_ms: 0,
            out_ms: None,
            rate_percent: 100,
            gain_db: 0,
            audio: Default::default(),
        }
    }

    fn validate(self) -> Result<()> {
        self.audio.validate().map_err(anyhow::Error::msg)?;
        if !(-60..=12).contains(&self.gain_db) {
            bail!("Invalid clip volume");
        }
        if !(25..=400).contains(&self.rate_percent) || self.out_ms.is_some_and(|t| t <= self.in_ms)
        {
            bail!("Invalid media range or playback rate");
        }
        Ok(())
    }

    fn adjusted(self) -> bool {
        self.in_ms != 0 || self.out_ms.is_some() || self.rate_percent != 100
    }

    fn start(self) -> f64 {
        f64::from(self.in_ms) / 1000.
    }

    fn rate(self) -> f64 {
        f64::from(self.rate_percent) / 100.
    }

    fn end(self, raw: Option<f64>) -> Option<f64> {
        match (raw, self.out_ms.map(|v| f64::from(v) / 1000.)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn elapsed(self, source: f64) -> f64 {
        (source - self.start()).max(0.) / self.rate()
    }

    fn duration(self, raw: Option<f64>) -> Option<f64> {
        self.end(raw).map(|end| self.elapsed(end))
    }

    fn position(self, pipeline: &gst::Pipeline) -> Option<f64> {
        pipeline
            .query_position::<gst::ClockTime>()
            .map(|t| self.elapsed(t.seconds_f64()))
    }

    fn seek(self, pipeline: &gst::Pipeline, seconds: f64, raw: Option<f64>) -> Result<f64> {
        let end = self.end(raw);
        if end.is_some_and(|stop| stop <= self.start()) {
            bail!("Media in point is beyond the end of the source");
        }
        // Leave a millisecond of source material for GoToEnd and replay.
        let last = end
            .map(|t| (t - 0.001).max(self.start()))
            .unwrap_or(f64::MAX);
        let source = (self.start() + seconds.max(0.) * self.rate()).min(last);
        pipeline.seek(
            self.rate(),
            gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
            gst::SeekType::Set,
            gst::ClockTime::from_seconds_f64(source),
            gst::SeekType::Set,
            end.map(gst::ClockTime::from_seconds_f64),
        )?;
        Ok(self.elapsed(source))
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Control {
    Transport(TransportAction),
    Edit {
        clip: Clip,
        #[serde(default)]
        output_db: Option<f32>,
    },
}

#[derive(serde::Serialize)]
struct Telemetry<'a> {
    #[serde(flatten)]
    status: &'a TransportStatus,
    // Only the decoder can distinguish a successful seek (including a
    // seek while paused) from a normal passage or an automatic wrap.
    seek_count: u64,
    loop_count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_duration_seconds: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_channels: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_peak_db: Option<&'a [f64]>,
}

fn amplitude(db: f64) -> f64 {
    10f64.powf(db / 20.)
}

fn main() -> Result<()> {
    gst::init()?;
    let mut args = std::env::args().skip(1);
    let mut mmap = None;
    let mut file = None;
    let mut thumbnail = false;
    let mut full_size = false;
    let mut frame_ms = None;
    let mut looping = false;
    let mut paused = false;
    let mut parented = false;
    let mut mute = false;
    let mut test_pattern = false;
    let mut mix = presenter_core::AudioMix::default();
    let mut tap = None;
    let mut force_silent = false;
    let mut clip = Clip::full();
    let mut inspector = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--encode" => return encode::run(false),
            "--encode-ready" => return encode::run(true),
            "--prime" => return Ok(()),
            "--audio-mix" => {
                mix = serde_json::from_str(&args.next().context("Missing audio mix")?)?;
                mix.validate().map_err(anyhow::Error::msg)?;
            }
            "--pcm" => tap = args.next().map(PathBuf::from),
            "--silent-output" => force_silent = true,
            "--mmap" => mmap = args.next().map(PathBuf::from),
            "--file" => file = args.next().map(PathBuf::from),
            "--loop" => looping = true,
            "--paused" => paused = true,
            "--inspector" => inspector = true,
            "--clip" => {
                clip = serde_json::from_str(&args.next().context("Missing media clip settings")?)?;
                clip.validate()?;
            }
            "--parented" => parented = true,
            "--mute" => mute = true,
            "--test-pattern" => test_pattern = true,
            "--thumbnail" => thumbnail = true,
            "--frame-ms" => {
                frame_ms = Some(args.next().context("Missing frame time")?.parse::<u32>()?);
            }
            "--still" => {
                thumbnail = true;
                full_size = true;
            }
            "--help" | "-h" => {
                println!(
                    "presenter-media-worker --mmap PATH (--file PATH [--loop] [--mute] [--paused] [--clip JSON] [--inspector] | --test-pattern)\npresenter-media-worker (--thumbnail | --still) --file PATH [--frame-ms MS] > preview.png"
                );
                return Ok(());
            }
            other => bail!("unknown argument: {other}"),
        }
    }
    if thumbnail {
        return thumbnail_png(
            file.context("--thumbnail requires --file")?,
            full_size,
            frame_ms.unwrap_or(clip.in_ms),
        );
    }
    let writer = Arc::new(Mutex::new(FrameWriter::create(
        mmap.context("--mmap is required")?,
    )?));
    // Let decoded NV12/I420 remain planar. RGBA is first for sources that
    // require conversion (including files with an alpha plane).
    let formats = if std::env::var_os("EKKYA_FORCE_RGBA").is_some() {
        vec!["RGBA"]
    } else {
        vec!["RGBA", "NV12", "I420"]
    };
    let sink = AppSink::builder()
        .name("frames")
        .max_buffers(2)
        .drop(true)
        .enable_last_sample(false)
        .caps(
            &gst::Caps::builder("video/x-raw")
                .field("format", gst::List::new(formats))
                .build(),
        )
        .sync(true)
        .build();
    let callback_writer = writer.clone();
    // A trimmed source needs a first preroll before GStreamer accepts its
    // initial seek. Never publish that stray frame at file time zero.
    let priming = Arc::new(std::sync::atomic::AtomicBool::new(clip.adjusted()));
    let suppress_preroll = priming.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                publish_sample(sample, &callback_writer)
            })
            .new_preroll(move |sink| {
                let sample = sink.pull_preroll().map_err(|_| gst::FlowError::Eos)?;
                if suppress_preroll.load(std::sync::atomic::Ordering::Acquire) {
                    return Ok(gst::FlowSuccess::Ok);
                }
                publish_sample(sample, &writer)
            })
            .build(),
    );

    let record_audio = tap.is_some() && !mute;
    let mut player = None;
    let mut fader = None;
    let mut trim = None;
    let mut clip_audio = None;
    let pipeline = if test_pattern {
        let pipeline = gst::Pipeline::new();
        let source = gst::ElementFactory::make("videotestsrc")
            .property("is-live", true)
            .build()?;
        let convert = gst::ElementFactory::make("videoconvert").build()?;
        pipeline.add_many([&source, &convert, sink.upcast_ref()])?;
        gst::Element::link_many([&source, &convert, sink.upcast_ref()])?;
        pipeline
    } else {
        let path = std::fs::canonicalize(file.context("--file or --test-pattern is required")?)?;
        let uri = gst::glib::filename_to_uri(&path, None)?;
        let playbin = gst::ElementFactory::make("playbin")
            .property("uri", uri.as_str())
            .property("video-sink", &sink)
            .build()?;
        // Only use VA postprocessing when the launcher selected the Intel
        // accelerator and every target fits a 1920 x 1080 canvas. Never
        // constrain transparent media, portrait video, or other codecs.
        #[cfg(target_os = "linux")]
        if std::env::var_os("EKKYA_HD_PROJECTION").is_some()
            && std::env::var_os("EKKYA_FORCE_RGBA").is_none()
            && gst::ElementFactory::find("vapostproc").is_some()
            && gst::ElementFactory::find("vah264dec").is_some()
            && hd_projection::candidate(&path)
            && let Ok(filter) = gst::parse::bin_from_description(
                "vapostproc disable-passthrough=true ! capsfilter caps=video/x-raw,format=NV12,width=1920,height=1080",
                true,
            )
        {
            playbin.set_property("video-filter", &filter);
        }
        player = Some(playbin.clone());
        // Keep clip and output controls separate. Each can add 12 dB, so the
        // combined gain can exceed one GStreamer volume element's range. Float
        // samples also preserve headroom between a boost and an attenuation.
        let clip_volume = if inspector || clip.gain_db != 0 {
            "audio/x-raw,format=F32LE ! volume name=trim ! "
        } else {
            ""
        };
        let input = if inspector || clip.audio != Default::default() {
            let meter = if inspector {
                "level name=source_meter post-messages=true interval=100000000 ! "
            } else {
                ""
            };
            format!(
                "audioconvert ! audio/x-raw,layout=interleaved,format=F32LE ! {meter}audioconvert name=file_router ! audio/x-raw,layout=interleaved,format=F32LE"
            )
        } else {
            "audioconvert ! audio/x-raw".to_owned()
        };
        let mut filter = format!(
            "{input},channels={} ! audioconvert name=router ! {clip_volume}volume name=master ! level name=meters post-messages=true interval=100000000",
            mix.channels
        );
        // Time-stretch before the PCM tee so recordings and monitoring receive
        // the same number of samples at non-unit speeds as the audio device.
        if (inspector || clip.rate_percent != 100)
            && gst::ElementFactory::find("scaletempo").is_some()
        {
            filter = format!("audioconvert ! scaletempo ! {filter}");
        }
        if record_audio {
            // Both consumers are clocked. Backpressure here paces decoding;
            // a leaky queue would discard audio that has not played yet.
            // The recorder itself still uses the nonblocking PCM ring.
            filter.push_str(" ! tee name=branches branches. ! queue max-size-buffers=6 max-size-time=100000000 ! audioconvert ! audioresample ! audio/x-raw,format=F32LE,channels=2,rate=48000,layout=interleaved ! appsink name=tap sync=true async=false max-buffers=4 drop=true branches. ! queue ! audioconvert");
        }
        if inspector {
            // Apply inspector edits downstream of playbin's audio queue.
            // Otherwise short clips can be entirely mixed during preroll.
            filter.push_str(" ! audioconvert ! audioresample ! ");
            filter.push_str(if mute || force_silent {
                "fakesink sync=true"
            } else if cfg!(target_os = "linux")
                && mix.device.as_ref().is_some_and(|d| !d.is_empty())
            {
                "pulsesink name=preview_output"
            } else {
                "autoaudiosink"
            });
        }
        let audio_filter = gst::parse::bin_from_description(&filter, true)?;
        if let Some(file_router) = audio_filter.by_name("file_router") {
            clip_audio = Some(clip_audio::ClipAudio::attach(
                &file_router,
                clip,
                mix.channels,
            )?);
        }
        if let Some(device) = &mix.device
            && let Some(output) = audio_filter.by_name("preview_output")
        {
            output.set_property("device", device);
        }
        if let Some(volume) = audio_filter.by_name("trim") {
            volume.set_property("volume", amplitude(f64::from(clip.gain_db)));
            trim = Some(volume);
        }
        let matrix = gst::Array::new(mix.coefficients().into_iter().map(gst::Array::new));
        let route = audio_filter
            .by_name("router")
            .context("Missing audio router")?;
        route.set_property("mix-matrix", matrix);
        let master = audio_filter
            .by_name("master")
            .context("No volume control")?;
        let gain = amplitude(f64::from(mix.gain_db));
        master.set_property("volume", if mix.fade_ms == 0 { gain } else { 0. });
        fader = Some((master, gain, f64::from(mix.fade_ms) * 0.001));
        if let Some(file) = tap.filter(|_| !mute) {
            let capture = audio_filter
                .by_name("tap")
                .and_then(|x| x.downcast::<AppSink>().ok())
                .context("No audio tap")?;
            let fifo = std::sync::Mutex::new(presenter_media::pcm::Writer::open(&file)?);
            capture.set_callbacks(
                gstreamer_app::AppSinkCallbacks::builder()
                    .new_sample(move |sink| {
                        let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                        if let Some(buffer) = sample.buffer()
                            && let Ok(bytes) = buffer.map_readable()
                            && let Ok(mut writer) = fifo.try_lock()
                        {
                            writer.write(bytes.as_slice());
                        }
                        Ok(gst::FlowSuccess::Ok)
                    })
                    .build(),
            );
        }
        playbin.set_property(
            if inspector {
                "audio-sink"
            } else {
                "audio-filter"
            },
            &audio_filter,
        );
        if mix.delay_ms != 0 {
            playbin.set_property("av-offset", -i64::from(mix.delay_ms) * 1_000_000);
        }
        #[cfg(target_os = "linux")]
        if !inspector
            && !mute
            && !force_silent
            && let Some(name) = mix.device.as_ref().filter(|s| !s.is_empty())
        {
            let sink = gst::ElementFactory::make("pulsesink")
                .property("device", name)
                .build()?;
            playbin.set_property("audio-sink", sink);
        }
        if !inspector && (mute || force_silent) {
            playbin.set_property(
                "audio-sink",
                gst::ElementFactory::make("fakesink")
                    .property("sync", true)
                    .build()?,
            );
        }
        let pipeline = gst::Pipeline::new();
        pipeline.add(&playbin)?;
        pipeline
    };
    // Reader and processing queues are bounded independently of frame transport.
    // No control message is processed on the streaming callback thread.
    let (control_tx, control_rx) = mpsc::sync_channel(TRANSPORT_QUEUE_CAPACITY);
    let lost_parent = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let disconnected = lost_parent.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        loop {
            let mut line = Vec::new();
            match input
                .by_ref()
                .take((MAX_TRANSPORT_LINE + 1) as u64)
                .read_until(b'\n', &mut line)
            {
                Ok(0) | Err(_) => break,
                Ok(_) if line.len() > MAX_TRANSPORT_LINE || !line.ends_with(b"\n") => break,
                Ok(_) => {
                    if let Ok(action) = serde_json::from_slice::<Control>(&line)
                        && match &action {
                            Control::Transport(action) => action.validate().is_ok(),
                            Control::Edit { clip, output_db } => {
                                inspector
                                    && clip.validate().is_ok()
                                    && output_db.is_none_or(|db| (-80.0..=12.).contains(&db))
                            }
                        }
                        && control_tx.send(action).is_err()
                    {
                        break;
                    }
                }
            }
        }
        disconnected.store(true, std::sync::atomic::Ordering::Release);
    });
    pipeline.set_state(if paused || clip.adjusted() {
        gst::State::Paused
    } else {
        gst::State::Playing
    })?;
    let bus = pipeline.bus().context("pipeline has no bus")?;
    let mut state = TransportStatus {
        playing: !paused,
        ..Default::default()
    };
    let mut raw_duration = None;
    let mut seek_count = 0u64;
    let mut loop_count = 0u64;
    // The audio filter can decode a whole short clip while paused. Retain
    // bounded, timestamped meter readings and expose them only during Play.
    let mut meters = std::collections::VecDeque::new();
    let mut source_peak_db = Vec::new();
    let mut segment_start = 0.;
    let mut last_status = Instant::now() - Duration::from_secs(1);
    let result = loop {
        if parented && lost_parent.load(std::sync::atomic::Ordering::Acquire) {
            break Ok(());
        }
        // set_state is asynchronous. Before preroll even a valid seek can fail,
        // and a broken file may never become playable. Keep early commands
        // (including Play on a promoted preload) queued until the first preroll.
        // A flushing seek is asynchronous. A position query in the same
        // iteration may still return the old segment (even EOS on replay).
        let mut seek_position = None;
        if !state.available
            && matches!(
                pipeline.current_state(),
                gst::State::Paused | gst::State::Playing
            )
        {
            raw_duration = pipeline
                .query_duration::<gst::ClockTime>()
                .map(|v| v.seconds_f64());
            if let Some(audio) = &clip_audio {
                audio.update(clip, clip.duration(raw_duration));
            }
            if priming.swap(false, std::sync::atomic::Ordering::AcqRel) {
                match clip.seek(&pipeline, 0., raw_duration) {
                    Ok(target) => seek_position = Some(target),
                    Err(error) => break Err(error),
                }
                if !paused {
                    pipeline.set_state(gst::State::Playing)?;
                }
            }
            state.duration_seconds = clip.duration(raw_duration);
            state.available = true;
        }
        let limit = if state.available {
            TRANSPORT_QUEUE_CAPACITY
        } else {
            0
        };
        for action in control_rx.try_iter().take(limit) {
            let result: Result<()> = (|| {
                let action = match action {
                    Control::Transport(action) => action,
                    Control::Edit {
                        clip: next,
                        output_db,
                    } => {
                        if (clip.in_ms, clip.out_ms, clip.rate_percent)
                            != (next.in_ms, next.out_ms, next.rate_percent)
                        {
                            let now = seek_position
                                .or_else(|| clip.position(&pipeline))
                                .unwrap_or(state.position_seconds);
                            let source = clip.start() + now * clip.rate();
                            seek_position =
                                Some(next.seek(&pipeline, next.elapsed(source), raw_duration)?);
                            state.duration_seconds = next.duration(raw_duration);
                            state.ended = false;
                        }
                        if let Some(audio) = &clip_audio {
                            audio.update(next, next.duration(raw_duration));
                        }
                        if clip.gain_db != next.gain_db
                            && let Some(volume) = &trim
                        {
                            volume.set_property("volume", amplitude(f64::from(next.gain_db)));
                        }
                        if let Some(db) = output_db
                            && let Some((master, gain, fade)) = &mut fader
                        {
                            *gain = amplitude(f64::from(db));
                            if *fade == 0. {
                                master.set_property("volume", *gain);
                            }
                        }
                        clip = next;
                        return Ok(());
                    }
                };
                match action {
                    TransportAction::Play => {
                        if state.ended {
                            seek_position = Some(clip.seek(&pipeline, 0.0, raw_duration)?);
                        }
                        pipeline.set_state(gst::State::Playing)?;
                        state.playing = true;
                        state.ended = false;
                    }
                    TransportAction::Pause => {
                        pipeline.set_state(gst::State::Paused)?;
                        state.playing = false;
                        if inspector {
                            meters.clear();
                        }
                        state.audio_peak_db.clear();
                        state.audio_rms_db.clear();
                    }
                    action => {
                        let duration = state.duration_seconds;
                        let target = match action {
                            TransportAction::Seek { seconds } => seconds,
                            TransportAction::SeekRelative { seconds } => {
                                seek_position
                                    .or_else(|| clip.position(&pipeline))
                                    .unwrap_or(state.position_seconds)
                                    + seconds
                            }
                            TransportAction::GoToEnd { seconds_before } => {
                                duration.context("Duration is not available for this media")?
                                    - seconds_before
                            }
                            _ => unreachable!(),
                        };
                        seek_position = Some(clip.seek(&pipeline, target, raw_duration)?);
                        seek_count = seek_count.wrapping_add(1);
                        state.ended = false;
                    }
                }
                Ok(())
            })();
            state.error = result.err().map(|e| e.to_string());
            last_status = Instant::now() - Duration::from_secs(1);
        }
        if let Some(target) = seek_position {
            segment_start = target;
            meters.clear();
            state.audio_peak_db.clear();
            state.audio_rms_db.clear();
        }
        if let Some(message) = bus.timed_pop(gst::ClockTime::from_mseconds(20)) {
            match message.view() {
                gst::MessageView::Eos(..) if looping => {
                    match clip.seek(&pipeline, 0.0, raw_duration) {
                        Ok(target) => {
                            loop_count = loop_count.wrapping_add(1);
                            seek_position = Some(target);
                            segment_start = target;
                            meters.clear();
                            state.audio_peak_db.clear();
                            state.audio_rms_db.clear();
                        }
                        Err(error) => break Err(error),
                    }
                    last_status = Instant::now() - Duration::from_secs(1);
                }
                gst::MessageView::Eos(..) => {
                    pipeline.set_state(gst::State::Paused)?;
                    state.ended = true;
                    state.playing = false;
                    seek_position = state.duration_seconds;
                    last_status = Instant::now() - Duration::from_secs(1);
                    state.audio_peak_db.clear();
                    state.audio_rms_db.clear();
                }
                gst::MessageView::Error(error) => {
                    break Err(anyhow::anyhow!(
                        "decoder: {} ({:?})",
                        error.error(),
                        error.debug()
                    ));
                }
                gst::MessageView::Element(element) => {
                    if let Some(structure) = element.structure()
                        && structure.name() == "level"
                        && state.available
                        && !state.ended
                    {
                        let peak = levels(structure, "peak");
                        let source = inspector
                            && element
                                .src()
                                .is_some_and(|src| src.name() == "source_meter");
                        let rms = if source {
                            Vec::new()
                        } else {
                            levels(structure, "rms")
                        };
                        if record_audio || clip.adjusted() || clip_audio.is_some() {
                            let time = structure
                                .get::<gst::ClockTime>("running-time")
                                .map_or(0., |t| t.seconds_f64());
                            if !inspector || state.playing {
                                if meters.len() == 128 {
                                    meters.pop_front();
                                }
                                meters.push_back((segment_start + time, source, peak, rms));
                            }
                        } else if state.playing {
                            state.audio_peak_db = peak;
                            state.audio_rms_db = rms;
                        }
                    }
                }
                _ => {}
            }
        }
        if state.playing
            && let Some((master, gain, fade)) = &fader
            && *fade > 0.
            && let Some(now) = seek_position.or_else(|| clip.position(&pipeline))
        {
            let left = state.duration_seconds.map(|t| t - now).unwrap_or(*fade);
            let level = audio_envelope(now, left, *fade, looping);
            master.set_property("volume", gain * level);
        }
        if state.available && last_status.elapsed() >= Duration::from_millis(100) {
            if let Some(p) = &player {
                state.has_audio = p.property::<i32>("n-audio") > 0;
            }
            raw_duration = pipeline
                .query_duration::<gst::ClockTime>()
                .map(|v| v.seconds_f64())
                .or(raw_duration);
            state.duration_seconds = clip.duration(raw_duration);
            state.position_seconds = seek_position
                .or_else(|| state.ended.then_some(state.duration_seconds).flatten())
                .or_else(|| clip.position(&pipeline))
                .unwrap_or(state.position_seconds)
                .min(state.duration_seconds.unwrap_or(f64::MAX));
            if !state.playing || seek_position.is_some() {
                source_peak_db.clear();
            }
            while state.playing
                && meters
                    .front()
                    .is_some_and(|(t, _, _, _)| *t <= state.position_seconds + 0.01)
            {
                let (_, source, peak, rms) = meters.pop_front().unwrap();
                if source {
                    source_peak_db = peak;
                } else {
                    state.audio_peak_db = peak;
                    state.audio_rms_db = rms;
                }
            }
            if let Some(audio) = &clip_audio {
                audio.update(clip, state.duration_seconds);
            }
            let telemetry = Telemetry {
                status: &state,
                source_peak_db: inspector.then_some(&source_peak_db),
                source_channels: clip_audio
                    .as_ref()
                    .and_then(clip_audio::ClipAudio::channels),
                seek_count,
                loop_count,
                raw_duration_seconds: if inspector { raw_duration } else { None },
            };
            let mut output = std::io::stdout().lock();
            if serde_json::to_writer(&mut output, &telemetry).is_err()
                || output
                    .write_all(b"\n")
                    .and_then(|_| output.flush())
                    .is_err()
            {
                break Ok(());
            }
            last_status = Instant::now();
        }
    };
    pipeline.set_state(gst::State::Null)?;
    result
}

// A paused seek produces a preroll sample, even when no playing sample follows.
fn publish_sample(
    sample: gst::Sample,
    callback_writer: &Mutex<FrameWriter>,
) -> Result<gst::FlowSuccess, gst::FlowError> {
    let caps = sample.caps().ok_or(gst::FlowError::Error)?;
    let info = VideoInfo::from_caps(caps).map_err(|_| gst::FlowError::NotNegotiated)?;
    let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
    let frame = VideoFrameRef::from_buffer_ref_readable(buffer, &info)
        .map_err(|_| gst::FlowError::Error)?;
    let plane = frame.plane_data(0).map_err(|_| gst::FlowError::Error)?;
    let width = info.width();
    let height = info.height();
    if width > presenter_media::MAX_WIDTH || height > presenter_media::MAX_HEIGHT {
        eprintln!("media dimensions exceed the bounded 3840×2160 frame channel");
        return Err(gst::FlowError::NotSupported);
    }
    use gstreamer_video::{VideoColorMatrix, VideoColorRange, VideoFormat};
    use presenter_media::{Format, Layout};
    let (layout, count) = match info.format() {
        VideoFormat::Rgba => (Layout::Rgba, 1),
        VideoFormat::Nv12 => (Layout::Nv12, 2),
        VideoFormat::I420 => (Layout::I420, 3),
        _ => return Err(gst::FlowError::NotNegotiated),
    };
    let color = info.colorimetry();
    let format = Format {
        layout,
        full: color.range() == VideoColorRange::Range0_255,
        matrix: match color.matrix() {
            VideoColorMatrix::Bt601 => 1,
            VideoColorMatrix::Bt2020 => 3,
            _ => 2,
        },
    };
    let mut planes = [(&[][..], 0usize); 3];
    for (i, dest) in planes.iter_mut().enumerate().take(count) {
        let data = if i == 0 {
            plane
        } else {
            frame
                .plane_data(i as u32)
                .map_err(|_| gst::FlowError::Error)?
        };
        *dest = (
            data,
            usize::try_from(frame.plane_stride()[i]).map_err(|_| gst::FlowError::Error)?,
        );
    }
    callback_writer
        .lock()
        .map_err(|_| gst::FlowError::Error)?
        .write_planes(
            width,
            height,
            buffer.pts().map(|t| t.nseconds()).unwrap_or(0),
            format,
            &planes[..count],
        )
        .map_err(|e| {
            eprintln!("frame transport: {e:#}");
            gst::FlowError::Error
        })?;
    Ok(gst::FlowSuccess::Ok)
}

/// Decode a single muted frame. No show state, live mappings or audio devices
/// are opened by this mode. The requesting operator enforces a second deadline.
fn thumbnail_png(path: PathBuf, full_size: bool, source_ms: u32) -> Result<()> {
    use image::ImageEncoder;
    let path = std::fs::canonicalize(path)?;
    if !path.is_file() {
        bail!("thumbnail input is not a local file");
    }
    let uri = gst::glib::filename_to_uri(path, None)?;
    let sink = AppSink::builder()
        .max_buffers(1)
        .drop(true)
        .sync(false)
        .caps(
            &gst::Caps::builder("video/x-raw")
                .field("format", "RGBA")
                .build(),
        )
        .build();
    let pipeline = gst::ElementFactory::make("playbin")
        .property("uri", uri.as_str())
        .property("video-sink", &sink)
        .property("audio-sink", gst::ElementFactory::make("fakesink").build()?)
        .build()?;
    let result = (|| -> Result<()> {
        pipeline.set_state(gst::State::Paused)?;
        if source_ms > 0 {
            // Wait for both streams before seeking. FLUSH discards the initial
            // preroll so the caller never sees frame zero for a nonzero time.
            let (result, state, _) = pipeline.state(gst::ClockTime::from_seconds(4));
            result?;
            if state != gst::State::Paused {
                bail!("Timed out preparing the video frame");
            }
            let mut target = u64::from(source_ms);
            if let Some(duration) = pipeline.query_duration::<gst::ClockTime>() {
                target = target.min(duration.mseconds().saturating_sub(1));
            }
            pipeline.seek_simple(
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::ClockTime::from_mseconds(target),
            )?;
        }
        let sample = sink
            .try_pull_preroll(gst::ClockTime::from_seconds(4))
            .context("video did not yield a frame")?;
        let info = VideoInfo::from_caps(sample.caps().context("missing video caps")?)?;
        let (width, height) = (info.width(), info.height());
        if width == 0
            || height == 0
            || width > presenter_media::MAX_WIDTH
            || height > presenter_media::MAX_HEIGHT
        {
            bail!("thumbnail dimensions outside decoder limits");
        }
        let frame = VideoFrameRef::from_buffer_ref_readable(
            sample.buffer().context("missing frame")?,
            &info,
        )?;
        let plane = frame.plane_data(0)?;
        let stride = usize::try_from(frame.plane_stride()[0])?;
        let scale = if full_size {
            1.
        } else {
            (480. / width as f64).min(270. / height as f64).min(1.)
        };
        let (tw, th) = (
            (width as f64 * scale).round().max(1.) as u32,
            (height as f64 * scale).round().max(1.) as u32,
        );
        let mut pixels = Vec::with_capacity((tw * th * 4) as usize);
        for y in 0..th {
            let row = (y * height / th) as usize * stride;
            for x in 0..tw {
                let pos = row + (x * width / tw) as usize * 4;
                pixels.extend_from_slice(plane.get(pos..pos + 4).context("truncated frame")?);
            }
        }
        image::codecs::png::PngEncoder::new(std::io::stdout().lock()).write_image(
            &pixels,
            tw,
            th,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(())
    })();
    pipeline.set_state(gst::State::Null)?;
    result
}

fn levels(structure: &gst::StructureRef, name: &str) -> Vec<f64> {
    structure
        .get::<gst::glib::ValueArray>(name)
        .map(|values| {
            values
                .iter()
                .take(32)
                .filter_map(|value| value.get::<f64>().ok())
                .map(|v| {
                    if v.is_finite() {
                        v.clamp(-120.0, 12.0)
                    } else {
                        -120.0
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod fade_tests {
    #[test]
    fn clip_times_use_the_playback_clock_and_clamp_to_source() {
        let mut clip = super::Clip {
            in_ms: 1000,
            out_ms: Some(5000),
            rate_percent: 200,
            gain_db: 0,
            audio: Default::default(),
        };
        assert!(clip.validate().is_ok());
        assert_eq!(clip.duration(Some(4.)), Some(1.5));
        assert_eq!(clip.duration(None), Some(2.));
        assert_eq!(clip.elapsed(0.5), 0.);
        assert_eq!(clip.elapsed(2.5), 0.75);
        clip.rate_percent = 25;
        assert_eq!(clip.duration(Some(7.)), Some(16.));
        clip.out_ms = Some(1000);
        assert!(clip.validate().is_err());
        clip.out_ms = None;
        clip.rate_percent = 0;
        assert!(clip.validate().is_err());
    }

    #[test]
    fn bounded_audio_fades_follow_transport_position() {
        use super::audio_envelope;
        assert_eq!(audio_envelope(0., 10., 0., false), 1.);
        assert_eq!(audio_envelope(0., 10., 2., false), 0.);
        assert_eq!(audio_envelope(0.5, 9.5, 2., false), 0.25);
        assert_eq!(audio_envelope(3., 7., 2., false), 1.);
        assert_eq!(audio_envelope(9., 1., 2., false), 0.5);
        assert_eq!(audio_envelope(9., 1., 2., true), 1.);
        assert_eq!(audio_envelope(10., 0., 2., false), 0.);
    }
}
