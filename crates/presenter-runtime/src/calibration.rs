//! Optional GPU post-processing for an output. The direct path is unchanged
//! for a normally configured display. The calibration pass never reads CPU pixels.
use eframe::egui_wgpu::{self as gpu, wgpu};
use egui::{TextureId, TexturesDelta, epaint::ClippedPrimitive};
use presenter_core::{AlphaMode, BlendCurve, BlendSide, Calibration, OutputConfig, SplitMode};
use std::collections::VecDeque;

pub(crate) struct Post {
    state: gpu::RenderState,
    size: [u32; 2],
    source: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    params: wgpu::Buffer,
    history: VecDeque<(wgpu::TextureView, TextureId)>,
    delay: usize,
}
pub(crate) fn enabled(cal: &Calibration) -> bool {
    cal.pin
        || cal.rgb != [0.; 3]
        || cal.gamma != 0.
        || cal.black != 0.
        || cal.target.is_some()
        || cal.mode == SplitMode::EdgeBlend
        || cal.delay_frames > 0
        || cal.alpha != AlphaMode::None
}
fn view(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Ekkya display composite"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}
pub(crate) fn target<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    texture: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Ekkya correction"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: texture,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}
impl Drop for Post {
    fn drop(&mut self) {
        let mut renderer = self.state.renderer.write();
        for (_, id) in self.history.drain(..) {
            renderer.free_texture(&id);
        }
    }
}
impl Post {
    pub fn matches(&self, size: [u32; 2], delay: u8) -> bool {
        self.size == size && self.delay == delay as usize
    }
    pub fn new(state: gpu::RenderState, size: [u32; 2], delay: u8) -> Self {
        let device = &state.device;
        let source = view(device, size, state.target_format);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("calibrate.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("calibrate.wgsl").into()),
        });
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Ekkya GPU output calibration"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("display correction parameters"),
            size: 144,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ekkya display inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        let history = VecDeque::new();
        Self {
            state,
            size,
            source,
            pipeline,
            group,
            params,
            history,
            delay: delay as usize,
        }
    }
    fn values(config: &OutputConfig, dims: [u32; 2]) -> [f32; 36] {
        let cal = config.calibration;
        let (w, h) = (config.width.max(1) as f32, config.height.max(1) as f32);
        let [x, y, width, height] = cal.target.unwrap_or([0, 0, config.width, config.height]);
        let [tl, tr, bl, br] = if cal.pin { cal.offsets } else { [[0; 2]; 4] };
        let [red, green, blue] = cal.rgb;
        let mut source = [0., 0., 1., 1.];
        let mut left = [0.; 6];
        let mut right = [0.; 6];
        let mut key = false;
        if let Some(view) = &config.projection {
            key = view.key;
            let [lw, lh] = view.logical.map(|d| d.max(1) as f32);
            let [mx, my] = dims.map(|d| d.max(1) as f32);
            let fit = (mx / lw).min(my / lh);
            let [sx, sy, sw, sh] = view.source.map(|d| d as f32);
            source = [
                (mx - lw * fit + 2. * sx * fit) * 0.5 / mx,
                (my - lh * fit + 2. * sy * fit) * 0.5 / my,
                sw * fit / mx,
                sh * fit / my,
            ];
            let side = |v: Option<(u32, BlendSide)>| {
                let (width, s) = v.unwrap_or_default();
                let curve = match s.curve {
                    BlendCurve::Linear => 1.,
                    BlendCurve::Cubic => 3.,
                    BlendCurve::Quadratic => 2.,
                };
                [
                    width as f32 / sw.max(1.),
                    curve,
                    s.radius,
                    s.gamma,
                    s.intensity,
                    s.black,
                ]
            };
            left = side(view.left);
            right = side(view.right);
        }
        [
            red / 100.,
            green / 100.,
            blue / 100.,
            cal.gamma / 100.,
            cal.black / 100.,
            if cal.mode == SplitMode::EdgeBlend && config.projection.is_none() {
                (cal.blend as f32 / w).min(0.5)
            } else {
                0.
            },
            if key {
                3.
            } else {
                match cal.alpha {
                    AlphaMode::None => 0.,
                    AlphaMode::Straight => 1.,
                    AlphaMode::Premultiplied => 2.,
                }
            },
            0.,
            x as f32 / w,
            y as f32 / h,
            width as f32 / w,
            height as f32 / h,
            -(tl[0] as f32) / w,
            -(tl[1] as f32) / h,
            1. + tr[0] as f32 / w,
            -(tr[1] as f32) / h,
            -(bl[0] as f32) / w,
            1. + bl[1] as f32 / h,
            1. + br[0] as f32 / w,
            1. + br[1] as f32 / h,
            source[0],
            source[1],
            source[2],
            source[3],
            left[0],
            left[1],
            left[2],
            left[3],
            right[0],
            right[1],
            right[2],
            right[3],
            left[4],
            left[5],
            right[4],
            right[5],
        ]
    }
    pub fn apply(
        &mut self,
        config: &OutputConfig,
        shapes: &[ClippedPrimitive],
        textures: &mut TexturesDelta,
    ) -> Vec<ClippedPrimitive> {
        let device = &self.state.device;
        let queue = &self.state.queue;
        let values = Self::values(config, self.size);
        let bytes: Vec<_> = values.into_iter().flat_map(f32::to_le_bytes).collect();
        queue.write_buffer(&self.params, 0, &bytes);
        let screen = gpu::ScreenDescriptor {
            size_in_pixels: self.size,
            pixels_per_point: 1.,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut renderer = self.state.renderer.write();
        for (id, deltas) in textures.set.drain() {
            for delta in deltas {
                renderer.update_texture(device, queue, id, &delta);
            }
        }
        let commands = renderer.update_buffers(device, queue, &mut encoder, shapes, &screen);
        {
            let mut pass = target(&mut encoder, &self.source).forget_lifetime();
            renderer.render(&mut pass, shapes, &screen);
        }
        if self.history.len() <= self.delay {
            let output = view(device, self.size, wgpu::TextureFormat::Rgba8Unorm);
            let texture_id =
                renderer.register_native_texture(device, &output, wgpu::FilterMode::Linear);
            self.history.push_back((output, texture_id));
        } else {
            self.history.rotate_left(1);
        }
        let output = &self.history.back().unwrap().0;
        {
            let mut pass = target(&mut encoder, output);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(commands.into_iter().chain([encoder.finish()]));
        let rect = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(self.size[0] as f32, self.size[1] as f32),
        );
        let mut mesh = egui::Mesh::with_texture(self.history.front().unwrap().1);
        mesh.add_rect_with_uv(
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        vec![ClippedPrimitive {
            clip_rect: rect,
            primitive: egui::epaint::Primitive::Mesh(mesh),
        }]
    }
}
