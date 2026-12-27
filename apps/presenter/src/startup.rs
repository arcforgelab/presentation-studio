//! First run and relaunch use the same root surface as the editor. This window
//! is never part of the independently rendered Stage or Audience composition.
use crate::{App, brand, ui};
use egui::{
    Align2, Color32 as C, Context, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
    ViewportCommand as Window, vec2,
};
use presenter_core::{
    MediaCollection, MediaCollectionKind, OutputConfig, OutputTarget, Playlist, ScreenRole,
    Workspace, new_id,
};
use std::time::{Duration, Instant};

#[derive(PartialEq, Clone, Copy, Debug, Default)]
pub(crate) enum Phase {
    Splash,
    Create,
    Created,
    Ready,
    #[default]
    Studio,
}
impl Phase {
    pub fn size(self) -> Vec2 {
        match self {
            Self::Splash => vec2(800., 500.),
            Self::Studio => crate::cli_window_size().unwrap_or([1440., 920.]).into(),
            _ => vec2(706., 518.),
        }
    }
}
/// Start after the first submitted frame. A mouse release from launching the
/// application must not dismiss the splash on a fast machine.
const SPLASH_DURATION: Duration = Duration::from_millis(2700);

#[derive(Default)]
pub(crate) struct Startup {
    pub phase: Phase,
    first_run: bool,
    pub name: String,
    pub language: String,
    started: Option<Instant>,
    error: Option<String>,
    detail: Option<usize>,
    inspection: bool,
    focus: bool,
    resize: bool,
    pending_resize: Option<(Vec2, Instant)>,
}

/// Windows reports the full display to winit, including the taskbar. Use the
/// work rect on the monitor that actually contains the splash or parent.
#[cfg(windows)]
pub(crate) fn work_area(ctx: &Context) -> Option<Rect> {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    };
    let scale = ctx.pixels_per_point();
    let center = ctx
        .input(|i| i.viewport().outer_rect.map(|r| r.center()))
        .unwrap_or_default();
    let point = POINT {
        x: (center.x * scale).round() as i32,
        y: (center.y * scale).round() as i32,
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: MonitorFromPoint takes a point by value. info is a correctly
    // sized, initialized output buffer, valid for the duration of this call.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
    }
    let r = info.rcWork;
    let pos = |x: i32, y: i32| egui::pos2(x as f32 / scale, y as f32 / scale);
    let bounds = Rect::from_min_max(pos(r.left, r.top), pos(r.right, r.bottom));
    (bounds.is_positive() && bounds.is_finite()).then_some(bounds)
}

#[cfg(not(windows))]
pub(crate) fn work_area(_: &Context) -> Option<Rect> {
    None
}

fn fit_window(requested: Vec2, work: Rect) -> Rect {
    let size = requested.min((work.size() - vec2(10., 10.)).max(vec2(1., 1.)));
    Rect::from_center_size(work.center(), size)
}

// A direct launch can restore a window that fit the display before the taskbar
// moved. Keep an operator's saved size and position whenever they still fit.
#[cfg(any(windows, test))]
fn recover_window(outer: Rect, inner: Vec2, work: Rect) -> Option<(egui::Pos2, Vec2)> {
    if !outer.is_positive() || !outer.is_finite() || work.contains_rect(outer) {
        return None;
    }
    let size = fit_window(outer.size(), work).size();
    let margin = Vec2::splat(5.);
    let lo = work.min + margin;
    let hi = (work.max - margin - size).max(lo);
    let position = outer.min.max(lo).min(hi);
    let frame = (outer.size() - inner).max(Vec2::ZERO);
    Some((position, (size - frame).max(Vec2::splat(1.))))
}

pub(crate) fn preview(args: &[String]) -> Option<Phase> {
    if !args.iter().any(|a| a == "--demo") {
        return None;
    }
    match args
        .windows(2)
        .find(|s| s[0] == "--view")
        .map(|s| s[1].as_str())
    {
        Some("startup") => Some(Phase::Splash),
        Some("welcome") => Some(Phase::Create),
        Some("created") => Some(Phase::Created),
        Some("ready") => Some(Phase::Ready),
        _ => None,
    }
}
pub fn use_splash(args: &[String]) -> bool {
    !args
        .iter()
        .any(|a| matches!(a.as_str(), "--no-splash" | "--smoke-test" | "--screenshot"))
}
pub fn blank(name: &str, language: &str) -> Workspace {
    let mut screen = OutputConfig::placeholder("Screen", ScreenRole::Audience);
    screen.target = OutputTarget::System {
        monitor: None,
        fullscreen: false,
    };
    let stage = OutputConfig::placeholder(
        if language == "ru" {
            "Экран сцены"
        } else {
            "Stage Screen"
        },
        ScreenRole::Stage,
    );
    let layout = presenter_core::current_next_layout();
    let stage_assignments = [(stage.id.clone(), layout.id.clone())]
        .into_iter()
        .collect();
    Workspace {
        settings: presenter_core::StudioSettings {
            starter_timers: true,
            ..Default::default()
        },
        stage_layouts: vec![layout],
        stage_assignments,
        name: name.trim().into(),
        language: language.into(),
        outputs: vec![screen, stage],
        playlists: vec![Playlist {
            id: new_id(),
            name: "Playlist".into(),
            presentation_ids: vec![],
            sections: vec![],
        }],
        media_collections: [MediaCollectionKind::Media, MediaCollectionKind::Audio]
            .into_iter()
            .map(|kind| MediaCollection {
                folder: false,
                id: new_id(),
                name: "Playlist".into(),
                parent_id: None,
                asset_ids: vec![],
                kind,
            })
            .collect(),
        ..Default::default()
    }
}
impl Startup {
    pub fn new(first_run: bool, language: &str, args: &[String]) -> Self {
        let forced = preview(args);
        let phase = forced.unwrap_or_else(|| {
            if use_splash(args) {
                Phase::Splash
            } else if first_run {
                Phase::Create
            } else {
                Phase::Studio
            }
        });
        Self {
            phase,
            first_run,
            name: if language == "ru" {
                "Рабочая область"
            } else {
                "Workspace"
            }
            .into(),
            language: language.into(),
            focus: true,
            inspection: forced.is_some(),
            resize: phase == Phase::Create && !use_splash(args) && forced.is_none(),
            ..Default::default()
        }
    }
    fn set(&mut self, phase: Phase, ctx: &Context) {
        self.phase = phase;
        self.resize = true;
        self.detail = None;
        self.error = None;
        ctx.request_repaint();
    }
    fn window(&mut self, ctx: &Context, desktop: bool) {
        self.resize = false;
        let studio = self.phase == Phase::Studio;
        let requested = self.phase.size();
        let bounds = work_area(ctx)
            .map(|work| fit_window(requested, work))
            .or_else(|| {
                ctx.input(|i| i.viewport().monitor_size).map(|screen| {
                    let size = requested.min((screen - vec2(10., 38.)).max(vec2(640., 480.)));
                    Rect::from_center_size((screen * 0.5).to_pos2(), size)
                })
            });
        let size = bounds.map_or(requested, |r| r.size());
        ctx.send_viewport_cmd(Window::Resizable(studio));
        ctx.send_viewport_cmd(Window::Decorations(
            studio && (!desktop || cfg!(target_os = "macos")),
        ));
        ctx.send_viewport_cmd(Window::MinInnerSize(if studio {
            size.min(vec2(1152., 650.))
        } else {
            vec2(520., 380.)
        }));
        ctx.send_viewport_cmd(Window::InnerSize(size));
        if let Some(rect) = bounds {
            ctx.send_viewport_cmd(Window::OuterPosition(rect.min));
        }
        if studio {
            self.pending_resize = Some((size, Instant::now()));
        }
        ctx.request_repaint();
    }
}

const WHITE: C = C::from_rgb(244, 244, 248);
const MUTED: C = C::from_rgb(164, 163, 171);
const ACCENT: C = C::from_rgb(180, 165, 255);
const BG: C = C::from_rgb(38, 38, 41);
fn box_at(panel: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(panel.min + vec2(x, y), vec2(w, h))
}
fn button(ui: &mut Ui, rect: Rect, id: &str, label: &str, primary: bool, enabled: bool) -> bool {
    let r = ui.interact(
        rect,
        ui.id().with(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let over = enabled && r.hovered();
    let color = if !enabled {
        C::from_gray(104)
    } else if primary || over {
        C::WHITE
    } else {
        MUTED
    };
    if primary || over {
        ui.painter().rect_filled(
            rect,
            3.,
            if primary {
                if !enabled {
                    C::from_gray(58)
                } else if over {
                    C::from_rgb(114, 95, 254)
                } else {
                    C::from_rgb(92, 74, 222)
                }
            } else {
                C::from_white_alpha(14)
            },
        );
        if primary && enabled {
            ui.painter().rect_stroke(
                rect,
                3.,
                Stroke::new(1., C::from_rgb(137, 124, 255)),
                StrokeKind::Inside,
            );
        }
    }
    brand::text(
        ui,
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        12.,
        false,
        color,
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    r.clicked() && enabled
}
fn block(ui: &Ui, area: Rect, fill: C, border: C) {
    ui.painter().rect_filled(area, 10., fill);
    ui.painter()
        .rect_stroke(area, 10., Stroke::new(1., border), StrokeKind::Inside);
}
fn check(ui: &Ui, rect: Rect) {
    let center = rect.center();
    let r = rect.width() * 0.5;
    ui.painter()
        .circle_filled(center, r, C::from_rgba_unmultiplied(122, 101, 255, 48));
    ui.painter().line(
        vec![
            center + vec2(-0.40, 0.) * r,
            center + vec2(-0.10, 0.27) * r,
            center + vec2(0.43, -0.31) * r,
        ],
        Stroke::new((r / 8.).max(1.), ACCENT),
    );
}
fn resources(index: usize, ru: bool) -> (&'static str, &'static str, &'static str) {
    match (index, ru) {
        (0, true) => (
            "База знаний",
            "Как добавить презентацию,\nначать показ и настроить\nэкраны.",
            "Создайте презентацию в меню «Файл» или нажмите плюс в центре. Выберите «Экраны», назначьте дисплей зала и проверьте его тестовой сеткой. Один щелчок по слайду отправляет его в эфир.",
        ),
        (1, true) => (
            "Учебные пособия",
            "Пошаговая репетиция с\nготовыми слайдами и\nфонами.",
            "Откройте «Справка» и выберите «Загрузить пробный контент». Выберите фон внизу и переключайте слайды стрелками. Для выделения без показа удерживайте Alt.",
        ),
        (2, true) => (
            "Команда",
            "Как передать материалы\nдругому оператору и\nсохранить исходники.",
            "Выберите в меню «Файл» экспорт переносимого пространства. Пакет .presenter включает документы и доступные медиафайлы. Перед мероприятием откройте копию на втором компьютере и проверьте привязки экранов.",
        ),
        (3, true) => (
            "Что нового",
            "Обзор изменений, команд\nи возможностей этой\nверсии.",
            "Независимые фон, аудиодорожка и объявления. Перетаскивание слайдов и плейлистов, быстрый поиск и предпросмотр видео. Продолжение показа после закрытия операторского окна.",
        ),
        (0, _) => (
            "Knowledge base",
            "Learn how to add slides,\nstart a show and set up\nyour screens.",
            "Create a presentation in File, or use the plus button at the center. In Screens, assign an audience display and run a test pattern. Click a slide to take it live.",
        ),
        (1, _) => (
            "Tutorials",
            "Rehearse with editable\nsample slides and local\nbackgrounds.",
            "Choose Help → Load Sample Content. Select a background in the Media bin. Use the arrow keys to change slides. Hold Alt to select a slide without going live.",
        ),
        (2, _) => (
            "Your team",
            "Share materials with\nanother operator and\nkeep originals.",
            "Use the portable workspace export under File. A .presenter package includes the documents and available assets. Open it on the other computer and check screen assignments before your event.",
        ),
        _ => (
            "What's new",
            "Review the latest features\nand operator shortcuts.",
            "Separate background, audio and announcement playback. Slide and playlist drag and drop, quick search and video posters. The live show stays up after the operator window closes.",
        ),
    }
}

impl App {
    fn create_workspace(&mut self) -> Result<(), String> {
        let name = self.startup.name.trim();
        let ru = self.startup.language == "ru";
        if name.is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
            return Err(if ru {
                "Укажите название рабочего пространства."
            } else {
                "Enter a workspace name."
            }
            .into());
        }
        if !self.startup.first_run || self.storage_error.is_some() {
            return Err("Workspace is already initialized".into());
        }
        let ws = blank(name, &self.startup.language);
        let store = self.store.as_ref().ok_or("Storage is unavailable")?;
        store.save_workspace(&ws).map_err(|e| e.to_string())?;
        self.workspace = ws;
        self.media_ui.activate_default_playlist(&self.workspace);
        self.workspace_synced = false;
        self.startup.first_run = false;
        self.show_welcome = false;
        self.dirty = false;
        self.ui_state.activity.save_error = store.snapshot_warning();
        Ok(())
    }
    pub(crate) fn startup_frame(&mut self, root: &mut Ui) -> bool {
        let ctx = root.ctx().clone();
        #[cfg(windows)]
        if self.frames == 1
            && self.startup.phase == Phase::Studio
            && !self.startup.resize
            && crate::cli_window_size().is_none()
            && let Some(work) = work_area(&ctx)
            && let Some((origin, size)) = ctx.input(|input| {
                let viewport = input.viewport();
                if viewport.maximized == Some(true) || viewport.fullscreen == Some(true) {
                    return None;
                }
                recover_window(viewport.outer_rect?, viewport.inner_rect?.size(), work)
            })
        {
            ctx.send_viewport_cmd(Window::MinInnerSize(size.min(vec2(1152., 650.))));
            ctx.send_viewport_cmd(Window::InnerSize(size));
            ctx.send_viewport_cmd(Window::OuterPosition(origin));
            self.startup.pending_resize = Some((size, Instant::now()));
            ctx.request_repaint();
        }
        if self.startup.resize {
            self.startup.window(&ctx, self.ui_state.desktop_layout);
        }
        if self.startup.phase == Phase::Studio {
            // Viewport commands take effect on a later native frame. Do not
            // save the splash's 800x500 layout as the user's operator layout.
            if let Some((size, since)) = self.startup.pending_resize {
                let delta = ctx.content_rect().size() - size;
                if delta.x.abs().max(delta.y.abs()) > 2.
                    && since.elapsed() < Duration::from_millis(300)
                {
                    ctx.request_repaint_after(Duration::from_millis(16));
                    return true;
                }
                self.startup.pending_resize = None;
            }
            return false;
        }
        let elapsed = if ctx.cumulative_frame_nr() == 0 {
            Duration::ZERO
        } else {
            self.startup
                .started
                .get_or_insert_with(Instant::now)
                .elapsed()
        };
        let panel = Rect::from_center_size(root.max_rect().center(), self.startup.phase.size());
        if self.startup.phase == Phase::Splash {
            brand::splash(root, panel, elapsed.as_secs_f32());
            ctx.request_repaint_after(Duration::from_millis(24));
            if !self.startup.inspection
                && (elapsed >= SPLASH_DURATION || root.input(|i| i.key_pressed(egui::Key::Escape)))
            {
                self.startup.set(
                    if self.startup.first_run {
                        Phase::Create
                    } else {
                        Phase::Studio
                    },
                    &ctx,
                );
            }
            return true;
        }
        let ui = root;
        let p = ui.painter().clone();
        let ru = self.startup.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let at = |x, y| panel.min + vec2(x, y);
        let rect = |x, y, w, h| box_at(panel, x, y, w, h);
        let label = |ui: &Ui, x, y, text: &str, size, bold, color| {
            brand::text(ui, at(x, y), Align2::LEFT_CENTER, text, size, bold, color)
        };
        let center = |ui: &Ui, y, text: &str, size, bold, color| {
            brand::text(
                ui,
                at(353., y),
                Align2::CENTER_CENTER,
                text,
                size,
                bold,
                color,
            )
        };
        let drag = ui.interact(
            rect(0., 0., 706., 21.),
            ui.id().with("wizard-title"),
            Sense::drag(),
        );
        if drag.drag_started() {
            ctx.send_viewport_cmd(Window::StartDrag);
        }
        brand::background(ui, panel, false);
        p.rect_filled(
            rect(0., 465., 706., 53.),
            0.,
            C::from_rgba_unmultiplied(20, 20, 23, 226),
        );
        p.hline(
            panel.x_range(),
            at(0., 465.).y,
            Stroke::new(1., C::from_gray(49)),
        );
        p.rect_stroke(
            panel,
            6.,
            Stroke::new(1., C::from_gray(67)),
            StrokeKind::Inside,
        );
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        match self.startup.phase {
            Phase::Create => {
                center(
                    ui,
                    39.,
                    tr("Create your workspace", "Создайте рабочее пространство"),
                    28.,
                    true,
                    ACCENT,
                );
                center(
                    ui,
                    78.,
                    tr(
                        "You can import a previous workspace later",
                        "Вы всегда можете импортировать старую рабочую область позже",
                    ),
                    13.,
                    false,
                    WHITE,
                );
                center(
                    ui,
                    95.,
                    tr(
                        "in workspace settings.",
                        "в настройках рабочего пространства.",
                    ),
                    13.,
                    false,
                    WHITE,
                );
                block(
                    ui,
                    rect(63., 120., 580., 43.),
                    C::from_white_alpha(3),
                    C::from_gray(57),
                );
                label(
                    ui,
                    79.,
                    141.,
                    tr("Workspace name", "Название рабочего пространства"),
                    12.5,
                    false,
                    WHITE,
                );
                let edit = ui.put(
                    rect(300., 130., 326., 22.),
                    egui::TextEdit::singleline(&mut self.startup.name)
                        .font(brand::font(12., false))
                        .desired_width(326.)
                        .char_limit(256)
                        .id_salt("workspace-name"),
                );
                if self.startup.focus {
                    edit.request_focus();
                    self.startup.focus = false;
                }
                label(
                    ui,
                    63.,
                    191.,
                    tr(
                        "Where would you like to store your workspace?",
                        "Где лучше всего разместить ваше рабочее место?",
                    ),
                    13.,
                    true,
                    WHITE,
                );
                let cloud = rect(63., 206., 580., 62.);
                block(ui, cloud, C::from_gray(34), C::from_gray(44));
                brand::mark(ui, rect(79., 221., 30., 30.), None);
                p.rect_filled(rect(79., 221., 30., 30.), 8., C::from_black_alpha(115));
                label(ui, 123., 222., tr("Cloud", "Облако"), 15., true, MUTED);
                label(
                    ui,
                    123.,
                    243.,
                    tr(
                        "Cloud sync is unavailable in this build.",
                        "Синхронизация рабочего пространства с облаком пока недоступна.",
                    ),
                    12.,
                    false,
                    C::from_gray(127),
                );
                let local = rect(63., 281., 580., 63.);
                block(
                    ui,
                    local,
                    C::from_rgb(41, 37, 56),
                    C::from_rgb(138, 116, 255),
                );
                p.rect_stroke(
                    local,
                    10.,
                    Stroke::new(1.8, C::from_rgb(139, 120, 255)),
                    StrokeKind::Inside,
                );
                label(ui, 79., 299., tr("Local", "Локально"), 15., true, WHITE);
                label(
                    ui,
                    79.,
                    320.,
                    tr(
                        "Work privately on this device. No cloud synchronization.",
                        "Данные хранятся на этом устройстве и не синхронизируются с облаком.",
                    ),
                    12.,
                    false,
                    MUTED,
                );
                if let Some(error) = &self.startup.error {
                    ui.put(
                        rect(67., 358., 568., 70.),
                        egui::Label::new(egui::RichText::new(error).color(C::LIGHT_RED)).wrap(),
                    );
                }
                if button(
                    ui,
                    rect(9., 479., 54., 25.),
                    "exit",
                    tr("Exit", "Выйти"),
                    false,
                    true,
                ) || escape
                {
                    ctx.send_viewport_cmd(Window::Close);
                }
                if button(
                    ui,
                    rect(73., 479., 76., 25.),
                    "lang",
                    if ru { "English" } else { "Русский" },
                    false,
                    true,
                ) {
                    if self.startup.name == tr("Workspace", "Рабочая область") {
                        self.startup.name = tr("Рабочая область", "Workspace").into();
                    }
                    self.startup.language = if ru { "en" } else { "ru" }.into();
                }
                if self.startup.error.is_none() && !self.startup.inspection {
                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(rect(63., 352., 580., 146.)),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            self.studio_account.panel(ui, ru);
                        },
                    );
                }
                if button(
                    ui,
                    rect(598., 479., 91., 25.),
                    "proceed",
                    tr("Continue", "Продолжить"),
                    true,
                    !self.startup.name.trim().is_empty(),
                ) || enter
                {
                    let result = if self.startup.inspection {
                        Ok(())
                    } else {
                        self.create_workspace()
                    };
                    match result {
                        Ok(()) => self.startup.set(Phase::Created, &ctx),
                        Err(e) => self.startup.error = Some(e),
                    }
                }
            }
            Phase::Created => {
                p.line_segment(
                    [at(247., 21.), at(459., 21.)],
                    Stroke::new(1., C::from_rgb(88, 73, 128)),
                );
                for (x, text) in [
                    (233., tr("Workspace", "Рабочая область")),
                    (473., tr("Done", "Готово")),
                ] {
                    check(ui, rect(x - 8., 13., 16., 16.));
                    brand::text(
                        ui,
                        at(x, 38.),
                        Align2::CENTER_CENTER,
                        text,
                        10.,
                        false,
                        MUTED,
                    );
                }
                center(
                    ui,
                    90.,
                    tr(
                        "Setting up your workspace",
                        "Настройка рабочего пространства",
                    ),
                    27.5,
                    true,
                    ACCENT,
                );
                center(
                    ui,
                    129.,
                    tr(
                        "Your local workspace is ready to use.",
                        "Рабочее пространство настроено на этом компьютере.",
                    ),
                    13.,
                    false,
                    WHITE,
                );
                block(ui, rect(63., 175., 580., 61.), BG, C::from_gray(54));
                label(
                    ui,
                    79.,
                    196.,
                    tr("Your workspace", "Ваша рабочая область"),
                    12.,
                    false,
                    MUTED,
                );
                let mut name = self.startup.name.clone();
                if name.chars().count() > 51 {
                    name = format!("{}…", name.chars().take(50).collect::<String>());
                }
                let clipped = ui.painter().with_clip_rect(rect(79., 205., 547., 27.));
                clipped.text(
                    at(79., 215.),
                    Align2::LEFT_CENTER,
                    name,
                    brand::font(15., true),
                    WHITE,
                );
                block(
                    ui,
                    rect(63., 250., 580., 60.),
                    C::from_rgb(37, 34, 46),
                    C::from_rgb(80, 67, 121),
                );
                label(
                    ui,
                    79.,
                    270.,
                    tr(
                        "Workspace successfully created",
                        "Рабочая область успешно создана",
                    ),
                    15.,
                    true,
                    WHITE,
                );
                label(
                    ui,
                    79.,
                    290.,
                    tr(
                        "Click Continue to start Ekkya Studio.",
                        "Нажмите «Продолжить», чтобы запустить Ekkya Studio.",
                    ),
                    12.,
                    false,
                    MUTED,
                );
                if button(
                    ui,
                    rect(598., 479., 91., 25.),
                    "next",
                    tr("Continue", "Продолжить"),
                    true,
                    true,
                ) || enter
                {
                    self.startup.set(Phase::Ready, &ctx);
                }
            }
            Phase::Ready => {
                let title = tr("You're ready to start", "Вы готовы к старту");
                let heading = brand::text(
                    ui,
                    at(374., 69.),
                    Align2::CENTER_CENTER,
                    title,
                    28.,
                    true,
                    ACCENT,
                );
                check(
                    ui,
                    Rect::from_center_size(heading.left_center() - vec2(29., 0.), Vec2::splat(34.)),
                );
                center(
                    ui,
                    110.,
                    tr(
                        "Explore these resources to get more from Ekkya Studio.",
                        "Изучите эти материалы, чтобы освоить возможности Ekkya Studio.",
                    ),
                    12.5,
                    false,
                    WHITE,
                );
                if let Some(index) = self.startup.detail {
                    let (name, _, content) = resources(index, ru);
                    block(ui, rect(63., 164., 580., 222.), BG, C::from_gray(55));
                    label(ui, 87., 192., name, 18., true, WHITE);
                    let body = rect(87., 220., 531., 110.);
                    p.galley(
                        body.min,
                        p.layout(content.into(), brand::font(14., false), WHITE, body.width()),
                        WHITE,
                    );
                    if button(
                        ui,
                        rect(79., 345., 90., 25.),
                        "back",
                        tr("Back", "Назад"),
                        false,
                        true,
                    ) || escape
                    {
                        self.startup.detail = None;
                    }
                } else {
                    for i in 0..4 {
                        let x = 63. + (i % 2) as f32 * 296.;
                        let y = 168. + (i / 2) as f32 * 109.;
                        let box_rect = rect(x, y, 284., 97.);
                        let r =
                            ui.interact(box_rect, ui.id().with(("resource", i)), Sense::click());
                        block(
                            ui,
                            box_rect,
                            if r.hovered() {
                                C::from_rgb(52, 47, 71)
                            } else {
                                BG
                            },
                            C::from_gray(56),
                        );
                        let (name, description, _) = resources(i, ru);
                        label(ui, x + 58., y + 27., name, 14.5, true, WHITE);
                        for (line, l) in description.lines().enumerate() {
                            label(
                                ui,
                                x + 58.,
                                y + 46. + line as f32 * 13.,
                                l,
                                11.5,
                                false,
                                MUTED,
                            );
                        }
                        let icon = [
                            ui::Icon::Bible,
                            ui::Icon::Video,
                            ui::Icon::Props,
                            ui::Icon::Monitor,
                        ][i];
                        icon.paint(ui, at(x + 30., y + 48.), 21., ACCENT);
                        ui.painter().text(
                            at(x + 261., y + 48.),
                            Align2::CENTER_CENTER,
                            "↗",
                            egui::FontId::proportional(13.),
                            MUTED,
                        );
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.startup.detail = Some(i);
                        }
                    }
                }
                if button(
                    ui,
                    rect(608., 479., 81., 25.),
                    "start",
                    tr("Start", "Начать"),
                    true,
                    true,
                ) || enter
                {
                    self.startup.set(Phase::Studio, &ctx);
                    if !self.startup.inspection {
                        self.show_welcome = false;
                    }
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_launch_keeps_the_bible_footer_clear_of_the_taskbar() {
        let work = Rect::from_min_size(egui::Pos2::ZERO, vec2(1600., 852.));
        let outer = Rect::from_min_size(egui::pos2(80., 0.), vec2(1440., 900.));
        let (position, inner) = recover_window(outer, outer.size(), work).unwrap();
        assert_eq!(position, egui::pos2(80., 5.));
        assert_eq!(inner, vec2(1440., 842.));
        let inside = Rect::from_min_size(egui::pos2(210., 40.), vec2(1200., 680.));
        assert_eq!(recover_window(inside, inside.size(), work), None);

        // Keep the saved client area on a second display when a move suffices.
        let other = Rect::from_min_size(egui::pos2(-1600., 48.), vec2(1600., 852.));
        let decorated = Rect::from_min_size(egui::pos2(-1460., 0.), vec2(1296., 764.));
        let client = vec2(1280., 720.);
        assert_eq!(
            recover_window(decorated, client, other),
            Some((egui::pos2(-1460., 53.), client))
        );
    }
    #[test]
    fn operator_bounds_respect_taskbar_and_offset_monitors() {
        let requested = vec2(1440., 920.);
        for area in [
            Rect::from_min_size(egui::Pos2::ZERO, vec2(1600., 852.)),
            Rect::from_min_size(egui::pos2(-1366., 52.), vec2(1366., 716.)),
            Rect::from_min_size(egui::pos2(1920., -144.), vec2(1920., 1032.)),
        ] {
            let bounds = fit_window(requested, area);
            assert!(area.shrink(5.).contains_rect(bounds));
            assert_eq!(bounds.center(), area.center());
            assert_eq!(bounds.size(), requested.min(area.size() - vec2(10., 10.)));
        }
    }

    #[test]
    fn studio_does_not_size_panels_to_the_last_splash_frame() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::open(&ctx, dir.path().into(), 0, false, None, false, false);
        app.startup = Startup::new(false, "ru", &[]);
        app.startup.set(Phase::Studio, &ctx);
        // The next native frame reports the fitted client size. On a small
        // Windows work area the requested 1440x920 rectangle never arrives.
        let requested = Phase::Studio.size();
        let studio_size =
            work_area(&ctx).map_or(requested, |work| fit_window(requested, work).size());
        let mut frame = |size| {
            let mut pending = false;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| pending = app.startup_frame(ui));
            output.textures_delta.clear();
            pending
        };
        assert!(frame(Phase::Splash.size()));
        assert!(!frame(studio_size));
        assert!(!frame(Phase::Splash.size()));
    }

    fn press(app: &mut App, ctx: &Context, key: Option<egui::Key>) {
        let phase = app.startup.phase;
        let mut event = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, phase.size())),
            ..Default::default()
        };
        if let Some(key) = key {
            event.events.push(egui::Event::Key {
                key,
                physical_key: None,
                modifiers: egui::Modifiers::NONE,
                pressed: true,
                repeat: false,
            });
        }
        let mut rendered = ctx.run_ui(event, |ui| {
            app.startup_frame(ui);
        });
        rendered.textures_delta.clear();
    }
    #[test]
    fn splash_lasts_two_point_seven_seconds_on_both_startup_paths() {
        assert_eq!(SPLASH_DURATION, Duration::from_millis(2700));
        for first_run in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = App::open(&ctx, dir.path().into(), 0, false, None, false, false);
            app.startup = Startup::new(first_run, "ru", &[]);
            press(&mut app, &ctx, None);
            press(&mut app, &ctx, None);
            assert!(app.startup.started.is_some());
            app.startup.started = Some(Instant::now() - Duration::from_millis(2330));
            press(&mut app, &ctx, None);
            assert_eq!(app.startup.phase, Phase::Splash);
            app.startup.started = Some(Instant::now() - SPLASH_DURATION);
            press(&mut app, &ctx, None);
            assert_eq!(
                app.startup.phase,
                if first_run {
                    Phase::Create
                } else {
                    Phase::Studio
                }
            );
        }
    }
    #[test]
    fn first_run_saves_only_on_success_and_existing_documents_are_never_initialized_again() {
        for language in ["ru", "en"] {
            let directory = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = App::open(&ctx, directory.path().into(), 0, false, None, false, false);
            app.startup = Startup::new(true, language, &[]);
            assert_eq!(app.startup.phase, Phase::Splash);
            press(&mut app, &ctx, Some(egui::Key::Escape));
            assert_eq!(app.startup.phase, Phase::Create);
            app.startup.name = " ".into();
            press(&mut app, &ctx, Some(egui::Key::Enter));
            assert!(app.startup.error.is_some());
            assert!(
                app.store
                    .as_ref()
                    .unwrap()
                    .load_workspace()
                    .unwrap()
                    .is_none()
            );
            app.startup.name = "Мой зал".into();
            press(&mut app, &ctx, Some(egui::Key::Enter));
            assert_eq!(app.startup.phase, Phase::Created);
            assert_eq!(app.workspace.name, "Мой зал");
            assert_eq!(app.workspace.playlists.len(), 1);
            assert_eq!(app.workspace.media_collections.len(), 2);
            assert_eq!(app.workspace.language, language);
            assert!(app.workspace.outputs.iter().all(|o| !o.enabled));
            press(&mut app, &ctx, Some(egui::Key::Enter));
            assert_eq!(app.startup.phase, Phase::Ready);
            press(&mut app, &ctx, Some(egui::Key::Enter));
            assert_eq!(app.startup.phase, Phase::Studio);
            assert!(app.create_workspace().is_err());
            drop(app);
            let ctx = Context::default();
            let mut reopened =
                App::open(&ctx, directory.path().into(), 0, false, None, false, true);
            press(&mut reopened, &ctx, Some(egui::Key::Escape));
            assert_eq!(reopened.startup.phase, Phase::Studio);
            assert_eq!(reopened.workspace.name, "Мой зал");
        }
    }
}
