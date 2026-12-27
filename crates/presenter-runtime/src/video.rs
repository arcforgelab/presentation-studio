//! One persistent GPU upload per source, shared by every audience surface.
//! A weak reference identifies the last frame without retaining a 4K CPU copy.
use eframe::egui_wgpu::{self as gpu, wgpu};
use presenter_core::{MediaPresentation, MediaScale};
use presenter_media::{Format, Frame, Layout};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use std::{cell::RefCell, collections::VecDeque};

/// Reuse at most two upload buffers, even if the compositor stalls.
/// A mapped slot is returned only after the GPU has consumed its previous copy.
struct Staging {
    buffer: wgpu::Buffer,
    ready: Arc<AtomicBool>,
}
impl Staging {
    fn new(device: &wgpu::Device, bytes: u64) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ekkya reusable video upload"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        Self {
            buffer,
            ready: Arc::new(AtomicBool::new(true)),
        }
    }
    fn remap(&self) {
        let ready = self.ready.clone();
        self.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Write, move |result| {
                if result.is_ok() {
                    ready.store(true, Ordering::Release);
                }
            });
    }
}

pub struct Upload {
    pub last: Weak<Frame>,
    stream_id: u64,
    previous: Option<Outgoing>,
    state: gpu::RenderState,
    planes: Vec<(wgpu::Texture, u32)>,
    arena: Vec<Staging>,
    source: Source,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    // A fixed-size cache for simultaneous surfaces. Bindings are immutable
    // until either source changes, so drawing a mirror can't resize the house.
    bindings: RefCell<VecDeque<([f32; 2], wgpu::BindGroup)>>,
}

// Views keep just the frozen image alive, not its decoder or staging buffers.
struct Outgoing {
    source: Source,
    start: Instant,
    duration: Duration,
}
#[derive(Clone)]
struct Source {
    views: Vec<wgpu::TextureView>,
    size: [u32; 2],
    format: Format,
    presentation: MediaPresentation,
}

impl Source {
    // Matches Image in video.wgsl. All coordinates are normalized to this
    // particular canvas. The Stretch UVs bound blur and filtering to the crop.
    fn parameters(&self, target: [f32; 2]) -> [[f32; 4]; 9] {
        let media = self.presentation;
        let layout = media.layout(self.size, target);
        let fill = MediaPresentation {
            scale: MediaScale::Fill,
            ..media
        }
        .layout(self.size, target);
        let crop = MediaPresentation {
            scale: MediaScale::Stretch,
            ..media
        }
        .layout(self.size, target);
        let [w, h] = target;
        let [x0, y0, x1, y1] = layout.rect;
        let [kr, kb] = self.format.coefficients();
        let effects = media.effects;
        let percent = |v: i16| f32::from(v.clamp(-100, 100)) / 100.;
        let row = |[u, v]: [f32; 2], [s, t]: [f32; 2]| [u, v, s, t];
        let bounds = |axis: usize| {
            let lo = crop.uv[0][axis].min(crop.uv[2][axis]);
            let hi = crop.uv[0][axis].max(crop.uv[2][axis]);
            let inset = (0.5 / self.size[axis] as f32).min((hi - lo) * 0.5);
            [lo + inset, hi - inset]
        };
        let [left, right] = bounds(0);
        let [top, bottom] = bounds(1);
        // Measure blur in screen pixels, including for quarter turns.
        let radius = if media.scale == MediaScale::Blur {
            w.min(h) * 0.015
        } else {
            0.
        };
        [
            [
                self.format.layout as u8 as f32,
                u8::from(self.format.full) as f32,
                kr,
                kb,
            ],
            [
                percent(effects.brightness),
                1. + percent(effects.contrast),
                1. + percent(effects.saturation),
                u8::from(effects.invert) as f32,
            ],
            [x0 / w, y0 / h, x1 / w, y1 / h],
            row(layout.uv[0], layout.uv[1]),
            row(layout.uv[3], layout.uv[2]),
            row(fill.uv[0], fill.uv[1]),
            row(fill.uv[3], fill.uv[2]),
            [left, top, right, bottom],
            [
                radius / w,
                radius / h,
                if radius > 0. { 5. } else { 0. },
                0.,
            ],
        ]
    }
}

struct VideoQuad {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    opacity: f32,
    progress: f32,
    below_slide: bool,
}
impl gpu::CallbackTrait for VideoQuad {
    fn paint(
        &self,
        _info: egui::epaint::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _resources: &gpu::CallbackResources,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        // Two 15-bit factors per draw. No mutable uniforms shared between
        // differently faded screens, and value + 1 fits even signed indices.
        let factor = |v: f32| (v.clamp(0., 1.) * 32767.).round() as u32;
        let value = factor(self.opacity)
            | (factor(self.progress) << 15)
            | (u32::from(self.below_slide) << 30);
        pass.draw(0..3, value..value + 1);
    }
}
fn texture(device: &wgpu::Device, format: wgpu::TextureFormat, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Ekkya media texture"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}
impl Upload {
    fn presentation(&self) -> MediaPresentation {
        self.source.presentation
    }
    // For a dissolve across the slide, put the upper texture first. Both
    // passes can then use the same bindings and the regular video pipeline.
    fn reversed(&self) -> bool {
        !self.presentation().foreground
            && self
                .previous
                .as_ref()
                .is_some_and(|old| old.source.presentation.foreground)
    }
    fn bind(&self, target: [f32; 2]) -> wgpu::BindGroup {
        use wgpu::util::DeviceExt;
        let mut cache = self.bindings.borrow_mut();
        if let Some((_, group)) = cache.iter().find(|(size, _)| *size == target) {
            return group.clone();
        }
        let old = self
            .previous
            .as_ref()
            .map_or(&self.source, |old| &old.source);
        let [first, second] = if self.reversed() {
            [old, &self.source]
        } else {
            [&self.source, old]
        };
        let data: Vec<u8> = first
            .parameters(target)
            .into_iter()
            .chain(second.parameters(target))
            .flatten()
            .flat_map(f32::to_le_bytes)
            .collect();
        let device = &self.state.device;
        let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("media geometry and effects"),
            contents: &data,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ];
        for source in [first, second] {
            for plane in 0..3 {
                entries.push(wgpu::BindGroupEntry {
                    binding: entries.len() as u32,
                    resource: wgpu::BindingResource::TextureView(
                        source.views.get(plane).unwrap_or(&source.views[0]),
                    ),
                });
            }
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("media viewport"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        if cache.len() >= 16 {
            cache.pop_front();
        }
        cache.push_back((target, group.clone()));
        group
    }
    /// Draw below the slide now and return any foreground for the caller
    /// to place above the slide. Most frames still use a single callback.
    pub fn paint(
        &self,
        ui: &egui::Ui,
        canvas: egui::Rect,
        opacity: f32,
    ) -> (bool, Option<egui::epaint::PaintCallback>) {
        if !canvas.is_positive() {
            return (false, None);
        }
        let progress = self.previous.as_ref().map_or(1., |old| {
            (old.start.elapsed().as_secs_f32() / old.duration.as_secs_f32()).min(1.)
        });
        let group = self.bind([canvas.width(), canvas.height()]);
        let quad = |opacity, progress, below_slide| {
            gpu::Callback::new_paint_callback(
                canvas,
                VideoQuad {
                    pipeline: self.pipeline.clone(),
                    group: group.clone(),
                    opacity,
                    progress,
                    below_slide,
                },
            )
        };
        let foreground = self.presentation().foreground;
        let split = self
            .previous
            .as_ref()
            .is_some_and(|old| old.source.presentation.foreground != foreground);
        let above = if split {
            let amount = if self.reversed() {
                1. - progress
            } else {
                progress
            };
            if amount < 1. {
                ui.painter().add(quad(opacity, amount, true));
            }
            (amount > 0.).then(|| quad(opacity * amount, 1., false))
        } else if foreground {
            Some(quad(opacity, progress, false))
        } else {
            ui.painter().add(quad(opacity, progress, false));
            None
        };
        (progress < 1., above)
    }
    pub fn update(
        slot: &mut Option<Self>,
        state: &gpu::RenderState,
        frame: &Arc<Frame>,
        presentation: MediaPresentation,
        fade_ms: u32,
    ) {
        if let Some(current) = slot {
            if current
                .previous
                .as_ref()
                .is_some_and(|old| old.start.elapsed() >= old.duration)
            {
                current.previous = None;
                current.bindings.get_mut().clear();
            }
            if current.last.ptr_eq(&Arc::downgrade(frame)) {
                return;
            }
        }
        // The live selection may already have changed while its decoder is
        // starting. Keep the settings attached to the frames of each stream.
        let same_stream = slot.as_ref().filter(|s| s.stream_id == frame.stream_id);
        let presentation = same_stream.map_or(presentation, Self::presentation);
        let fade = presentation.transition_ms.unwrap_or(fade_ms).min(60_000);
        let dissolve = same_stream.is_none() && fade > 0;
        if let Some(current) = slot
            && !dissolve
            && current.source.size == [frame.width, frame.height]
            && current.source.format == frame.format
        {
            if current.publish(frame) {
                if current.stream_id != frame.stream_id {
                    current.previous = None;
                    current.stream_id = frame.stream_id;
                    current.source.presentation = presentation;
                    current.bindings.get_mut().clear();
                }
                current.last = Arc::downgrade(frame);
            }
            return;
        }
        let pipeline = slot.as_ref().map(|s| s.pipeline.clone());
        let mut next = Self::new(state, frame, presentation, pipeline);
        if next.publish(frame) {
            if let Some(current) = slot {
                if dissolve {
                    next.previous = Some(Outgoing {
                        source: current.source.clone(),
                        start: Instant::now(),
                        duration: Duration::from_millis(u64::from(fade)),
                    });
                } else if current.stream_id == frame.stream_id {
                    // A midstream format change does not end the dissolve.
                    next.previous = current.previous.take();
                }
            }
            next.last = Arc::downgrade(frame);
            *slot = Some(next);
        }
    }
    fn pipeline(state: &gpu::RenderState) -> wgpu::RenderPipeline {
        let device = &state.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("video.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("video.wgsl").into()),
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Ekkya media conversion"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(if state.target_format.is_srgb() {
                    "fragment_linear"
                } else {
                    "fragment"
                }),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: state.target_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
    fn new(
        state: &gpu::RenderState,
        frame: &Frame,
        presentation: MediaPresentation,
        pipeline: Option<wgpu::RenderPipeline>,
    ) -> Self {
        use wgpu::TextureFormat::{R8Unorm, Rg8Unorm, Rgba8Unorm};
        let (w, h) = (frame.width, frame.height);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let device = &state.device;
        let build = |format, width, height, bytes| (texture(device, format, width, height), bytes);
        let planes = match frame.format.layout {
            Layout::Rgba => vec![build(Rgba8Unorm, w, h, 4)],
            Layout::Nv12 => vec![build(R8Unorm, w, h, 1), build(Rg8Unorm, cw, ch, 2)],
            Layout::I420 => vec![
                build(R8Unorm, w, h, 1),
                build(R8Unorm, cw, ch, 1),
                build(R8Unorm, cw, ch, 1),
            ],
        };
        let views: Vec<_> = planes
            .iter()
            .map(|(t, _)| t.create_view(&Default::default()))
            .collect();
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bytes = planes
            .iter()
            .map(|(plane, bpp)| {
                let size = plane.size();
                u64::from((size.width * bpp).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT))
                    * u64::from(size.height)
            })
            .sum::<u64>();
        let discrete = state.adapter.get_info().device_type == wgpu::DeviceType::DiscreteGpu;
        let arena = if bytes >= 2 * 1024 * 1024
            && (!discrete || std::env::var_os("EKKYA_MAP_VIDEO").is_some())
            && std::env::var_os("EKKYA_WRITE_TEXTURE").is_none()
        {
            vec![Staging::new(device, bytes), Staging::new(device, bytes)]
        } else {
            vec![]
        };
        Self {
            stream_id: frame.stream_id,
            previous: None,
            arena,
            state: state.clone(),
            source: Source {
                views,
                size: [w, h],
                format: frame.format,
                presentation,
            },
            planes,
            pipeline: pipeline.unwrap_or_else(|| Self::pipeline(state)),
            bindings: Default::default(),
            sampler,
            last: Weak::new(),
        }
    }
    fn publish(&self, frame: &Frame) -> bool {
        let mut offset = 0;
        let staging = self
            .arena
            .iter()
            .find(|s| s.ready.swap(false, Ordering::AcqRel));
        if let Some(s) = staging {
            let mut encoder = self
                .state
                .device
                .create_command_encoder(&Default::default());
            let Ok(mut mapped) = s.buffer.get_mapped_range_mut(..) else {
                return false;
            };
            let mut dest = 0usize;
            for (plane, bpp) in &self.planes {
                let size = plane.size();
                let stride = size.width * bpp;
                let pitch = stride.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
                let n = (stride * size.height) as usize;
                if stride == pitch {
                    mapped
                        .slice(dest..dest + n)
                        .copy_from_slice(&frame.data[offset..offset + n]);
                } else {
                    for i in 0..size.height as usize {
                        let a = dest + i * pitch as usize;
                        let b = offset + i * stride as usize;
                        mapped
                            .slice(a..a + stride as usize)
                            .copy_from_slice(&frame.data[b..b + stride as usize]);
                    }
                }
                encoder.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo {
                        buffer: &s.buffer,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: dest as u64,
                            bytes_per_row: Some(pitch),
                            rows_per_image: Some(size.height),
                        },
                    },
                    plane.as_image_copy(),
                    size,
                );
                offset += n;
                dest += (pitch * size.height) as usize;
            }
            drop(mapped);
            s.buffer.unmap();
            self.state.queue.submit([encoder.finish()]);
            s.remap();
        } else {
            for (plane, bpp) in &self.planes {
                let size = plane.size();
                let stride = size.width * bpp;
                let end = offset + (stride * size.height) as usize;
                self.state.queue.write_texture(
                    plane.as_image_copy(),
                    &frame.data[offset..end],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: Some(size.height),
                    },
                    size,
                );
                offset = end;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::{MediaAlignment, MediaCrop, MediaEffects, MediaRotation};

    fn source(presentation: MediaPresentation) -> Source {
        Source {
            views: vec![],
            size: [200, 100],
            format: Format::default(),
            presentation,
        }
    }

    #[test]
    fn blur_uses_per_canvas_fit_and_fill_uvs() {
        let image = source(MediaPresentation {
            scale: MediaScale::Blur,
            align: MediaAlignment::BottomRight,
            ..Default::default()
        });
        let square = image.parameters([100., 100.]);
        let wide = image.parameters([400., 100.]);
        assert_eq!(square[2], [0., 0.5, 1., 1.]);
        assert_eq!(square[5], [0.5, 0., 1., 0.]);
        assert_eq!(wide[2], [0.5, 0., 1., 1.]);
        assert_eq!(wide[5], [0., 0.5, 1., 0.5]);
        assert!(square[8][0] > 0.);
        assert_eq!(wide[8][0] * 4., square[8][0]);
        assert_eq!(wide[8][1], square[8][1]);
    }

    #[test]
    fn cropped_rotation_limits_sampling_and_normalizes_effects() {
        let image = source(MediaPresentation {
            crop: Some(MediaCrop {
                left: 100,
                top: 50,
                source_width: 400,
                source_height: 200,
                ..Default::default()
            }),
            rotation: MediaRotation::R90,
            flip_y: true,
            effects: MediaEffects {
                brightness: -25,
                contrast: 50,
                saturation: -120,
                invert: true,
            },
            ..Default::default()
        });
        let values = image.parameters([100., 100.]);
        assert_eq!(values[1], [-0.25, 1.5, 0., 1.]);
        assert_eq!(values[2], [0.25, 0., 0.75, 1.]);
        assert_eq!(values[3], [1., 1., 1., 0.25]);
        assert_eq!(values[4], [0.25, 1., 0.25, 0.25]);
        assert_eq!(values[7], [0.2525, 0.255, 0.9975, 0.995]);
        assert_eq!(values[8], [0.; 4]);
    }
}
