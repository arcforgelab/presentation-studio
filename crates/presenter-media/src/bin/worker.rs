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

fn main() -> Result<()> {
    gst::init()?;
    let mut args = std::env::args().skip(1);
    let mut mmap = None;
    let mut file = None;
    let mut looping = false;
    let mut mute = false;
    let mut test_pattern = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mmap" => mmap = args.next().map(PathBuf::from),
            "--file" => file = args.next().map(PathBuf::from),
            "--loop" => looping = true,
            "--mute" => mute = true,
            "--test-pattern" => test_pattern = true,
            "--help" | "-h" => {
                println!(
                    "presenter-media-worker --mmap PATH (--file PATH [--loop] [--mute] | --test-pattern)"
                );
                return Ok(());
            }
            other => bail!("unknown argument: {other}"),
        }
    }
    let writer = Arc::new(Mutex::new(FrameWriter::create(
        mmap.context("--mmap is required")?,
    )?));
    let sink = AppSink::builder()
        .name("frames")
        .max_buffers(2)
        .drop(true)
        .caps(
            &gst::Caps::builder("video/x-raw")
                .field("format", "RGBA")
                .build(),
        )
        .sync(true)
        .build();
    let callback_writer = writer.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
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
                let stride = frame.plane_stride()[0] as usize;
                callback_writer
                    .lock()
                    .map_err(|_| gst::FlowError::Error)?
                    .write_strided(
                        width,
                        height,
                        buffer.pts().map(|t| t.nseconds()).unwrap_or(0),
                        stride,
                        plane,
                    )
                    .map_err(|e| {
                        eprintln!("frame transport: {e:#}");
                        gst::FlowError::Error
                    })?;
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );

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
        let uri = gst::glib::filename_to_uri(path, None)?;
        let playbin = gst::ElementFactory::make("playbin")
            .property("uri", uri.as_str())
            .property("video-sink", &sink)
            .build()?;
        // A real level element measures decoded audio before the output sink. Missing
        // plugins are represented as unavailable readings rather than synthetic meters.
        if let Ok(level) = gst::ElementFactory::make("level")
            .property("post-messages", true)
            .property("interval", 100_000_000u64)
            .build()
        {
            playbin.set_property("audio-filter", &level);
        }
        if mute {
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
                    if let Ok(action) = serde_json::from_slice::<TransportAction>(&line)
                        && action.validate().is_ok()
                        && control_tx.send(action).is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    pipeline.set_state(gst::State::Playing)?;
    let bus = pipeline.bus().context("pipeline has no bus")?;
    let mut state = TransportStatus {
        available: true,
        playing: true,
        ..Default::default()
    };
    let mut last_status = Instant::now() - Duration::from_secs(1);
    let result = loop {
        for action in control_rx.try_iter().take(TRANSPORT_QUEUE_CAPACITY) {
            let result: Result<()> = (|| {
                match action {
                    TransportAction::Play => {
                        if state.ended {
                            seek(&pipeline, 0.0, state.duration_seconds)?;
                        }
                        pipeline.set_state(gst::State::Playing)?;
                        state.playing = true;
                        state.ended = false;
                    }
                    TransportAction::Pause => {
                        pipeline.set_state(gst::State::Paused)?;
                        state.playing = false;
                        state.audio_peak_db.clear();
                        state.audio_rms_db.clear();
                    }
                    action => {
                        let current = pipeline
                            .query_position::<gst::ClockTime>()
                            .map(|v| v.seconds_f64())
                            .unwrap_or(state.position_seconds);
                        let duration = pipeline
                            .query_duration::<gst::ClockTime>()
                            .map(|v| v.seconds_f64())
                            .or(state.duration_seconds);
                        let target = match action {
                            TransportAction::Seek { seconds } => seconds,
                            TransportAction::SeekRelative { seconds } => current + seconds,
                            TransportAction::GoToEnd { seconds_before } => {
                                duration.context("Duration is not available for this media")?
                                    - seconds_before
                            }
                            _ => unreachable!(),
                        };
                        seek(&pipeline, target, duration)?;
                        state.ended = false;
                        state.position_seconds = target.max(0.0).min(duration.unwrap_or(f64::MAX));
                    }
                }
                Ok(())
            })();
            state.error = result.err().map(|e| e.to_string());
            last_status = Instant::now() - Duration::from_secs(1);
        }
        if let Some(message) = bus.timed_pop(gst::ClockTime::from_mseconds(20)) {
            match message.view() {
                gst::MessageView::Eos(..) if looping => {
                    if let Err(error) = seek(&pipeline, 0.0, state.duration_seconds) {
                        break Err(error);
                    }
                }
                gst::MessageView::Eos(..) => {
                    pipeline.set_state(gst::State::Paused)?;
                    state.ended = true;
                    state.playing = false;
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
                        && state.playing
                    {
                        state.audio_peak_db = levels(structure, "peak");
                        state.audio_rms_db = levels(structure, "rms");
                    }
                }
                _ => {}
            }
        }
        if last_status.elapsed() >= Duration::from_millis(100) {
            state.position_seconds = pipeline
                .query_position::<gst::ClockTime>()
                .map(|v| v.seconds_f64())
                .unwrap_or(state.position_seconds);
            state.duration_seconds = pipeline
                .query_duration::<gst::ClockTime>()
                .map(|v| v.seconds_f64())
                .or(state.duration_seconds);
            let mut output = std::io::stdout().lock();
            if serde_json::to_writer(&mut output, &state).is_err()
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

fn seek(pipeline: &gst::Pipeline, seconds: f64, duration: Option<f64>) -> Result<()> {
    // At exact duration many demuxers immediately post EOS; leave one millisecond
    // available so go-to-end and subsequent Play/Pause remain useful.
    let target = seconds
        .max(0.0)
        .min(duration.map(|d| (d - 0.001).max(0.0)).unwrap_or(f64::MAX));
    pipeline.seek_simple(
        gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
        gst::ClockTime::from_seconds_f64(target),
    )?;
    Ok(())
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
