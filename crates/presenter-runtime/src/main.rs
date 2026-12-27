#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, Result, bail};
use chrono::Timelike;
use std::io::Write;
mod calibration;
mod capture;
mod output;
mod video;
use egui::{Color32, Rect, Vec2};
use presenter_core::*;
use presenter_render::{RenderOptions, Renderer, fit_rect};
use presenter_runtime::{DEFAULT_PORT, SharedShow, media::spawn_supervisor, start_server};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

// The installer builds the cache before the user starts a show. Retry in
// the background at normal startup if the cache was cleared. Never open
// the workspace, a display or a network listener in the installer helper.
#[cfg(windows)]
fn prime_bundled_media(worker: &std::path::Path, show: Option<&SharedShow>) -> Result<()> {
    use std::process::{Command, Stdio};
    let bin = worker.parent().context("Missing media directory")?;
    anyhow::ensure!(
        bin.join("libexec/gstreamer-1.0/gst-plugin-scanner.exe")
            .is_file()
            && bin.join("lib/gstreamer-1.0").is_dir(),
        "Bundled media runtime unavailable"
    );
    let mut command = Command::new(worker);
    command
        .arg("--prime")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    presenter_media::configure_decoder(&mut command, None)?;
    let started = Instant::now();
    let mut child = command.spawn()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let _ = writeln!(
                    std::io::stderr(),
                    "Media initialization: {status}, {} ms",
                    started.elapsed().as_millis()
                );
                anyhow::ensure!(status.success(), "Media initialization failed");
                return Ok(());
            }
            Ok(None)
                if started.elapsed() < Duration::from_secs(90)
                    && !show.is_some_and(|s| s.shutdown.load(Ordering::Acquire)) =>
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("Media initialization interrupted");
            }
        }
    }
}

fn main() -> Result<()> {
    let mut port = DEFAULT_PORT;
    let mut headless = false;
    let mut capture_dir = None;
    let mut state_dir = None;
    let mut gst_plugin_path = None;
    let mut instance_id = "unbound".to_owned();
    let mut worker = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "presenter-media-worker.exe"
    } else {
        "presenter-media-worker"
    });
    #[cfg(windows)]
    if std::env::args().skip(1).eq(["--prepare-media"]) {
        return prime_bundled_media(&worker, None);
    }
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().context("--port requires a number")?.parse()?,
            "--headless" => headless = true,
            "--capture-dir" => {
                capture_dir = Some(PathBuf::from(
                    args.next()
                        .context("--capture-dir requires a fresh directory")?,
                ));
            }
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
                    "presenter-runtime [--port 18180] [--headless] [--capture-dir NEW_DIRECTORY] [--state-dir PATH] [--media-worker PATH] [--gst-plugin-path PATH] [--instance-id ID]\n\nOutput continues when the operator disconnects. POST /shutdown explicitly ends the show.\nNo state is restored or written unless --state-dir is provided."
                );
                return Ok(());
            }
            other => bail!("Unknown argument: {other}"),
        }
    }
    if gst_plugin_path.as_ref().is_some_and(|path| !path.is_dir()) {
        bail!("GStreamer plugin directory does not exist");
    }
    if let Some(path) = &capture_dir {
        std::fs::create_dir(path).context("create dedicated output verification directory")?;
    }
    let show = SharedShow::new(state_dir)?.with_instance_id(instance_id)?;
    let server = start_server(show.clone(), port)?;
    let channels = tempfile::Builder::new()
        .prefix("presenter-frames-")
        .tempdir()?;
    let recorder = capture::spawn(show.clone(), worker.clone(), gst_plugin_path.clone());
    #[cfg(windows)]
    let primer = (!headless && gst_plugin_path.is_none() && worker.is_file()).then(|| {
        let show = show.clone();
        let worker = worker.clone();
        std::thread::spawn(move || {
            if let Err(e) = prime_bundled_media(&worker, Some(&show))
                && !show.shutdown.load(Ordering::Acquire)
            {
                let _ = writeln!(std::io::stderr(), "Media initialization: {e}");
            }
        })
    });
    let media = spawn_supervisor(
        show.clone(),
        worker,
        channels.path().into(),
        gst_plugin_path,
    );
    let _ = writeln!(
        std::io::stderr(),
        "Presenter runtime listening on http://{} (PID {})",
        server.address,
        std::process::id()
    );
    let result = if headless {
        while !show.shutdown.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    } else {
        output::run(show.clone(), capture_dir)
    };
    if let Err(error) = &result {
        let _ = writeln!(std::io::stderr(), "Output window failed: {error}");
    }
    let _ = writeln!(
        std::io::stderr(),
        "Show stopped, closing display and media resources"
    );
    show.shutdown.store(true, Ordering::Relaxed);
    #[cfg(windows)]
    if let Some(task) = primer {
        task.join().ok();
    }
    recorder.join().ok();
    media.join().ok();
    server.thread.join().ok();
    result.context("Output window failed")
}

#[derive(Default)]
struct MediaTexture {
    last: std::sync::Weak<presenter_media::Frame>,
    fading: bool,
}
impl MediaTexture {
    fn changed(&self, latest: &Option<presenter_runtime::PublishedFrame>) -> bool {
        latest
            .as_ref()
            .is_some_and(|frame| !self.last.ptr_eq(&Arc::downgrade(&frame.pixels)))
    }
    fn paint(
        &mut self,
        ui: &egui::Ui,
        canvas: Rect,
        texture: &Option<video::Upload>,
        opacity: f32,
    ) -> Option<egui::epaint::PaintCallback> {
        self.fading = false;
        if opacity <= 0. {
            return None;
        }
        if let Some(texture) = texture {
            self.last = texture.last.clone();
            let (fading, foreground) = texture.paint(ui, canvas, opacity);
            self.fading = fading;
            foreground
        } else {
            self.last = std::sync::Weak::new();
            None
        }
    }
}
/// Routing changes are local to this viewport. Keep only layer states and
/// the old mask. The two live media textures remain shared by all outputs.
#[derive(Default)]
struct LookFade {
    active: Option<ScreenLook>,
    start: Option<Instant>,
    duration: Duration,
    previous: ScreenLook,
    mask: Option<Slide>,
    previous_mask: Option<Slide>,
}
impl LookFade {
    fn update(&mut self, output: &OutputConfig, mask: Option<&Slide>, now: Instant) -> bool {
        if self.active.as_ref().is_some_and(|route| {
            route.layers == output.layers
                && route.theme == output.theme
                && route.mask == output.mask
        }) {
            if self.mask.as_ref() != mask {
                self.mask = mask.cloned();
            }
            if self.progress(now) >= 1. {
                self.start = None;
                self.previous_mask = None;
            }
            return false;
        }
        let changed = self.active.is_some();
        self.previous = self.active.take().unwrap_or_default();
        self.active = Some(ScreenLook {
            layers: output.layers.clone(),
            mask: output.mask.clone(),
            theme: output.theme.clone(),
        });
        self.duration = Duration::from_millis(output.look_transition_ms.into());
        self.start = (changed && !self.duration.is_zero()).then_some(now);
        self.previous_mask = self.mask.take();
        self.mask = mask.cloned();
        changed
    }
    fn progress(&self, now: Instant) -> f32 {
        self.start.map_or(1., |t| {
            (now.saturating_duration_since(t).as_secs_f32() / self.duration.as_secs_f32()).min(1.)
        })
    }
    fn opacity(&self, layer: Layer, live: &LiveState, progress: f32) -> f32 {
        if live.layers.get(&layer) == Some(&false) {
            return 0.;
        }
        let old = self.previous.layers.get(&layer) != Some(&false);
        let new = self.active.as_ref().and_then(|v| v.layers.get(&layer)) != Some(&false);
        match (old, new) {
            (true, true) => 1.,
            (false, false) => 0.,
            (false, true) => progress,
            (true, false) => 1. - progress,
        }
    }
}

fn stage_layout_for<'a>(live: &'a LiveState, output: &OutputConfig) -> Option<&'a StageLayout> {
    if output.role != ScreenRole::Stage {
        return None;
    }
    let owner = output.projection.as_ref().map_or(&output.id, |p| &p.owner);
    let id = live.stage_assignments.get(owner)?;
    live.stage_layouts.iter().find(|l| &l.id == id)
}

fn stage_uses_screens(live: &LiveState, output: &OutputConfig) -> bool {
    stage_layout_for(live, output).is_some_and(|l| l.screen_preview_ids().next().is_some())
}

struct PaintState {
    renderer: Renderer,
    // Separate slide, build and look transitions per logical source. Entries
    // are only fed to audience(), so a Stage can never render another Stage.
    screens: std::collections::HashMap<String, PaintState>,
    background: MediaTexture,
    announcements: MediaTexture,
    current: Option<Slide>,
    build_active: bool,
    build_opacity: Vec<f32>,
    previous_build: Vec<f32>,
    previous: Option<Slide>,
    transition: Instant,
    duration: Duration,
    look: LookFade,
}
impl Default for PaintState {
    fn default() -> Self {
        Self {
            renderer: Renderer::default(),
            screens: Default::default(),
            background: MediaTexture::default(),
            announcements: MediaTexture::default(),
            current: None,
            build_active: false,
            build_opacity: vec![],
            previous_build: vec![],
            previous: None,
            transition: Instant::now(),
            duration: Duration::ZERO,
            look: LookFade::default(),
        }
    }
}
impl PaintState {
    fn animating(&self) -> bool {
        self.build_active
            || self.background.fading
            || self.announcements.fading
            || self.transition.elapsed() < self.duration
            || self.look.progress(Instant::now()) < 1.
    }
    fn audience(
        &mut self,
        ui: &mut egui::Ui,
        live: &LiveState,
        output: &OutputConfig,
        uploads: &[Option<video::Upload>; 2],
    ) {
        let [w, h] = output.logical_size();
        let canvas = fit_rect(ui.max_rect(), w as f32, h as f32);
        let now = Instant::now();
        let mask = live.overlays.get(&Layer::Mask).and_then(|m| m.first());
        let changed = self.look.update(output, mask, now);
        let fade = self.look.progress(now);
        let opacity = |layer| self.look.opacity(layer, live, fade);
        if opacity(Layer::ScreenColor) > 0.
            && (output.calibration.alpha == AlphaMode::None
                || output.calibration.background.is_some())
        {
            let [r, g, b, a] = output.calibration.background.unwrap_or(live.screen_color);
            ui.painter().rect_filled(
                canvas,
                0.,
                Color32::from_rgba_unmultiplied(r, g, b, a)
                    .gamma_multiply(opacity(Layer::ScreenColor)),
            );
        }
        let slide = live
            .current
            .as_ref()
            .filter(|_| output.layers.get(&Layer::Slide) != Some(&false));
        if slide != self.current.as_ref() {
            self.previous_build = std::mem::take(&mut self.build_opacity);
            self.previous = self.current.take();
            self.current = slide.cloned();
            self.transition = now;
            self.duration = Duration::from_millis(
                if changed {
                    output.look_transition_ms
                } else {
                    live.transition_ms
                }
                .into(),
            );
        }
        (self.build_opacity, self.build_active) = slide
            .map(|s| s.build_factors(&live.builds))
            .unwrap_or_default();
        // Foreground cues cover the slide, but remain below announcements,
        // props and the safety mask. Keep the old frame's order during preroll.
        let media_opacity = if live.media.is_some() {
            opacity(Layer::Media)
        } else {
            0.
        };
        let foreground = self
            .background
            .paint(ui, canvas, &uploads[0], media_opacity);
        let progress = if self.duration.is_zero() {
            1.
        } else {
            (self.transition.elapsed().as_secs_f32() / self.duration.as_secs_f32()).min(1.)
        };
        if !live.stage_only && live.layers.get(&Layer::Slide) != Some(&false) {
            if progress < 1.0
                && let Some(previous) = &self.previous
            {
                self.renderer.paint_slide(
                    ui,
                    canvas,
                    previous,
                    &RenderOptions {
                        opacity: 1.0 - progress,
                        build_opacity: self.previous_build.clone(),
                        transparent_background: live.ignore_background,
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
                        build_opacity: self.build_opacity.clone(),
                        transparent_background: live.ignore_background,
                        ..Default::default()
                    },
                );
            }
        }
        if progress >= 1.0 {
            self.previous = None;
        }
        if let Some(frame) = foreground {
            ui.painter().add(frame);
        }
        if let Some(frame) = self.announcements.paint(
            ui,
            canvas,
            &uploads[1],
            if live.announcement_media.is_some() {
                opacity(Layer::Announcements)
            } else {
                0.
            },
        ) {
            ui.painter().add(frame);
        }
        for layer in [Layer::Announcements, Layer::Props] {
            if opacity(layer) > 0.
                && let Some(slides) = live.overlays.get(&layer)
            {
                for slide in slides {
                    self.renderer.paint_slide(
                        ui,
                        canvas,
                        slide,
                        &RenderOptions {
                            opacity: opacity(layer)
                                * if layer == Layer::Props {
                                    live.prop_opacity(&slide.id)
                                } else {
                                    1.
                                },
                            ..Default::default()
                        },
                    );
                }
            }
        }
        let message_alpha = opacity(Layer::Messages);
        if message_alpha > 0.
            && let Some(slide) = live.message_slide()
        {
            self.renderer.paint_slide(
                ui,
                canvas,
                &slide,
                &RenderOptions {
                    opacity: message_alpha,
                    ..Default::default()
                },
            );
        } else if !live.message.is_empty() && message_alpha > 0. {
            let height = canvas.height() * 0.14;
            let banner = Rect::from_min_max(
                egui::pos2(canvas.left(), canvas.bottom() - height),
                canvas.right_bottom(),
            );
            ui.painter().rect_filled(
                banner,
                0.0,
                Color32::from_black_alpha(210).gamma_multiply(message_alpha),
            );
            let text = RichText {
                text: live.message.clone(),
                font_size: height * 0.4,
                ..Default::default()
            };
            self.renderer
                .paint_text(ui, banner.shrink(height * 0.12), &text, message_alpha);
        }
        if !live.stage_only
            && opacity(Layer::Slide) > 0.
            && live.current.is_some()
            && !live.credit.is_empty()
        {
            if let Some(credit) = &live.credit_slide {
                self.renderer.paint_slide(
                    ui,
                    canvas,
                    credit,
                    &RenderOptions {
                        opacity: opacity(Layer::Slide),
                        transparent_background: true,
                        ..Default::default()
                    },
                );
            } else {
                ui.painter().text(
                    canvas.right_bottom() - Vec2::splat(canvas.height() * 0.022),
                    egui::Align2::RIGHT_BOTTOM,
                    &live.credit,
                    egui::FontId::proportional(canvas.height() * 0.023),
                    Color32::WHITE.gamma_multiply(opacity(Layer::Slide)),
                );
            }
        }
        let alpha = opacity(Layer::Mask);
        let mask_changed = self.look.previous.mask != output.mask;
        if alpha > 0.
            && mask_changed
            && fade < 1.
            && let Some(previous) = &self.look.previous_mask
        {
            self.renderer.paint_slide(
                ui,
                canvas,
                previous,
                &RenderOptions {
                    opacity: alpha * (1. - fade),
                    ..Default::default()
                },
            );
        }
        if alpha > 0.
            && let Some(slides) = live.overlays.get(&Layer::Mask)
        {
            for slide in slides {
                self.renderer.paint_slide(
                    ui,
                    canvas,
                    slide,
                    &RenderOptions {
                        opacity: if mask_changed { alpha * fade } else { alpha },
                        ..Default::default()
                    },
                );
            }
        }
    }

    fn stage(
        &mut self,
        ui: &mut egui::Ui,
        live: &LiveState,
        output: &OutputConfig,
        workspace: &Workspace,
        sources: &[OutputConfig],
        uploads: &[Option<video::Upload>; 2],
    ) {
        let now = chrono::Local::now();
        let clock = StageClock {
            hour24: now.hour() as u8,
            minute: now.minute() as u8,
            second: now.second() as u8,
        };
        let Some(layout) = stage_layout_for(live, output) else {
            self.screens.clear();
            self.renderer
                .paint_builtin_stage(ui, ui.max_rect(), live, clock);
            return;
        };
        // Do not keep a transition frame from a disconnected or unassigned source.
        self.screens.retain(|id, _| {
            stage_preview_output(sources, id).is_some()
                && layout.screen_preview_ids().any(|source| source == id)
        });
        let screens = &mut self.screens;
        self.renderer.paint_stage_with_screens(
            ui,
            ui.max_rect(),
            layout,
            live,
            clock,
            |renderer, child, id| {
                let Some(source) = stage_preview_output(sources, id) else {
                    return;
                };
                let [w, h] = source.logical_size();
                let canvas = fit_rect(child.max_rect(), w as f32, h as f32);
                child.set_clip_rect(child.clip_rect().intersect(canvas));
                let mut composed = live.clone();
                workspace.compose_look(&mut composed, source);
                let screen = screens.entry(id.to_owned()).or_default();
                screen
                    .renderer
                    .set_workspace_fonts(renderer.workspace_fonts());
                screen.audience(child, &composed, source, uploads);
                if live.test.matches(source) && (live.test.shown || live.test.identify) {
                    screen.renderer.test_card(
                        child,
                        canvas,
                        &live.test,
                        source,
                        child.input(|i| i.time as f32),
                    );
                }
            },
        );
    }
}

#[cfg(test)]
mod paint_tests {
    use super::*;
    #[test]
    fn stage_screen_preview_uses_selected_logical_layers_and_resets_without_recursion() {
        let mut audience = OutputConfig::placeholder("Main", ScreenRole::Audience);
        audience.enabled = true;
        audience.width = 640;
        audience.height = 480;
        audience.layers.insert(Layer::Slide, false);
        let stage = OutputConfig::placeholder("Stage", ScreenRole::Stage);
        let mut layout = current_next_layout();
        layout.slide.objects.truncate(1);
        layout.bindings = vec![StageBinding {
            object_id: layout.slide.objects[0].id.clone(),
            source: StageSource::ScreenPreview {
                output_id: audience.id.clone(),
            },
        }];
        let mut slide = Slide::text("", "", "");
        slide.objects.clear();
        slide.background = [255, 0, 0, 255];
        let mut announcement = slide.clone();
        announcement.background = [0, 255, 0, 255];
        let mut live = LiveState {
            current: Some(slide),
            outputs: vec![stage.clone(), audience.clone()],
            stage_assignments: [(stage.id.clone(), layout.id.clone())].into(),
            stage_layouts: vec![layout],
            overlays: [(Layer::Announcements, vec![announcement])].into(),
            ..Default::default()
        };
        let mut paint = PaintState::default();
        let ctx = egui::Context::default();
        let ws = Workspace::default();
        let render = |live: &LiveState, paint: &mut PaintState| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(640., 360.))),
                    ..Default::default()
                },
                |ui| {
                    paint.stage(ui, live, &stage, &ws, &live.outputs, &[None, None]);
                },
            );
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.fill == Color32::GREEN || r.fill == Color32::RED => {
                        Some(r.fill)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(stage_uses_screens(&live, &stage));
        assert_eq!(render(&live, &mut paint), [Color32::GREEN]);
        assert_eq!(paint.screens.len(), 1);
        live.outputs[1].layers.insert(Layer::Announcements, false);
        live.outputs[1].layers.insert(Layer::Slide, true);
        assert_eq!(render(&live, &mut paint), [Color32::RED]);
        live.stage_only = true;
        assert!(render(&live, &mut paint).is_empty());
        live.stage_only = false;
        live.outputs[1].enabled = false;
        assert!(render(&live, &mut paint).is_empty() && paint.screens.is_empty());
        live.outputs[1].enabled = true;
        live.stage_layouts[0].bindings[0].source = StageSource::ScreenPreview {
            output_id: stage.id.clone(),
        };
        assert!(render(&live, &mut paint).is_empty() && paint.screens.is_empty());
    }

    #[test]
    fn fades_are_viewport_local_and_never_unhide_a_cleared_layer() {
        let now = Instant::now();
        let mut look = LookFade::default();
        let mut live = LiveState::default();
        let mut screen = OutputConfig::placeholder("Screen", ScreenRole::Audience);
        assert!(!look.update(&screen, None, now));
        screen.look_transition_ms = 400;
        screen.layers.insert(Layer::Media, false);
        assert!(look.update(&screen, None, now));
        let midway = now + Duration::from_millis(200);
        assert!(!look.update(&screen, None, midway));
        assert_eq!(
            look.opacity(Layer::Media, &live, look.progress(midway)),
            0.5
        );
        assert_eq!(
            look.opacity(Layer::Messages, &live, look.progress(midway)),
            1.
        );
        live.layers.insert(Layer::Media, false);
        assert_eq!(look.opacity(Layer::Media, &live, look.progress(midway)), 0.);
        look.update(&screen, None, now + Duration::from_millis(401));
        assert_eq!(look.progress(now), 1.);
    }
}
