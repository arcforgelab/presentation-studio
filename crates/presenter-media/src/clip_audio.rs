//! File-channel processing lives before the device matrix and the PCM tee.
//! The converter adapts the frame width and provides the default GStreamer
//! downmix. For explicit routes, keep the corresponding input until the same
//! synchronous converter emits its output. No queue or rate change in between.
use super::Clip;
use anyhow::{Context, Result};
use gstreamer::{self as gst, prelude::*};
use presenter_core::MediaAudio;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
struct Routing {
    clip: Clip,
    weights: Option<[[f32; 8]; 8]>,
}

impl Routing {
    fn new(clip: Clip, inputs: usize, outputs: usize) -> Self {
        let weights = clip.audio.has_custom_channels().then(|| {
            let mut table = [[0.; 8]; 8];
            for (row, coefficients) in table
                .iter_mut()
                .zip(clip.audio.coefficients(inputs, outputs))
            {
                row[..coefficients.len()].copy_from_slice(&coefficients);
            }
            table
        });
        Self { clip, weights }
    }

    fn sample(&self, out: usize, source: &[f32], native: f32) -> f32 {
        match &self.weights {
            None => native,
            Some(weights) => weights[out].iter().zip(source).map(|(a, b)| a * b).sum(),
        }
    }
}

fn ramp(audio: &MediaAudio, time: f64, end: Option<f64>) -> f32 {
    let edge = |seconds: f64, ms: u32| {
        if ms == 0 {
            1.
        } else {
            (seconds * 1000. / f64::from(ms)).clamp(0., 1.)
        }
    };
    edge(time, audio.ramp_in_ms)
        .min(end.map_or(1., |duration| edge(duration - time, audio.ramp_out_ms))) as f32
}

struct State {
    inputs: usize,
    outputs: usize,
    hz: u32,
    current: Routing,
    previous: Option<Routing>,
    blend_left: usize,
    duration: Option<f64>,
    buffer: Option<gst::Buffer>,
}

#[derive(Clone)]
pub(super) struct ClipAudio(Arc<Mutex<State>>);

impl ClipAudio {
    pub(super) fn attach(converter: &gst::Element, clip: Clip, outputs: usize) -> Result<Self> {
        let this = Self(Arc::new(Mutex::new(State {
            inputs: 0,
            outputs,
            hz: 0,
            current: Routing::new(clip, 0, outputs),
            previous: None,
            blend_left: 0,
            buffer: None,
            duration: None,
        })));
        let input = this.clone();
        let sink = converter
            .static_pad("sink")
            .context("Missing file audio input")?;
        sink.add_probe(
            gst::PadProbeType::EVENT_DOWNSTREAM | gst::PadProbeType::BUFFER,
            move |_, info| {
                let mut state = input.0.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(event) = info.event()
                    && let gst::EventView::Caps(caps) = event.view()
                    && let Some(fields) = caps.caps().structure(0)
                {
                    state.inputs = fields.get::<i32>("channels").unwrap_or(0).max(0) as usize;
                    state.hz = fields.get::<i32>("rate").unwrap_or(0).max(0) as u32;
                    state.current = Routing::new(state.current.clip, state.inputs, outputs);
                    state.previous = None;
                    state.buffer = None;
                }
                if let Some(buffer) = info.buffer() {
                    state.buffer = (state.current.weights.is_some()
                        || state.previous.is_some_and(|p| p.weights.is_some()))
                    .then(|| buffer.clone());
                }
                gst::PadProbeReturn::Ok
            },
        )
        .context("Cannot observe file audio")?;
        let output = this.clone();
        let src = converter
            .static_pad("src")
            .context("Missing file audio output")?;
        src.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            if let Some(buffer) = info.buffer_mut()
                && !output.process(pad, buffer)
            {
                // A renegotiating stream must never leak an unrouted channel.
                return gst::PadProbeReturn::Drop;
            }
            gst::PadProbeReturn::Ok
        })
        .context("Cannot apply file audio")?;
        Ok(this)
    }

    pub(super) fn channels(&self) -> Option<usize> {
        let n = self.0.lock().unwrap_or_else(|e| e.into_inner()).inputs;
        (n > 0).then_some(n)
    }

    pub(super) fn update(&self, clip: Clip, duration: Option<f64>) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.duration = duration;
        if state.current.clip.audio != clip.audio {
            // Blend a live edit over 5 ms rather than stepping mid-waveform.
            state.previous = Some(state.current);
            state.blend_left = (state.hz / 200).max(1) as usize;
            state.current = Routing::new(clip, state.inputs, state.outputs);
        } else {
            state.current.clip = clip;
        }
    }

    fn process(&self, pad: &gst::Pad, buffer: &mut gst::Buffer) -> bool {
        let (input, inputs, outputs, hz, current, previous, left, duration) = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let input = state.buffer.take();
            if state.hz == 0
                || state.inputs == 0
                || buffer.size() == 0
                || (state.current.clip.audio == MediaAudio::default() && state.previous.is_none())
            {
                return true;
            }
            if state.current.weights.is_some() && input.is_none() {
                // An edit arrived between sink and src for this buffer.
                return true;
            }
            let previous = state.previous;
            let left = state.blend_left;
            state.blend_left = left.saturating_sub(buffer.size() / (state.outputs * 4));
            if state.blend_left == 0 {
                state.previous = None;
            }
            (
                input,
                state.inputs,
                state.outputs,
                state.hz,
                state.current,
                previous,
                left,
                state.duration,
            )
        };
        let pts = buffer.pts().unwrap_or(gst::ClockTime::ZERO);
        let event = pad.sticky_event::<gst::event::Segment>(0);
        let segment = event
            .as_ref()
            .and_then(|e| e.segment().downcast_ref::<gst::ClockTime>());
        let source = segment.and_then(|s| s.to_stream_time(pts)).unwrap_or(pts);
        let start = current.clip.elapsed(source.seconds_f64());
        let end = duration.or_else(|| {
            current
                .clip
                .duration(segment.and_then(|s| s.duration()).map(|t| t.seconds_f64()))
        });
        let input_map = match input.as_ref().map(|b| b.map_readable()).transpose() {
            Ok(map) => map,
            Err(_) => return false,
        };
        let src = input_map.as_ref().map(|map| map.as_slice());
        if src.is_some_and(|bytes| bytes.len() / (inputs * 4) != buffer.size() / (outputs * 4)) {
            return false;
        }
        let Ok(mut map) = buffer.make_mut().map_writable() else {
            return false;
        };
        let mut values = [0.; 8];
        let transition = (hz / 200).max(1) as f32;
        for (index, frame) in map.as_mut_slice().chunks_exact_mut(outputs * 4).enumerate() {
            let t = start + index as f64 / f64::from(hz);
            let gain = ramp(&current.clip.audio, t, end);
            if let Some(samples) = src {
                let offset = index * inputs * 4;
                for (value, bytes) in values
                    .iter_mut()
                    .zip(samples[offset..offset + inputs * 4].as_chunks::<4>().0)
                {
                    *value = f32::from_le_bytes(*bytes);
                }
            }
            let values = &values[..inputs.min(8)];
            for (out, dest) in frame.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let native = f32::from_le_bytes(*dest);
                let mut mixed = current.sample(out, values, native) * gain;
                if index < left
                    && let Some(old) = previous
                {
                    let prior = old.sample(out, values, native) * ramp(&old.clip.audio, t, end);
                    mixed += (prior - mixed) * ((left - index) as f32 / transition);
                }
                dest.copy_from_slice(&mixed.to_le_bytes());
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_ramps_use_elapsed_clip_seconds_and_overlap_at_the_smaller_level() {
        let mut audio = MediaAudio::default();
        assert_eq!(ramp(&audio, 0., Some(1.)), 1.);
        audio.ramp_in_ms = 500;
        assert_eq!(ramp(&audio, 0.25, None), 0.5);
        assert_eq!(ramp(&audio, 0.75, Some(1.)), 1.);
        audio.ramp_out_ms = 1000;
        assert_eq!(ramp(&audio, 0., Some(1.)), 0.);
        assert_eq!(ramp(&audio, 0.25, Some(1.)), 0.5);
        assert_eq!(ramp(&audio, 0.5, Some(1.)), 0.5);
        assert_eq!(ramp(&audio, 0.75, Some(1.)), 0.25);
        assert_eq!(ramp(&audio, 1., Some(1.)), 0.);
        assert_eq!(ramp(&audio, 2., None), 1.);
    }

    #[test]
    fn custom_input_boost_is_not_clamped_to_unity() {
        let mut clip = Clip::full();
        let normal = Routing::new(clip, 2, 2);
        assert_eq!(normal.sample(0, &[0.25, 0.5], 0.75), 0.75);
        clip.audio.channels[0].gain_db = 12;
        clip.audio.channels[0].outputs = 2;
        clip.audio.channels[1].muted = true;
        let custom = Routing::new(clip, 2, 2);
        assert_eq!(custom.sample(0, &[0.25, 0.5], 0.75), 0.);
        assert!((custom.sample(1, &[0.25, 0.5], 0.75) - 0.99527).abs() < 0.0001);
    }
}
