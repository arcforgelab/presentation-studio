#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, Result, bail};
use chrono::Timelike;
use egui::{Color32, Rect, TextureHandle, TextureOptions, Vec2};
use presenter_core::*;
use presenter_render::{RenderOptions, Renderer, fit_rect};
use presenter_runtime::{DEFAULT_PORT, SharedShow, media::spawn_supervisor, start_server};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let mut port = DEFAULT_PORT;
    let mut headless = false;
    let mut state_dir = None;
    let mut gst_plugin_path = None;
    let mut instance_id = "unbound".to_owned();
    let mut worker = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "presenter-media-worker.exe"
    } else {
        "presenter-media-worker"
    });
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().context("--port requires a number")?.parse()?,
            "--headless" => headless = true,
            "--instance-id" => {
                instance_id = args
                    .next()
                    .context("--instance-id requires an identifier")?
            }
            "--state-dir" => {
                state_dir = Some(PathBuf::from(
                    args.next().context("--state-dir requires a directory")?,
                ))
            }
            "--media-worker" => {
                worker = PathBuf::from(args.next().context("--media-worker requires a path")?)
            }
            "--gst-plugin-path" => {
                gst_plugin_path = Some(PathBuf::from(
                    args.next()
                        .context("--gst-plugin-path requires a directory")?,
                ))
            }
            "--help" | "-h" => {
                println!(
                    "presenter-runtime [--port 18180] [--headless] [--state-dir PATH] [--media-worker PATH] [--gst-plugin-path PATH] [--instance-id ID]\n\nOutput continues when the operator disconnects. POST /shutdown explicitly ends the show.\nNo state is restored or written unless --state-dir is provided."
                );
                return Ok(());
            }
            other => bail!("Unknown argument: {other}"),
        }
    }
    if gst_plugin_path.as_ref().is_some_and(|path| !path.is_dir()) {
        bail!("GStreamer plugin directory does not exist");
    }
    let show = SharedShow::new(state_dir)?.with_instance_id(instance_id)?;
    let server = start_server(show.clone(), port)?;
    let channels = tempfile::Builder::new()
        .prefix("presenter-frames-")
        .tempdir()?;
    let media = spawn_supervisor(
        show.clone(),
        worker,
        channels.path().into(),
        gst_plugin_path,
    );
    eprintln!(
        "Presenter runtime listening on http://{} (PID {})",
        server.address,
        std::process::id()
    );
    if headless {
        while !show.shutdown.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
    } else {
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Presenter Output Controller")
                .with_inner_size([320.0, 120.0])
                .with_visible(false),
            renderer: eframe::Renderer::Wgpu,
            ..Default::default()
        };
        let app_show = show.clone();
        let result = eframe::run_native(
            "Presenter Output Controller",
            options,
            Box::new(move |cc| {
                cc.egui_ctx.set_embed_viewports(false);
                Ok(Box::new(OutputApp {
                    show: app_show,
                    paints: HashMap::new(),
                }))
            }),
        );
        if let Err(error) = result {
            eprintln!("Output window failed: {error}");
            show.shutdown.store(true, Ordering::Relaxed);
            media.join().ok();
            server.thread.join().ok();
            bail!("Output window failed: {error}");
        }
    }
    show.shutdown.store(true, Ordering::Relaxed);
    media.join().ok();
    server.thread.join().ok();
    Ok(())
}

struct OutputApp {
    show: SharedShow,
    paints: HashMap<String, Arc<Mutex<PaintState>>>,
}
impl eframe::App for OutputApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.show.shutdown.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let live = self.show.snapshot();
        let enabled: Vec<_> = live
            .outputs
            .iter()
            .filter(|o| o.enabled && matches!(o.target, OutputTarget::System { .. }))
            .cloned()
            .collect();
        self.paints
            .retain(|id, _| enabled.iter().any(|o| &o.id == id));
        for output in enabled {
            let show = self.show.clone();
            let painter = self
                .paints
                .entry(output.id.clone())
                .or_insert_with(|| Arc::new(Mutex::new(PaintState::default())))
                .clone();
            let fullscreen = matches!(
                output.target,
                OutputTarget::System {
                    fullscreen: true,
                    ..
                }
            );
            let size = Vec2::new(output.width as f32, output.height as f32);
            let preview = size * (960.0 / size.x.max(960.0));
            ctx.show_viewport_deferred(
                egui::ViewportId::from_hash_of(&output.id),
                egui::ViewportBuilder::default()
                    .with_title(format!("Presenter · {}", output.name))
                    .with_inner_size(preview)
                    .with_fullscreen(fullscreen)
                    .with_min_inner_size([320.0, 180.0]),
                move |ui, _class| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        let mut outputs = show.snapshot().outputs;
                        if let Some(o) = outputs.iter_mut().find(|o| o.id == output.id) {
                            o.enabled = false;
                        }
                        show.apply(Command::SetOutputs { outputs });
                    }
                    ui.painter().rect_filled(ui.max_rect(), 0.0, Color32::BLACK);
                    let live = show.snapshot();
                    let mut paint = painter.lock().unwrap_or_else(|e| e.into_inner());
                    match output.role {
                        ScreenRole::Audience => paint.audience(ui, &live, &output, &show),
                        ScreenRole::Stage => paint.stage(ui, &live, &output),
                    }
                    let errors = paint.renderer.take_errors();
                    if let Some(error) = errors.last() {
                        show.set_error(error.clone());
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(16));
                },
            );
        }
        // Hidden root windows receive logic ticks, which register independent output
        // viewports. The operator process is never their parent in the OS process tree.
        ctx.request_repaint_after(Duration::from_millis(16));
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Native platforms may briefly show the controller during window creation.
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

struct PaintState {
    renderer: Renderer,
    texture: Option<TextureHandle>,
    frame: Option<Arc<presenter_media::Frame>>,
    current: Option<Slide>,
    previous: Option<Slide>,
    transition: Instant,
}
impl Default for PaintState {
    fn default() -> Self {
        Self {
            renderer: Renderer::default(),
            texture: None,
            frame: None,
            current: None,
            previous: None,
            transition: Instant::now(),
        }
    }
}
impl PaintState {
    fn audience(
        &mut self,
        ui: &mut egui::Ui,
        live: &LiveState,
        output: &OutputConfig,
        show: &SharedShow,
    ) {
        let canvas = fit_rect(ui.max_rect(), output.width as f32, output.height as f32);
        let visible = |layer| {
            live.layers.get(&layer).copied().unwrap_or(true)
                && output.layers.get(&layer).copied().unwrap_or(true)
        };
        if visible(Layer::ScreenColor) {
            ui.painter().rect_filled(
                canvas,
                0.0,
                Color32::from_rgba_unmultiplied(
                    live.screen_color[0],
                    live.screen_color[1],
                    live.screen_color[2],
                    live.screen_color[3],
                ),
            );
        }
        if live.current != self.current {
            self.previous = self.current.take();
            self.current = live.current.clone();
            self.transition = Instant::now();
        }
        if live.media.is_some() && visible(Layer::Media) {
            let frame = show
                .latest_frame
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Some(frame) = frame
                && self
                    .frame
                    .as_ref()
                    .is_none_or(|old| !Arc::ptr_eq(old, &frame))
            {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                if let Some(texture) = self.texture.as_mut() {
                    texture.set(image, TextureOptions::LINEAR);
                } else {
                    self.texture = Some(ui.ctx().load_texture(
                        "live-media",
                        image,
                        TextureOptions::LINEAR,
                    ));
                }
                self.frame = Some(frame);
            }
            if let (Some(texture), Some(frame)) = (&self.texture, &self.frame) {
                let media_rect = fit_rect(canvas, frame.width as f32, frame.height as f32);
                ui.painter().image(
                    texture.id(),
                    media_rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
        let progress = if live.transition_ms == 0 {
            1.0
        } else {
            (self.transition.elapsed().as_secs_f32() * 1000.0 / live.transition_ms as f32).min(1.0)
        };
        if visible(Layer::Slide) {
            if progress < 1.0
                && let Some(previous) = &self.previous
            {
                self.renderer.paint_slide(
                    ui,
                    canvas,
                    previous,
                    &RenderOptions {
                        opacity: 1.0 - progress,
                        ..Default::default()
                    },
                );
            }
            if let Some(current) = &self.current {
                self.renderer.paint_slide(
                    ui,
                    canvas,
                    current,
                    &RenderOptions {
                        opacity: progress,
                        ..Default::default()
                    },
                );
            }
        }
        if progress >= 1.0 {
            self.previous = None;
        }
        for layer in [Layer::Announcements, Layer::Props] {
            if visible(layer)
                && let Some(slides) = live.overlays.get(&layer)
            {
                for slide in slides {
                    self.renderer
                        .paint_slide(ui, canvas, slide, &Default::default());
                }
            }
        }
        if !live.message.is_empty() && visible(Layer::Messages) {
            let height = canvas.height() * 0.14;
            let banner = Rect::from_min_max(
                egui::pos2(canvas.left(), canvas.bottom() - height),
                canvas.right_bottom(),
            );
            ui.painter()
                .rect_filled(banner, 0.0, Color32::from_black_alpha(210));
            let text = RichText {
                text: live.message.clone(),
                font_size: height * 0.4,
                ..Default::default()
            };
            self.renderer
                .paint_text(ui, banner.shrink(height * 0.12), &text, 1.0);
        }
        if visible(Layer::Mask)
            && let Some(slides) = live.overlays.get(&Layer::Mask)
        {
            for slide in slides {
                self.renderer
                    .paint_slide(ui, canvas, slide, &Default::default());
            }
        }
    }

    fn stage(&mut self, ui: &mut egui::Ui, live: &LiveState, output: &OutputConfig) {
        if let Some(layout) = live
            .stage_assignments
            .get(&output.id)
            .and_then(|id| live.stage_layouts.iter().find(|l| &l.id == id))
        {
            let now = chrono::Local::now();
            self.renderer.paint_stage(
                ui,
                ui.max_rect(),
                layout,
                live,
                StageClock {
                    hour24: now.hour() as u8,
                    minute: now.minute() as u8,
                    second: now.second() as u8,
                },
            );
            return;
        }
        let now = chrono::Local::now();
        self.renderer.paint_builtin_stage(
            ui,
            ui.max_rect(),
            live,
            StageClock {
                hour24: now.hour() as u8,
                minute: now.minute() as u8,
                second: now.second() as u8,
            },
        );
    }
}
