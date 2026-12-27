//! The capture child consumes raw frames on stdin. Encoder construction uses
//! only fixed plugin names and bounded numbers; user strings are properties.
use anyhow::{Context, Result, bail, ensure};
use gstreamer::{self as gst, prelude::*};
use gstreamer_app::AppSrc;
use presenter_media::capture::{AUDIO_HZ, CaptureRequest, Codec, Destination, samples};
use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};

fn pipeline(
    req: &CaptureRequest,
    output: Option<PathBuf>,
) -> Result<(gst::Pipeline, AppSrc, AppSrc)> {
    let s = &req.spec;
    let bitrate = s.kbps;
    let gop = s.fps * 2;
    // On small Windows machines software rendering and the encoder can
    // share as few as four CPUs. Keep the requested resolution and timing.
    let speed = if cfg!(windows) && std::thread::available_parallelism().is_ok_and(|n| n.get() <= 4)
    {
        "ultrafast"
    } else {
        "veryfast"
    };
    let encode = match s.codec {
        Codec::H264 if gst::ElementFactory::find("x264enc").is_some() => format!(
            "video/x-raw,format=I420 ! x264enc tune=zerolatency speed-preset={speed} key-int-max={gop} bitrate={bitrate} ! h264parse config-interval=-1 ! video/x-h264,stream-format=avc,alignment=au"
        ),
        Codec::H264 => format!(
            "video/x-raw,format=NV12 ! nvh264enc bitrate={bitrate} gop-size={gop} ! h264parse ! video/x-h264,stream-format=avc,alignment=au"
        ),
        Codec::H265 => {
            if gst::ElementFactory::find("x265enc").is_some() {
                format!(
                    "video/x-raw,format=I420 ! x265enc speed-preset=ultrafast bitrate={bitrate} ! h265parse ! video/x-h265,stream-format=hvc1,alignment=au"
                )
            } else {
                format!(
                    "video/x-raw,format=NV12 ! nvh265enc bitrate={bitrate} gop-size={gop} ! h265parse ! video/x-h265,stream-format=hvc1,alignment=au"
                )
            }
        }
        Codec::Proxy | Codec::Lt | Codec::Standard | Codec::Hq => {
            let profile = match s.codec {
                Codec::Proxy => "proxy",
                Codec::Lt => "lt",
                Codec::Hq => "hq",
                _ => "standard",
            };
            format!("video/x-raw,format=I422_10LE ! avenc_prores_ks profile={profile}")
        }
        _ => bail!("Unsupported recording codec"),
    };
    // The show clock already paces both inputs, including intentional frame
    // repeats. With live appsrc's, flvmux may time out waiting for the slower
    // encoder and stamp several delayed frames with the same audio timestamp.
    // Wait for the matching packets, keeping both input queues bounded.
    let mut desc = format!(
        "appsrc name=video format=time max-buffers=2 block=true ! queue max-size-buffers=3 ! videoconvert ! {encode} ! tee name=v \
         appsrc name=audio format=time max-buffers=8 block=true ! queue ! audioconvert ! avenc_aac bitrate=160000 ! aacparse ! tee name=a "
    );
    if output.is_some() {
        let mux = if s.codec.extension() == "mp4" {
            "mp4mux"
        } else {
            "qtmux"
        };
        desc.push_str(&format!(" {mux} name=disk ! filesink name=local sync=false v. ! queue ! disk. a. ! queue ! disk. "));
    }
    if s.target == Destination::Rtmp {
        desc.push_str(" flvmux name=stream streamable=true ! rtmp2sink name=network sync=false v. ! queue ! stream. a. ! queue ! stream. ");
    }
    let pipe = gst::parse::launch(&desc)?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("Capture pipeline unavailable"))?;
    if let Some(path) = output {
        pipe.by_name("local")
            .context("No recording sink")?
            .set_property("location", path.to_str().context("Invalid recording path")?);
    }
    if s.target == Destination::Rtmp {
        let url = format!(
            "{}/{}",
            req.address.trim_end_matches('/'),
            req.key.trim_start_matches('/')
        );
        pipe.by_name("network")
            .context("No RTMP sink")?
            .set_property("location", url);
    }
    let get = |name| {
        pipe.by_name(name)
            .and_then(|e| e.downcast::<AppSrc>().ok())
            .context("Missing capture input")
    };
    let video = get("video")?;
    let audio = get("audio")?;
    video.set_caps(Some(
        &gst::Caps::builder("video/x-raw")
            .field("format", "RGBA")
            .field("width", s.width as i32)
            .field("height", s.height as i32)
            .field("framerate", gst::Fraction::new(s.fps as i32, 1))
            .build(),
    ));
    audio.set_caps(Some(
        &gst::Caps::builder("audio/x-raw")
            .field("format", "F32LE")
            .field("channels", 2i32)
            .field("rate", AUDIO_HZ as i32)
            .field("layout", "interleaved")
            .build(),
    ));
    Ok((pipe, video, audio))
}
fn push(src: &AppSrc, mut buffer: gst::Buffer, start: u64, end: u64) -> Result<()> {
    let data = buffer.make_mut();
    data.set_pts(gst::ClockTime::from_nseconds(start));
    data.set_duration(gst::ClockTime::from_nseconds(end - start));
    src.push_buffer(buffer)?;
    Ok(())
}
pub fn run(signal_ready: bool) -> Result<()> {
    let mut input = io::stdin().lock();
    let mut line = String::new();
    input.by_ref().take(16385).read_line(&mut line)?;
    ensure!(
        line.len() <= 16384 && line.ends_with('\n'),
        "Invalid capture header"
    );
    let (req, output): (CaptureRequest, Option<PathBuf>) = serde_json::from_str(&line)?;
    req.validate()?;
    ensure!(
        output.is_some() == (req.spec.target == Destination::Disk || req.spec.local_copy),
        "Invalid recording destination"
    );
    let (pipeline, video, audio) = pipeline(&req, output)?;
    let bus = pipeline.bus().context("Missing encoder bus")?;
    let fps = req.spec.fps;
    pipeline.set_state(gst::State::Playing)?;
    let result = (|| -> Result<()> {
        // A non-live appsrc needs the first packet to finish preroll. Signal
        // that we can accept it without blocking on the state transition.
        if signal_ready {
            let mut out = io::stdout().lock();
            out.write_all(&[presenter_media::capture::ENCODER_READY])?;
            out.flush()?;
        }
        let mut prev = None;
        let mut n = 0u64;
        loop {
            if bus.pop_filtered(&[gst::MessageType::Error]).is_some() {
                bail!("Encoding failed");
            }
            let mut action = [0u8; 1];
            if input.read(&mut action)? == 0 {
                break;
            }
            let image = match action[0] {
                0 => break,
                1 => {
                    let mut data = vec![0u8; (req.spec.width * req.spec.height * 4) as usize];
                    input.read_exact(&mut data)?;
                    let data = gst::Buffer::from_mut_slice(data);
                    prev = Some(data.clone());
                    data
                }
                2 => prev
                    .clone()
                    .context("Capture cannot start with a repeated image")?,
                _ => bail!("Invalid frame"),
            };
            let mut pcm = vec![0u8; samples(n, fps) * 8];
            input.read_exact(&mut pcm)?;
            let ts = |k: u64| ((k as u128) * 1_000_000_000 / (fps as u128)) as u64;
            push(&video, image, ts(n), ts(n + 1))?;
            push(&audio, gst::Buffer::from_mut_slice(pcm), ts(n), ts(n + 1))?;
            n += 1;
        }
        ensure!(n > 0, "No source frame was received");
        video.end_of_stream()?;
        audio.end_of_stream()?;
        match bus.timed_pop_filtered(
            gst::ClockTime::from_seconds(10),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        ) {
            Some(msg) if msg.type_() == gst::MessageType::Eos => Ok(()),
            _ => bail!("Encoder did not finish"),
        }
    })();
    pipeline.set_state(gst::State::Null)?;
    result
}
