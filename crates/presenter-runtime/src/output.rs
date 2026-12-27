//! Native output windows. The event loop lives as long as the show, including
//! intervals when no system window is open. No hidden parent needs repainting.
use super::*;
use eframe::egui_wgpu::{self, winit::Painter};
use std::{collections::HashMap, num::NonZeroU32, path::Path};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    monitor::MonitorHandle,
    window::{Fullscreen, Window, WindowId},
};

const REFRESH: Duration = Duration::from_millis(16);
struct OutputWindow {
    window: Arc<Window>,
    config: OutputConfig,
    viewport: egui::ViewportId,
    paint: PaintState,
    post: Option<calibration::Post>,
    pending_frames: u8,
    frames: u64,
    media_frames: [u64; 2],
    submitted: [std::sync::Weak<presenter_media::Frame>; 2],
    recent: std::collections::VecDeque<Instant>,
    captured_revision: Option<u64>,
    last_draw: Instant,
    last_revision: Option<u64>,
    last_clock_second: i64,
    occluded: bool,
}
struct Displays {
    show: SharedShow,
    context: egui::Context,
    painter: Option<Painter>,
    uploads: [Option<video::Upload>; 2],
    windows: HashMap<String, OutputWindow>,
    monitors: Vec<(DisplayInfo, MonitorHandle)>,
    failures: HashMap<String, (OutputConfig, Instant)>,
    next_scan: Instant,
    next_frame: Instant,
    capture_dir: Option<PathBuf>,
    surface_failed: Arc<std::sync::atomic::AtomicBool>,
    suspended: bool,
}

pub(super) fn run(show: SharedShow, capture_dir: Option<PathBuf>) -> Result<()> {
    let event_loop = EventLoop::new().context("create native output event loop")?;
    // Wake on publication instead of waiting the remainder of a 16 ms
    // poll period. Winit coalesces redraws and throttles Wayland surfaces.
    let proxy = event_loop.create_proxy();
    if std::env::var_os("EKKYA_POLL_VIDEO").is_none() {
        let _ = show.frame_event.set(Box::new(move || {
            let _ = proxy.send_event(());
        }));
    }
    let now = Instant::now();
    let mut app = Displays {
        show,
        context: egui::Context::default(),
        painter: None,
        uploads: [None, None],
        windows: HashMap::new(),
        monitors: vec![],
        failures: HashMap::new(),
        next_scan: now,
        next_frame: now,
        capture_dir,
        surface_failed: Default::default(),
        suspended: false,
    };
    event_loop.run_app(&mut app).context("output event loop")?;
    if !app.show.shutdown.load(Ordering::Relaxed) {
        bail!("Output event loop stopped without a shutdown request");
    }
    Ok(())
}

fn display_target<'a>(
    output: &OutputConfig,
    monitors: &'a [(DisplayInfo, MonitorHandle)],
) -> Result<Option<&'a MonitorHandle>> {
    if let OutputTarget::System {
        monitor: Some(id), ..
    } = &output.target
    {
        return monitors
            .iter()
            .find(|(info, _)| &info.id == id)
            .map(|(_, monitor)| Some(monitor))
            .context("Assigned display is disconnected");
    }
    Ok(None)
}

fn preview_size(output: &OutputConfig) -> LogicalSize<f64> {
    let scale = (960.0 / output.width.max(1) as f64)
        .min(600.0 / output.height.max(1) as f64)
        .min(1.);
    LogicalSize::new(
        (output.width as f64 * scale).max(160.),
        (output.height as f64 * scale).max(90.),
    )
}

// Windowed previews are opened explicitly from the operator menu. Windows
// otherwise stacks the new, non-activating window behind its maximized editor.
#[cfg(windows)]
fn present_mirror(window: &Window) {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::WindowsAndMessaging::{
            GetCursorPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
        },
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return;
    };
    let mut at = POINT::default();
    let mut monitor = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let size = window.outer_size();
    // SAFETY: window owns this HWND on the current thread. Both output buffers
    // are valid for these synchronous calls. Never pin a preview above other apps.
    unsafe {
        if GetCursorPos(&mut at) == 0 {
            return;
        }
        let display = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        if display.is_null() || GetMonitorInfoW(display, &mut monitor) == 0 {
            return;
        }
        let work = monitor.rcWork;
        let x = work.left + (work.right - work.left - size.width as i32).max(0) / 2;
        let y = work.top + (work.bottom - work.top - size.height as i32).max(0) / 2;
        SetWindowPos(
            native.hwnd.get() as _,
            HWND_TOP,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

impl Displays {
    fn scan(&mut self, events: &ActiveEventLoop) {
        let primary = events.primary_monitor();
        let mut handles: Vec<_> = events.available_monitors().collect();
        handles.sort_by_key(|m| (m.name(), m.position().x, m.position().y));
        let mut monitors = vec![];
        for (index, handle) in handles.iter().enumerate() {
            let size = handle.size();
            let name = handle
                .name()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Display {}", index + 1));
            // Never redirect an unplugged projector to the operator's screen.
            let id = if handles.iter().filter(|m| m.name() == handle.name()).count() > 1
                || handle.name().is_none()
            {
                let pos = handle.position();
                format!("{name}@{},{}", pos.x, pos.y)
            } else {
                name.clone()
            };
            monitors.push((
                DisplayInfo {
                    id,
                    name,
                    width: size.width,
                    height: size.height,
                    primary: primary.as_ref() == Some(handle),
                },
                handle.clone(),
            ));
        }
        if monitors != self.monitors {
            self.failures.clear();
            self.show
                .displays
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .monitors = monitors.iter().map(|(d, _)| d.clone()).collect();
            self.monitors = monitors;
        }
        self.next_scan = Instant::now() + Duration::from_secs(1);
    }
    fn open(&mut self, events: &ActiveEventLoop, config: &OutputConfig) -> Result<OutputWindow> {
        let target = display_target(config, &self.monitors)?.cloned();
        let fullscreen = matches!(
            config.target,
            OutputTarget::System {
                fullscreen: true,
                ..
            }
        );
        let mirror = self.show.mirror_source(&config.id).is_some();
        let attributes = Window::default_attributes()
            .with_decorations(!mirror)
            .with_title(format!("Ekkya Studio · {}", config.name))
            .with_active(false)
            .with_inner_size(if mirror {
                LogicalSize::new(
                    1000.,
                    1000. * config.height as f64 / config.width.max(1) as f64,
                )
            } else {
                preview_size(config)
            })
            .with_min_inner_size(LogicalSize::new(160., 90.))
            .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(target)));
        #[cfg(target_os = "linux")]
        let attributes = {
            use winit::platform::{
                wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11,
            };
            let attrs =
                WindowAttributesExtWayland::with_name(attributes, DESKTOP_ID, "ekkya-studio");
            WindowAttributesExtX11::with_name(attrs, DESKTOP_ID, "ekkya-studio")
        };
        static ICON: std::sync::OnceLock<Option<winit::window::Icon>> = std::sync::OnceLock::new();
        let icon = ICON.get_or_init(|| {
            let img = image::load_from_memory(include_bytes!(
                "../../../apps/presenter/assets/app-icon.png"
            ))
            .ok()?
            .into_rgba8();
            let (width, height) = img.dimensions();
            winit::window::Icon::from_rgba(img.into_raw(), width, height).ok()
        });
        let attributes = attributes.with_window_icon(icon.clone());
        let window = Arc::new(
            events
                .create_window(attributes)
                .context("open output window")?,
        );
        if fullscreen {
            window.set_cursor_visible(false);
        }
        let viewport = egui::ViewportId::from_hash_of(&config.id);
        let painter = self.painter.get_or_insert_with(|| {
            let mut options = egui_wgpu::WgpuConfiguration {
                wgpu_setup: egui_wgpu::WgpuSetup::from_display_handle(
                    events.owned_display_handle(),
                ),
                ..Default::default()
            };
            if std::env::var_os("EKKYA_TEST_NO_VSYNC").is_some() {
                options.surface.present_mode = egui_wgpu::wgpu::PresentMode::AutoNoVsync;
            }
            let fallback = options.on_surface_status.clone();
            let failed = self.surface_failed.clone();
            options.on_surface_status = Arc::new(move |status| {
                failed.store(true, Ordering::Relaxed);
                fallback(status)
            });
            pollster::block_on(Painter::new(
                self.context.clone(),
                options,
                false,
                Default::default(),
            ))
        });
        pollster::block_on(painter.set_window(viewport, Some(window.clone())))
            .context("attach output surface")?;
        Ok(OutputWindow {
            window,
            viewport,
            config: config.clone(),
            paint: PaintState::default(),
            post: None,
            pending_frames: 0,
            frames: 0,
            media_frames: [0, 0],
            submitted: Default::default(),
            recent: Default::default(),
            captured_revision: None,
            last_draw: Instant::now() - Duration::from_secs(1),
            last_revision: None,
            last_clock_second: -1,
            occluded: false,
        })
    }
    fn discard_stale_surfaces(&mut self) {
        if let Some(painter) = &mut self.painter {
            painter.gc_viewports(&self.windows.values().map(|view| view.viewport).collect());
        }
    }
    fn synchronize(&mut self, events: &ActiveEventLoop, live: &LiveState) {
        let enabled: Vec<_> = live
            .outputs
            .iter()
            .filter(|o| o.enabled && matches!(o.target, OutputTarget::System { .. }))
            .collect();
        self.failures
            .retain(|id, _| enabled.iter().any(|o| &o.id == id));
        let previous = self.windows.len();
        self.windows.retain(|id, view| {
            enabled.iter().any(|o| {
                &o.id == id
                    && o.target == view.config.target
                    && display_target(o, &self.monitors).is_ok()
            })
        });
        if previous != self.windows.len() {
            self.discard_stale_surfaces();
        }
        self.show
            .displays
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .windows
            .retain(|id, _| enabled.iter().any(|o| &o.id == id));
        for config in enabled {
            if let Some(view) = self.windows.get_mut(&config.id) {
                if view.config != *config {
                    view.window
                        .set_title(&format!("Ekkya Studio · {}", config.name));
                    if (view.config.width, view.config.height) != (config.width, config.height)
                        && view.window.fullscreen().is_none()
                    {
                        let _ = view.window.request_inner_size(preview_size(config));
                    }
                    view.config = config.clone();
                    view.last_revision = None;
                }
                continue;
            }
            if self
                .failures
                .get(&config.id)
                .is_some_and(|(failed, until)| failed == config && *until > Instant::now())
            {
                continue;
            }
            match self.open(events, config) {
                Ok(view) => {
                    self.failures.remove(&config.id);
                    self.show
                        .displays
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .windows
                        .insert(config.id.clone(), Default::default());
                    view.window.request_redraw();
                    self.windows.insert(config.id.clone(), view);
                }
                Err(error) => {
                    let message = format!("{error:#}");
                    if !self.failures.contains_key(&config.id) {
                        let _ = writeln!(
                            std::io::stderr(),
                            "Could not open output {}: {message}",
                            config.id
                        );
                    }
                    self.failures.insert(
                        config.id.clone(),
                        (config.clone(), Instant::now() + Duration::from_secs(3)),
                    );
                    self.show
                        .displays
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .windows
                        .insert(
                            config.id.clone(),
                            OutputWindowStatus {
                                error: Some(message),
                                ..Default::default()
                            },
                        );
                }
            }
        }
    }
    fn draw(&mut self, id: &str) {
        let Some(view) = self.windows.get_mut(id) else {
            return;
        };
        let Some(painter) = self.painter.as_mut() else {
            return;
        };
        let size = view.window.inner_size();
        if size.width == 0 || size.height == 0 || view.occluded {
            return;
        }
        let mut live = self.show.display_snapshot();
        let Some(config) = live
            .outputs
            .iter()
            .find(|o| o.id == id && o.enabled && o.target == view.config.target)
            .cloned()
        else {
            return;
        };
        let output = &config;
        let (ws, fonts, sources) = {
            let state = self.show.inner.lock().unwrap_or_else(|e| e.into_inner());
            // display_snapshot expands device tiles and transient mirrors.
            // Bind only to configured logical screens, before calibration.
            let sources = if stage_uses_screens(&live, output) {
                state.live.outputs.clone()
            } else {
                Vec::new()
            };
            (state.workspace.clone(), state.fonts.clone(), sources)
        };
        let preview = stage_layout_for(&live, output).is_some_and(|layout| {
            layout
                .screen_preview_ids()
                .any(|id| stage_preview_output(&sources, id).is_some())
        });
        view.paint.renderer.set_workspace_fonts(fonts);
        if output.role == ScreenRole::Audience && (live.current.is_some() || output.mask.is_some())
        {
            ws.compose_look(&mut live, output);
        }
        // The compositor may skip one or more callbacks. Upload only when
        // a surface can actually draw, and select the freshest published frame.
        if (output.role == ScreenRole::Audience || preview)
            && let Some(state) = painter.render_state()
        {
            for (i, layer, slot, media) in [
                (0, Layer::Media, &self.show.latest_frame, &live.media),
                (
                    1,
                    Layer::Announcements,
                    &self.show.announcement_frame,
                    &live.announcement_media,
                ),
            ] {
                if media.is_some()
                    && live.layers.get(&layer) != Some(&false)
                    && (preview || output.layers.get(&layer) != Some(&false))
                {
                    let frame = slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    if let Some(frame) = frame {
                        let fade = if i == 0 { live.media_transition_ms } else { 0 };
                        video::Upload::update(
                            &mut self.uploads[i],
                            &state,
                            &frame.pixels,
                            frame.presentation,
                            fade,
                        );
                    }
                }
            }
        }
        let source = self.show.mirror_source(id).or_else(|| {
            output
                .projection
                .as_ref()
                .map(|p| p.owner.clone())
                .filter(|s| s != id)
        });
        let source_config = source
            .as_ref()
            .and_then(|key| live.outputs.iter().find(|o| o.id == *key))
            .unwrap_or(output);
        let rect = Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(size.width as f32, size.height as f32),
        );
        let input = egui::RawInput {
            screen_rect: Some(rect),
            max_texture_side: painter.max_texture_side(),
            ..Default::default()
        };
        let now = Instant::now();
        view.recent
            .retain(|t| now.duration_since(*t) < Duration::from_secs(1));
        view.recent.push_back(now);
        let mut painted = self.context.run_ui(input, |ui| {
            if output.calibration.alpha == AlphaMode::None {
                ui.painter().rect_filled(rect, 0., Color32::BLACK);
            }
            match output.role {
                ScreenRole::Audience => view.paint.audience(ui, &live, output, &self.uploads),
                ScreenRole::Stage => {
                    view.paint
                        .stage(ui, &live, output, &ws, &sources, &self.uploads)
                }
            }
            if live.test.matches(source_config) && (live.test.shown || live.test.identify) {
                view.paint.renderer.test_card(
                    ui,
                    {
                        let [w, h] = output.logical_size();
                        fit_rect(rect, w as f32, h as f32)
                    },
                    &live.test,
                    source_config,
                    ui.input(|i| i.time as f32),
                );
            }
            if live.stats {
                let size_text = format!(
                    "{} × {}    {} fps",
                    size.width,
                    size.height,
                    view.recent.len()
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(egui::pos2(8., 8.), Vec2::new(242., 31.)),
                    3.,
                    Color32::from_black_alpha(196),
                );
                ui.painter().text(
                    egui::pos2(16., 23.),
                    egui::Align2::LEFT_CENTER,
                    size_text,
                    egui::FontId::monospace(16.),
                    Color32::WHITE,
                );
            }
        });
        let mut primitives = self
            .context
            .tessellate(painted.shapes, painted.pixels_per_point);
        let dims = [size.width, size.height];
        if view.last_revision != Some(live.revision) {
            view.pending_frames = output.calibration.delay_frames;
        } else {
            view.pending_frames = view.pending_frames.saturating_sub(1);
        }
        if (output.projection.is_some() || calibration::enabled(&output.calibration))
            && let Some(state) = painter.render_state()
        {
            let delay = output.calibration.delay_frames;
            if (u64::from(delay) + 2) * u64::from(size.width) * u64::from(size.height) * 4
                > 384 * 1024 * 1024
            {
                self.show
                    .displays
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .windows
                    .insert(
                        id.into(),
                        OutputWindowStatus {
                            error: Some("Display delay exceeds the 384 MiB frame budget".into()),
                            ..Default::default()
                        },
                    );
                return;
            }
            if view.post.as_ref().is_none_or(|p| !p.matches(dims, delay)) {
                view.post = Some(calibration::Post::new(state, dims, delay));
            }
            if let Some(post) = view.post.as_mut() {
                primitives = post.apply(output, &primitives, &mut painted.textures_delta);
            }
        } else {
            view.post = None;
        }
        let capture = self.capture_dir.is_some()
            && view.pending_frames == 0
            && view.captured_revision != Some(live.revision)
            && (output.role == ScreenRole::Stage || !view.paint.animating());
        let capture_data = if capture {
            vec![egui::UserData::new((view.viewport, live.revision))]
        } else {
            vec![]
        };
        self.surface_failed.store(false, Ordering::Relaxed);
        painter.paint_and_update_textures(
            view.viewport,
            painted.pixels_per_point,
            [0., 0., 0., 1.],
            &primitives,
            &mut painted.textures_delta,
            capture_data,
            &view.window,
        );
        painted.textures_delta.clear();
        view.last_draw = Instant::now();
        if self.surface_failed.load(Ordering::Relaxed) {
            view.last_revision = None;
            return;
        }
        if capture {
            view.captured_revision = Some(live.revision);
        }
        #[cfg(windows)]
        if view.frames == 0 && self.show.mirror_source(id).is_some() {
            present_mirror(&view.window);
        }
        view.last_revision = Some(live.revision);
        view.last_clock_second = chrono::Local::now().timestamp();
        view.frames = view.frames.saturating_add(1);
        let monitor = view.window.current_monitor().and_then(|m| {
            self.monitors
                .iter()
                .find(|(_, h)| *h == m)
                .map(|(info, _)| info.id.clone())
        });
        let error = view.paint.renderer.take_errors().into_iter().last();
        for (index, last) in [&view.paint.background.last, &view.paint.announcements.last]
            .into_iter()
            .enumerate()
        {
            if !last.ptr_eq(&view.submitted[index]) {
                if !last.ptr_eq(&std::sync::Weak::new()) {
                    view.media_frames[index] = view.media_frames[index].saturating_add(1);
                }
                view.submitted[index] = last.clone();
            }
        }
        let status = OutputWindowStatus {
            source,
            frames: view.frames,
            media_frames: view.media_frames[0],
            announcement_frames: view.media_frames[1],
            revision: live.revision,
            width: size.width,
            height: size.height,
            monitor,
            error,
        };
        self.show
            .displays
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .windows
            .insert(id.to_owned(), status);
    }
    fn collect_captures(&mut self, dir: &Path) {
        let Some(painter) = self.painter.as_mut() else {
            return;
        };
        let mut events = vec![];
        painter.handle_screenshots(&mut events);
        for event in events {
            if let egui::Event::Screenshot {
                image, user_data, ..
            } = event
                && let Some((viewport, revision)) = user_data
                    .data
                    .as_ref()
                    .and_then(|value| value.downcast_ref::<(egui::ViewportId, u64)>())
            {
                let path = dir.join(format!("output-{:016x}-{revision}.png", viewport.0.value()));
                let rgba: Vec<_> = image
                    .pixels
                    .iter()
                    .flat_map(|pixel| pixel.to_array())
                    .collect();
                if let Err(error) = image::save_buffer(
                    &path,
                    &rgba,
                    image.size[0] as u32,
                    image.size[1] as u32,
                    image::ColorType::Rgba8,
                ) {
                    let _ = writeln!(std::io::stderr(), "Output capture failed: {error}");
                }
            }
        }
    }
}

impl ApplicationHandler for Displays {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.suspended = false;
        self.scan(events);
        self.next_frame = Instant::now();
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.suspended = true;
        self.windows.clear();
        self.discard_stale_surfaces();
        self.show
            .displays
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .windows
            .clear();
    }
    fn window_event(&mut self, _: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
        let Some(id) = self
            .windows
            .iter()
            .find_map(|(id, v)| (v.window.id() == window_id).then(|| id.clone()))
        else {
            return;
        };
        match event {
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && event.logical_key
                        == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)
                    && self.show.close_mirror(&id) =>
            {
                self.windows.remove(&id);
                self.discard_stale_surfaces();
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button,
                ..
            } if self.show.mirror_source(&id).is_some() => {
                if let Some(view) = self.windows.get(&id) {
                    match button {
                        winit::event::MouseButton::Left => {
                            let _ = view.window.drag_window();
                        }
                        winit::event::MouseButton::Right => {
                            let _ = view
                                .window
                                .drag_resize_window(winit::window::ResizeDirection::SouthEast);
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::CloseRequested => {
                // An output may close independently. Do not overwrite a simultaneous
                // reconfiguration of another output with a stale list of screens.
                self.show.close_output(&id);
                self.windows.remove(&id);
                self.discard_stale_surfaces();
            }
            WindowEvent::Destroyed => {
                self.windows.remove(&id);
                self.discard_stale_surfaces();
            }
            WindowEvent::Resized(size) => {
                if let Some(view) = self.windows.get_mut(&id)
                    && let (Some(w), Some(h)) =
                        (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                    && let Some(painter) = &mut self.painter
                {
                    painter.on_window_resized(view.viewport, w, h);
                    view.last_revision = None;
                    view.window.request_redraw();
                }
            }
            WindowEvent::Occluded(value) => {
                if let Some(view) = self.windows.get_mut(&id) {
                    view.occluded = value;
                    view.last_revision = None;
                    if !value {
                        view.window.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => self.draw(&id),
            _ => {}
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        self.show.frame_pending.store(false, Ordering::Release);
        self.next_frame = Instant::now();
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.show.shutdown.load(Ordering::Relaxed) {
            events.exit();
            return;
        }
        let now = Instant::now();
        if now >= self.next_frame && !self.suspended {
            if now >= self.next_scan {
                self.scan(events);
            }
            let live = self.show.display_snapshot();
            self.synchronize(events, &live);
            let second = chrono::Local::now().timestamp();
            let latest = self
                .show
                .latest_frame
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let announcement = self
                .show
                .announcement_frame
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            for (i, layer, media) in [
                (0, Layer::Media, &live.media),
                (1, Layer::Announcements, &live.announcement_media),
            ] {
                if media.is_none()
                    || live.layers.get(&layer) == Some(&false)
                    || !self.windows.values().any(|v| {
                        !v.paint.screens.is_empty()
                            || v.config.role == ScreenRole::Audience
                                && (v.config.layers.get(&layer) != Some(&false)
                                    || v.paint.look.start.is_some()
                                    || v.last_revision != Some(live.revision))
                    })
                {
                    self.uploads[i] = None;
                }
            }
            for view in self.windows.values() {
                let stage = view.config.role == ScreenRole::Stage;
                let preview_changed = stage
                    && !view.paint.screens.is_empty()
                    && (live.prop_animating()
                        || (live.test.shown && live.test.pattern.animated())
                        || view.paint.screens.values().any(|screen| {
                            screen.animating()
                                || screen.previous.is_some()
                                || screen.look.start.is_some()
                                || (live.media.is_some()
                                    && screen.look.opacity(Layer::Media, &live, 1.) > 0.
                                    && screen.background.changed(&latest))
                                || (live.announcement_media.is_some()
                                    && screen.look.opacity(Layer::Announcements, &live, 1.) > 0.
                                    && screen.announcements.changed(&announcement))
                        }));
                let changed = preview_changed
                    || live.stats
                    || (live.test.shown
                        && live.test.pattern.animated()
                        && live.test.matches(&view.config))
                    || view.pending_frames > 0
                    || view.last_revision != Some(live.revision)
                    || (!stage && live.prop_animating())
                    || (stage && view.last_clock_second != second)
                    || (stage
                        && live.video_remaining_seconds.is_some()
                        && view.last_draw.elapsed() >= Duration::from_millis(200))
                    || (stage
                        && live.timers.iter().any(|t| t.running)
                        && view.last_draw.elapsed() >= Duration::from_millis(100))
                    || (!stage
                        && (view.paint.previous.is_some()
                            || view.paint.look.start.is_some()
                            || view.paint.animating()))
                    || (!stage
                        && view.paint.background.changed(&latest)
                        && live.media.is_some()
                        && view.config.layers.get(&Layer::Media) != Some(&false)
                        && live.layers.get(&Layer::Media) != Some(&false))
                    || (!stage
                        && view.paint.announcements.changed(&announcement)
                        && live.announcement_media.is_some()
                        && view.config.layers.get(&Layer::Announcements) != Some(&false)
                        && live.layers.get(&Layer::Announcements) != Some(&false))
                    || view.last_draw.elapsed() >= Duration::from_secs(1);
                if !view.occluded && changed {
                    view.window.request_redraw();
                }
            }
            if let Some(dir) = self.capture_dir.clone() {
                self.collect_captures(&dir);
            }
            self.next_frame = now + REFRESH;
        }
        events.set_control_flow(ControlFlow::WaitUntil(if self.suspended {
            now + Duration::from_millis(100)
        } else {
            self.next_frame
        }));
    }
}
