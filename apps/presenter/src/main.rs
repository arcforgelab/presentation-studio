#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod brand;
mod client;
mod editor;
mod features;
mod history;
mod media_monitor;
mod media_surface;
mod midi;
mod native_playlist_editor;
mod online;
mod sample;
mod stage_editor;
mod startup;
mod supervisor;
#[cfg(test)]
mod tests;
mod thumbnails;
mod tools;
mod ui;
mod ui_preferences;
use presenter_core::*;
use presenter_render::{RenderOptions, Renderer};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mut data_dir = value("--data-dir").map(PathBuf::from).unwrap_or_else(|| {
        directories::ProjectDirs::from("com", "PresentationStudio", "Presenter")
            .map(|p| p.data_dir().to_owned())
            .unwrap_or_else(|| PathBuf::from(".local"))
    });
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("Ekkya Studio {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Ekkya Studio\n  --version            Print the installed version\n  --compact-toolbar     Use compact controls and native decorations\n  --no-splash           Skip the startup animation\n  --ui-menu PATH       Open named menu for visual inspection (e.g. File/Import)\n  --workspace-file PATH Load JSON fixture in --demo only\n  --playlist NAME       Select playlist\n  --window-size WxH     Operator content size in points\n  --ui-scale NUMBER     Explicit display scale\n  --exit-after-capture  Close after saving screenshot\n  --demo                Separate offline sample workspace\n  --data-dir PATH       Local data directory\n  --port NUMBER         Loopback show-process port\n  --language ru|en      Interface language\n  --view show|edit|edit-shape|reflow|bible|stage|themes|playlist|sources|timer|settings|screens|automation|props|masks  Initial view\n  --import PATH         Import a document or Documents workspace\n  --configuration PATH Import screens, Stage layouts and timers\n  --smoke-test          Isolated demo visual smoke test\n  --screenshot PATH     Save the operator window as PNG"
        );
        return Ok(());
    }
    let demo = args.iter().any(|a| a == "--demo" || a == "--smoke-test");
    let port = value("--port")
        .and_then(|v| v.parse().ok())
        .unwrap_or(if demo { 18280 } else { 18180 });
    // Demo data never replaces a production workspace, even after autosave.
    if demo {
        data_dir = data_dir.join("demo");
    }
    let screenshot = value("--screenshot").map(PathBuf::from);
    let smoke = args.iter().any(|a| a == "--smoke-test");
    let _ = std::fs::create_dir_all(&data_dir);
    let initial_phase = startup::preview(&args).unwrap_or_else(|| {
        if startup::use_splash(&args) {
            startup::Phase::Splash
        } else {
            startup::Phase::Studio
        }
    });
    let operator = initial_phase == startup::Phase::Studio;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id(presenter_core::DESKTOP_ID)
            .with_icon(application_icon())
            .with_inner_size(initial_phase.size())
            .with_min_inner_size(if operator {
                [1152., 650.]
            } else {
                [520., 380.]
            })
            .with_decorations(operator && cfg!(target_os = "macos"))
            .with_resizable(true),
        centered: true,
        renderer: eframe::Renderer::Wgpu,
        persist_window: operator && !demo && cli_window_size().is_none(),
        ..Default::default()
    };
    eframe::run_native(
        "Ekkya Studio",
        options,
        Box::new(move |cc| {
            Ok(Box::new(App::new(
                cc, data_dir, port, demo, screenshot, smoke,
            )))
        }),
    )
}

fn application_icon() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../assets/app-icon.png"))
        .expect("bundled application icon is a validated PNG")
        .into_rgba8();
    egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}
fn cli_window_size() -> Option<[f32; 2]> {
    let args: Vec<_> = std::env::args().collect();
    let value = args
        .iter()
        .position(|a| a == "--window-size")
        .and_then(|i| args.get(i + 1))?;
    let (w, h) = value.split_once('x')?;
    let w = w.parse::<f32>().ok()?;
    let h = h.parse::<f32>().ok()?;
    (w.is_finite() && h.is_finite() && (800.0..=7680.).contains(&w) && (600.0..=4320.).contains(&h))
        .then_some([w, h])
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Show,
    Edit,
    Reflow,
}
pub struct App {
    studio_account: online::account::Account,
    updates: online::updates::Updates,
    check_online: bool,
    workspace: Workspace,
    store: Option<presenter_store::Store>,
    storage_error: Option<String>,
    renderer: Renderer,
    posters: thumbnails::Posters,
    imports: ui::media::AssetQueue,
    client: client::RuntimeClient,
    supervisor: Option<supervisor::ShowSupervisor>,
    runtime_pid: Option<u32>,
    selected_presentation: usize,
    selected_slide: usize,
    selected_object: Option<usize>,
    mode: Mode,
    search: String,
    media_search: String,
    show_screens: bool,
    show_settings: bool,
    show_welcome: bool,
    startup: startup::Startup,
    status: String,
    dirty: bool,
    last_save: Instant,
    undo: Vec<history::EditStep>,
    redo: Vec<history::EditStep>,
    native: HashMap<String, presenter_compat::ProDocument>,
    data_dir: PathBuf,
    port: u16,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    frames: u32,
    started: Instant,
    smoke: bool,
    smoke_phase: u8,
    smoke_changed_at: Instant,
    preview_planes: [media_surface::LiveSurface; 2],
    stage_preview_planes: [media_surface::LiveSurface; 2],
    midi: midi::Inputs,
    message: String,
    stage_message: String,
    timer_seconds: f64,
    timer_name: String,
    reflow_draft: Option<(String, String)>,
    workspace_synced: bool,
    show_bible: bool,
    bible: Option<presenter_bible::BibleLibrary>,
    bible_translation: String,
    bible_query: String,
    bible_results: Vec<presenter_bible::Verse>,
    bible_import: Option<std::sync::mpsc::Receiver<Result<presenter_bible::Translation, String>>>,
    bible_queue: std::collections::VecDeque<PathBuf>,
    show_automation: bool,
    new_macro_name: String,
    timeline_interval: f64,
    close_failed: bool,
    discard_close: bool,
    ui_state: ui::UiState,
    media_ui: ui::media::MediaUiState,
    last_ui_preferences: Vec<u8>,
    last_ui_preferences_save: Instant,
    ui_preferences_writable: bool,
    features: features::Features,
    show_theme_picker: bool,
    show_arrangements: bool,
    show_stage_editor: bool,
}
impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        data_dir: PathBuf,
        port: u16,
        demo: bool,
        screenshot: Option<PathBuf>,
        smoke: bool,
    ) -> Self {
        Self::open(&cc.egui_ctx, data_dir, port, demo, screenshot, smoke, true)
    }
    fn open(
        ctx: &egui::Context,
        data_dir: PathBuf,
        port: u16,
        demo: bool,
        screenshot: Option<PathBuf>,
        smoke: bool,
        launch_runtime: bool,
    ) -> Self {
        ui::configure_style(ctx);
        let (store, mut storage_error) = match presenter_store::Store::open(&data_dir) {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(format!("Cannot open storage: {e}"))),
        };
        let mut first_open = false;
        let mut workspace = if demo {
            Workspace::demo()
        } else {
            match store.as_ref().map(|s| s.load_workspace()) {
                Some(Ok(Some(ws))) => ws,
                Some(Ok(None)) => {
                    first_open = true;
                    Workspace::default()
                }
                Some(Err(e)) => {
                    storage_error = Some(format!(
                        "Workspace could not be loaded; saving is disabled to preserve your files: {e}"
                    ));
                    Workspace::default()
                }
                None => Workspace::default(),
            }
        };
        let args: Vec<_> = std::env::args().collect();
        if demo
            && let Some(path) = args
                .iter()
                .position(|arg| arg == "--workspace-file")
                .and_then(|i| args.get(i + 1))
        {
            match std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|b| {
                    if b.len() > 32 * 1024 * 1024 {
                        return Err("Fixture exceeds 32 MiB".into());
                    }
                    let workspace: Workspace =
                        serde_json::from_slice(&b).map_err(|e| e.to_string())?;
                    workspace.validate()?;
                    Ok(workspace)
                }) {
                Ok(value) => workspace = value,
                Err(error) => storage_error = Some(format!("Fixture could not be loaded: {error}")),
            }
        }
        if let Some(scale) = args
            .iter()
            .position(|arg| arg == "--ui-scale")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && (0.5..=3.).contains(v))
        {
            ctx.set_pixels_per_point(scale);
        }
        if let Some(language) = args
            .iter()
            .position(|a| a == "--language")
            .and_then(|i| args.get(i + 1))
            && (language == "ru" || language == "en")
        {
            workspace.language = language.clone();
        }
        let mode = match args
            .iter()
            .position(|a| a == "--view")
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
        {
            Some("edit" | "edit-shape") => Mode::Edit,
            Some("reflow") => Mode::Reflow,
            _ => Mode::Show,
        };
        let sample_demo = launch_runtime && demo && !args.iter().any(|a| a == "--workspace-file");
        if sample_demo {
            match sample::build(&data_dir, &workspace.language) {
                Ok(ws) => workspace = ws,
                Err(error) => {
                    storage_error = Some(format!("Sample media could not be prepared: {error}"))
                }
            }
        }
        let welcome = first_open
            && !args
                .iter()
                .any(|a| matches!(a.as_str(), "--import" | "--configuration"))
            && workspace.presentations.is_empty()
            && workspace.media.is_empty()
            && workspace.playlists.is_empty()
            && storage_error.is_none();
        let mut supervisor =
            (launch_runtime && storage_error.is_none()).then(supervisor::ShowSupervisor::default);
        if !welcome && let Some(supervisor) = &mut supervisor {
            supervisor.manage(port, &data_dir, false, Instant::now());
        }
        let client =
            client::RuntimeClient::start(port, client::instance_id(&data_dir), ctx.clone());
        let native = workspace
            .presentations
            .iter()
            .filter_map(|p| {
                store
                    .as_ref()
                    .and_then(|s| s.load_native(&p.id).ok().flatten())
                    .and_then(|bytes| presenter_compat::ProDocument::parse(&bytes).ok())
                    .map(|d| (p.id.clone(), d))
            })
            .collect();
        let bible = if storage_error.is_none() {
            presenter_bible::BibleLibrary::open(&data_dir.join("bibles")).ok()
        } else {
            None
        };
        let mut features = features::Features::load(&data_dir);
        features.restore_sources(&workspace, store.as_ref());
        let mut profile_error = None;
        if let Some(path) = args
            .iter()
            .position(|arg| arg == "--configuration")
            .and_then(|i| args.get(i + 1))
        {
            match presenter_profile::NativeProfile::load(&PathBuf::from(path)) {
                Ok(profile) => {
                    features.profile = Some(profile);
                    features.profile_pending = true;
                }
                Err(error) => profile_error = Some(error.to_string()),
            }
        }
        let initial_selection = if sample_demo && (mode == Mode::Edit || mode == Mode::Reflow) {
            2.min(workspace.presentations.len().saturating_sub(1))
        } else {
            usize::from(!sample_demo && demo && workspace.presentations.len() > 1)
        };
        let ru = workspace.language == "ru";
        let startup = if launch_runtime {
            startup::Startup::new(welcome, &workspace.language, &args)
        } else {
            Default::default()
        };
        let mut app = Self {
            studio_account: online::account::Account::new(&data_dir, !demo && launch_runtime),
            updates: Default::default(),
            check_online: !demo && launch_runtime && screenshot.is_none(),
            startup,
            workspace,
            store,
            storage_error,
            renderer: Renderer::default(),
            imports: Default::default(),
            posters: Default::default(),
            client,
            supervisor,
            runtime_pid: None,
            selected_presentation: initial_selection,
            selected_slide: 0,
            selected_object: if mode == Mode::Edit { Some(0) } else { None },
            mode,
            search: String::new(),
            media_search: String::new(),
            show_screens: false,
            show_settings: false,
            show_welcome: false,
            status: profile_error.unwrap_or_default(),
            dirty: false,
            last_save: Instant::now(),
            undo: vec![],
            redo: vec![],
            native,
            data_dir,
            port,
            screenshot,
            screenshot_requested: false,
            frames: 0,
            started: Instant::now(),
            smoke,
            smoke_phase: 0,
            smoke_changed_at: Instant::now(),
            preview_planes: Default::default(),
            stage_preview_planes: Default::default(),
            message: String::new(),
            midi: Default::default(),
            stage_message: String::new(),
            timer_seconds: 300.0,
            timer_name: if ru {
                "Обратный отсчёт"
            } else {
                "Countdown"
            }
            .into(),
            reflow_draft: None,
            workspace_synced: false,
            show_bible: false,
            bible,
            bible_translation: String::new(),
            bible_query: String::new(),
            bible_results: vec![],
            bible_import: None,
            bible_queue: Default::default(),
            show_automation: false,
            new_macro_name: String::new(),
            timeline_interval: 5.0,
            close_failed: false,
            discard_close: false,
            ui_state: ui::UiState::default(),
            media_ui: ui::media::MediaUiState::default(),
            last_ui_preferences: vec![],
            last_ui_preferences_save: Instant::now(),
            ui_preferences_writable: true,
            features,
            show_theme_picker: args
                .iter()
                .position(|arg| arg == "--view")
                .and_then(|i| args.get(i + 1))
                .is_some_and(|v| v == "themes"),
            show_arrangements: false,
            show_stage_editor: args
                .iter()
                .position(|arg| arg == "--view")
                .and_then(|i| args.get(i + 1))
                .is_some_and(|v| v == "stage"),
        };
        let desktop = launch_runtime
            && !args.iter().any(|a| a == "--compact-toolbar")
            && !args.iter().any(|a| a == "--workspace-file");
        if desktop {
            app.ui_state.desktop_layout = true;
            app.ui_state.menu_pinned = true;
            app.ui_state.library_width = 190.;
            app.ui_state.thumbnail_width = 320.;
            app.ui_state.right_width = 374.;
            app.ui_state.media_height = 234.;
            app.ui_state.outline_fraction = 0.36;
            if !demo {
                app.media_ui.activate_default_playlist(&app.workspace);
            }
        }
        app.load_ui_preferences();
        if desktop {
            app.ui_state.menu_pinned = true;
        }
        if launch_runtime
            && !desktop
            && !cfg!(target_os = "macos")
            && app.startup.phase == startup::Phase::Studio
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        }
        if demo && args.iter().any(|a| a == "--empty-workspace") {
            app.workspace = startup::blank(
                if ru {
                    "Рабочая область"
                } else {
                    "Workspace"
                },
                &app.workspace.language,
            );
            app.media_ui.activate_default_playlist(&app.workspace);
            app.selected_presentation = 0;
        }
        app.refresh_workspace_fonts();
        if sample_demo
            && !args.iter().any(|a| a == "--empty-workspace")
            && let Some(playlist) = app.workspace.playlists.first()
        {
            app.ui_state.library_scope = ui::LibraryScope::Playlist(playlist.id.clone());
            app.ui_state.library_occurrence = Some((playlist.id.clone(), initial_selection));
            app.media_ui.source = ui::media::MediaSource::All;
        }
        if let Some(name) = args
            .iter()
            .position(|arg| arg == "--playlist")
            .and_then(|i| args.get(i + 1))
            && let Some(playlist) = app
                .workspace
                .playlists
                .iter()
                .find(|p| &p.name == name || &p.id == name)
        {
            app.ui_state.library_scope = ui::LibraryScope::Playlist(playlist.id.clone());
            app.ui_state.grid_scroll_target = Some((playlist.id.clone(), 0));
            if let Some(index) = playlist
                .presentation_ids
                .first()
                .and_then(|id| app.workspace.presentations.iter().position(|p| &p.id == id))
            {
                app.selected_presentation = index;
            }
        }
        if let Some(path) = args
            .iter()
            .position(|arg| arg == "--import")
            .and_then(|i| args.get(i + 1))
        {
            app.import_path(PathBuf::from(path));
        }
        let initial_view = args
            .iter()
            .position(|arg| arg == "--view")
            .and_then(|i| args.get(i + 1))
            .map(String::as_str);
        if initial_view == Some("edit-shape") {
            editor::select_shape_inspector(ctx);
        }
        if initial_view == Some("timer") {
            app.ui_state.show_control = ui::ShowControl::Timers;
            if !app.ui_state.desktop_layout {
                app.features.timer_editor = Some(ShowTimer {
                    timing: Default::default(),
                    local_minute: None,
                    id: "operator-countdown".into(),
                    name: app.tr("Countdown", "Обратный отсчёт").into(),
                    duration_seconds: 300.,
                    remaining_seconds: 300.,
                    running: false,
                });
            }
        }
        if initial_view == Some("patterns") {
            app.open_test_patterns();
        }
        if initial_view == Some("properties") {
            app.open_presentation_properties(app.selected_presentation);
        }
        if initial_view == Some("arrangements") {
            app.show_arrangements = true;
        }
        if demo {
            match initial_view {
                Some("new-presentation") => app.begin_presentation(),
                Some("new-library") => app.library_create_library(),
                Some("timers") => app.ui_state.show_control = ui::ShowControl::Timers,
                Some("messages") => app.ui_state.show_control = ui::ShowControl::Messages,
                Some("overlays") => app.ui_state.show_control = ui::ShowControl::Props,
                Some("macros") => app.ui_state.show_control = ui::ShowControl::Macros,
                Some("stage-panel") => app.ui_state.show_control = ui::ShowControl::Stage,
                Some("table") => app.ui_state.grid_mode = ui::GridMode::Table,
                Some("easy") => app.ui_state.grid_mode = ui::GridMode::Easy,
                Some("calendar") => app.ui_state.views.calendar = true,
                Some("training") => app.ui_state.views.help = Some(7),
                Some("print") => app.ui_state.views.print.open = true,
                Some("guide") => app.ui_state.views.help = Some(1),
                Some("feedback") => app.ui_state.views.help = Some(4),
                Some("status") => app.ui_state.views.help = Some(2),
                Some("timecode") => app.ui_state.views.timecode = true,
                Some("actions") => app.ui_state.views.actions = true,
                Some("planning") => app.ui_state.views.planning = true,
                Some("mask-editor") => {
                    app.create_document_kind("Mask", if ru { "Маска" } else { "Mask" })
                }
                Some("capture" | "capture-rtmp" | "capture-resi" | "capture-preset") => {
                    app.ui_state.capture.open = true;
                    app.ui_state.capture.naming = initial_view == Some("capture-preset");
                    if initial_view == Some("capture-rtmp") {
                        app.ui_state.capture.draft.target =
                            presenter_media::capture::Destination::Rtmp;
                        app.ui_state.capture.draft.kbps = 2500;
                    }
                    if initial_view == Some("capture-resi") {
                        app.ui_state.capture.draft.target =
                            presenter_media::capture::Destination::Resi;
                    }
                }
                Some("bible") => app.show_bible = true,
                Some("quick-text") => app.ui_state.text_tools_open = true,
                Some("copyright") => app.open_studio_overlay("CCLI"),
                Some("new-playlist") => app.library_create_playlist(),
                Some("clear-groups") => {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("clear-group-menu-settings"), true)
                    });
                }
                _ => {}
            }
        }
        if initial_view == Some("search") {
            app.ui_state.search_open = true;
            app.ui_state.search_focus = true;
        }
        if initial_view == Some("looks") {
            app.ui_state.looks_open = true;
        }
        if initial_view == Some("keymap") {
            app.open_keyboard_mapping_editor(ctx);
        }
        if let Some(page) = initial_view.and_then(|v| v.strip_prefix("settings-"))
            && let Some(page) = ui::settings::SettingsPage::ALL
                .into_iter()
                .find(|p| p.label(false).eq_ignore_ascii_case(page))
        {
            app.ui_state.settings.page = page;
            app.show_settings = true;
        }
        if initial_view == Some("update") {
            app.ui_state.check_update = true;
        }
        if initial_view == Some("about") {
            app.ui_state.about_open = true;
        }
        if initial_view == Some("settings") {
            app.show_settings = true;
        }
        if demo && let Some(view) = initial_view.and_then(|v| v.strip_prefix("screens-")) {
            app.inspect_display_tab(view);
        }
        if initial_view == Some("screens") {
            app.show_screens = true;
        }
        if initial_view == Some("automation") {
            app.show_automation = true;
        }
        if initial_view == Some("props") {
            app.open_overlay_editor(Layer::Props);
        }
        if initial_view == Some("masks") {
            app.open_overlay_editor(Layer::Mask);
        }
        if let Some(path) = args
            .iter()
            .position(|arg| arg == "--ui-menu")
            .and_then(|i| args.get(i + 1))
        {
            app.open_application_menu(ctx, path);
        }
        if initial_view == Some("sources") {
            app.features.show_sources = true;
        }
        if initial_view == Some("playlist") {
            let source = app
                .workspace
                .native_sources
                .iter()
                .filter(|source| source.kind == "propresenter-playlist")
                .find(|source| source.name == "Media")
                .or_else(|| {
                    app.workspace
                        .native_sources
                        .iter()
                        .find(|source| source.kind == "propresenter-playlist")
                });
            if let Some(source) = source {
                let result = app
                    .store
                    .as_ref()
                    .ok_or("Storage unavailable".to_owned())
                    .and_then(|store| store.load_native(&source.id).map_err(|e| e.to_string()))
                    .and_then(|bytes| bytes.ok_or("Required original source is missing".to_owned()))
                    .and_then(|bytes| {
                        native_playlist_editor::PlaylistEditor::new(source.name.clone(), &bytes)
                    });
                match result {
                    Ok(editor) => app.features.playlist_editor = Some(editor),
                    Err(error) => app.status = error,
                }
            }
        }
        app
    }
    fn tr<'a>(&self, en: &'a str, ru: &'a str) -> &'a str {
        if self.workspace.language == "ru" {
            ru
        } else {
            en
        }
    }
    fn selected(&self) -> Option<&Presentation> {
        self.workspace.presentations.get(self.selected_presentation)
    }
    fn slide(&self) -> Option<&Slide> {
        self.selected()
            .and_then(|p| p.slides.get(self.selected_slide))
    }
    fn mark_changed(&mut self) {
        self.dirty = true;
    }
    fn should_sync_workspace(&self, connected: bool) -> bool {
        self.storage_error.is_none() && connected && !self.workspace_synced
    }
    fn save(&mut self) {
        self.last_save = Instant::now();
        if let Some(error) = &self.storage_error {
            self.status = error.clone();
            return;
        }
        match self
            .store
            .as_ref()
            .ok_or_else(|| "Storage unavailable".to_string())
            .and_then(|s| s.save_workspace(&self.workspace).map_err(|e| e.to_string()))
        {
            Ok(()) => {
                self.dirty = false;
                self.last_save = Instant::now();
                self.ui_state.activity.save_error = None;
                self.client.workspace(&self.workspace);
                if let Some(warning) = self
                    .store
                    .as_ref()
                    .and_then(|store| store.snapshot_warning())
                {
                    self.notify(
                        format!(
                            "{} {warning}",
                            self.tr(
                                "Library saved, but the recovery copy could not be updated.",
                                "Библиотека сохранена. Не удалось обновить резервную копию."
                            )
                        ),
                        true,
                    );
                }
            }
            Err(e) => {
                self.ui_state.activity.save_error = Some(e.clone());
                self.notify(e, true);
            }
        }
    }
    fn take(&mut self, index: usize) {
        let order = self.play_order();
        if let Some(position) = order.iter().position(|candidate| *candidate == index) {
            self.take_order_position(position);
        } else if let Some(p) = self.selected()
            && let Some(slide) = p.slides.get(index)
            && !slide.behavior.disabled
        {
            self.client.command(p.cue(slide, None));
            self.ui_state.advance = None;
            self.selected_slide = index;
            self.features.playback_selection = None;
        }
    }
    fn next(&mut self, delta: isize) {
        let live = self.client.snapshot().state;
        if let Some(s) = &live.current
            && self.slide().is_some_and(|q| q.id == s.id)
            && (delta > 0 && live.builds.step < s.step_count() || delta < 0 && live.builds.step > 0)
        {
            self.client.command(Command::StepBuild {
                backwards: delta < 0,
            });
            return;
        }
        let order = self.play_order();
        if order.is_empty() {
            return;
        }
        if !order.contains(&self.selected_slide) {
            if let Some(p) = self.selected() {
                let enabled = |i: &usize| !p.slides[*i].behavior.disabled;
                if let Some(pos) = if delta < 0 {
                    order.iter().rposition(enabled)
                } else {
                    order.iter().position(enabled)
                } {
                    self.take_order_position(pos);
                }
            }
            return;
        }
        let position = self
            .features
            .playback_selection
            .as_ref()
            .filter(|(id, position)| {
                self.selected().is_some_and(|p| &p.id == id)
                    && order.get(*position) == Some(&self.selected_slide)
            })
            .map(|(_, position)| *position)
            .unwrap_or_else(|| {
                order
                    .iter()
                    .position(|index| *index == self.selected_slide)
                    .unwrap_or(0)
            });
        if let Some(p) = self.selected() {
            let target = if delta < 0 {
                (0..position)
                    .rev()
                    .find(|&i| !p.slides[order[i]].behavior.disabled)
            } else {
                (position + 1..order.len()).find(|&i| !p.slides[order[i]].behavior.disabled)
            };
            if let Some(pos) = target {
                self.take_order_position(pos);
            }
        }
    }
    fn add_sample_content(&mut self) {
        let mut sample = match sample::build(&self.data_dir, &self.workspace.language) {
            Ok(sample) => sample,
            Err(error) => {
                self.notify(
                    format!(
                        "{} {error}",
                        self.tr("Could not add the sample.", "Не удалось добавить пример.")
                    ),
                    true,
                );
                return;
            }
        };
        let Some(list) = sample.playlists.pop() else {
            return;
        };
        let first = self.workspace.presentations.len();
        self.checkpoint();
        self.workspace.media.extend(sample.media);
        self.workspace
            .media_collections
            .extend(sample.media_collections);
        self.media_ui.source = ui::media::MediaSource::All;
        self.media_ui.selected_collection = None;
        self.media_search.clear();
        self.workspace.presentations.extend(sample.presentations);
        let playlist_id = list.id.clone();
        self.workspace.playlists.push(list);
        self.select_document(first);
        self.search.clear();
        self.ui_state.library_scope = ui::LibraryScope::Playlist(playlist_id.clone());
        self.ui_state.library_occurrence = Some((playlist_id, 0));
        self.ui_state.grid_scroll_target = self.ui_state.library_occurrence.clone();
        self.mode = Mode::Show;
    }
    fn add_presentation(&mut self) {
        let category = match &self.ui_state.library_scope {
            ui::LibraryScope::Category(category) => category.clone(),
            _ => "Presentation".into(),
        };
        self.checkpoint();
        self.workspace.presentations.push(Presentation {
            copyright: Default::default(),
            announcement: false,
            id: new_id(),
            name: self.tr("New presentation", "Новая презентация").into(),
            category,
            slides: vec![Self::empty_slide(
                self.tr("Slide 1", "Слайд 1"),
                1920.,
                1080.,
                if self.ui_state.desktop_layout { 0 } else { 350 },
            )],
            arrangements: vec![],
            selected_arrangement: None,
            source_path: None,
        });
        self.reveal_added_presentation(self.workspace.presentations.len() - 1, true);
    }

    fn reveal_added_presentation(&mut self, index: usize, add_to_playlist: bool) {
        let Some(p) = self.workspace.presentations.get(index) else {
            return;
        };
        let id = p.id.clone();
        let category = p.category.clone();
        self.search.clear();
        self.select_document(index);
        self.ui_state.collapsed_presentations.remove(&id);
        self.ui_state.grid_scroll_target = None;
        self.show_welcome = false;
        match &self.ui_state.library_scope {
            ui::LibraryScope::Playlist(playlist) if add_to_playlist => {
                if let Some(list) = self
                    .workspace
                    .playlists
                    .iter_mut()
                    .find(|p| &p.id == playlist)
                {
                    let position = list.presentation_ids.len();
                    list.insert_presentation(position, id);
                    self.ui_state.library_occurrence = Some((list.id.clone(), position));
                    self.ui_state.grid_scroll_target = self.ui_state.library_occurrence.clone();
                    return;
                }
            }
            ui::LibraryScope::Category(active) if active == &category => return,
            ui::LibraryScope::Library(active)
                if add_to_playlist && self.workspace.move_document(&id, Some(active)).is_ok() =>
            {
                return;
            }
            _ => {}
        }
        self.ui_state.library_scope = self
            .workspace
            .library_of(&id)
            .map_or(ui::LibraryScope::All, |lib| {
                ui::LibraryScope::Library(lib.to_owned())
            });
    }
    fn empty_slide(name: &str, width: f32, height: f32, transition_ms: u32) -> Slide {
        let mut slide = Slide::text(name, "", "");
        for object in &mut slide.objects {
            object.rect = presenter_core::Rect {
                x: width / 8.,
                y: height / 8.,
                width: width * 0.75,
                height: height * 0.75,
            };
            if let ObjectContent::Text { text } = &mut object.content {
                text.font_family = "Arial".into();
                text.font_size = 50.;
                text.line_height = 1.;
                text.color = [255; 4];
            }
        }
        slide.width = width;
        slide.height = height;
        slide.transition_ms = transition_ms;
        slide
    }

    fn add_slide(&mut self) {
        if self.selected().is_none() {
            self.add_presentation();
            return;
        }
        self.checkpoint();
        self.ui_state.slide_selection.clear();
        let name = self.tr("New slide", "Новый слайд").to_owned();
        if let Some(p) = self
            .workspace
            .presentations
            .get_mut(self.selected_presentation)
        {
            let slide = match p.slides.get(self.selected_slide) {
                Some(old) => Self::empty_slide(
                    &name,
                    old.width,
                    old.height,
                    if self.ui_state.desktop_layout {
                        old.transition_ms
                    } else {
                        350
                    },
                ),
                None => Self::empty_slide(&name, 1920., 1080., 0),
            };
            p.slides
                .insert((self.selected_slide + 1).min(p.slides.len()), slide);
            self.selected_slide = (self.selected_slide + 1).min(p.slides.len() - 1);
            self.selected_object = None;
            self.features.playback_selection = None;
            self.reflow_draft = None;
        }
    }
    fn import(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Presentations",
                &[
                    "pro",
                    "proBundle",
                    "proPlaylist",
                    "proTheme",
                    "pptx",
                    "txt",
                    "presenter",
                    "rvbible",
                ],
            )
            .pick_file()
        {
            self.begin_file_import(path);
        }
    }
    fn import_path(&mut self, path: PathBuf) {
        self.import_path_to(path, None);
    }
    fn import_path_to(&mut self, path: PathBuf, destination: Option<&ui::import::Destination>) {
        if let Some(error) = &self.storage_error {
            self.status = error.clone();
            return;
        }
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rvbible"))
        {
            self.queue_translations([path]);
            return;
        }
        if path
            .extension()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.eq_ignore_ascii_case("txt"))
        {
            self.import_text_path(&path);
            return;
        }
        if ui::media::media_kind(&path).is_some() {
            self.import_media_paths(vec![path]);
            return;
        }
        if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("pptx"))
        {
            self.import_powerpoint(&path);
            return;
        }
        if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("presenter"))
        {
            self.open_bundle(path);
            return;
        }
        match presenter_compat::import_path_with_assets(&path, &self.data_dir.join("assets")) {
            Ok(mut report) => {
                if let Some(dest) = destination
                    && let Err(error) = self.prepare_interactive_import(&mut report, dest)
                {
                    self.status = format!(
                        "{} {error}",
                        self.tr("Import stopped.", "Импорт остановлен.")
                    );
                    return;
                }
                let native_ids: std::collections::HashSet<_> = report
                    .native_documents
                    .iter()
                    .map(|doc| doc.presentation().id)
                    .collect();
                let mut ids: std::collections::HashSet<_> = self
                    .workspace
                    .presentations
                    .iter()
                    .map(|p| p.id.clone())
                    .collect();
                if report
                    .presentations
                    .iter()
                    .any(|p| !ids.insert(p.id.clone()))
                {
                    self.status=self.tr("Import stopped: duplicate presentation identifiers. Existing content was preserved.","Импорт остановлен: эти идентификаторы презентаций уже существуют. Существующие данные сохранены.").into();
                    return;
                }
                let mut playlist_ids: std::collections::HashSet<_> = self
                    .workspace
                    .playlists
                    .iter()
                    .map(|playlist| playlist.id.as_str())
                    .collect();
                if report
                    .playlists
                    .iter()
                    .any(|playlist| !playlist_ids.insert(playlist.id.as_str()))
                {
                    self.status = self.tr(
                        "Import stopped: duplicate playlist identifiers. Existing content was preserved.",
                        "Импорт остановлен: эти идентификаторы плейлистов уже существуют. Существующие данные сохранены.",
                    ).into();
                    return;
                }
                for p in &mut report.presentations {
                    if p.source_path.is_none() && native_ids.contains(&p.id) {
                        p.source_path = Some(format!("{}#{}", path.display(), p.id));
                    }
                }
                let mut candidate = self.workspace.clone();
                let n = report.presentations.len();
                candidate.presentations.extend(report.presentations);
                candidate.playlists.extend(report.playlists);
                candidate.media.extend(report.media);
                candidate.media_collections.extend(report.media_collections);
                if let Some(dest) = destination
                    && let Err(error) =
                        dest.place(&mut candidate, self.workspace.presentations.len())
                {
                    self.status = format!(
                        "{} {error}",
                        self.tr("Import stopped.", "Импорт остановлен.")
                    );
                    return;
                }
                if let Err(error) = candidate.validate() {
                    self.status = format!(
                        "{}: {error}",
                        self.tr(
                            "Import stopped; invalid combined workspace",
                            "Импорт остановлен: некорректное объединённое пространство"
                        )
                    );
                    return;
                }
                let mut additional_sources = Vec::new();
                let persisted = self
                    .store
                    .as_ref()
                    .ok_or_else(|| "Storage unavailable".to_owned())
                    .and_then(|store| {
                        // Undo can still reference a removed document. Never replace its
                        // original source with a different import reusing the same ID.
                        for doc in &report.native_documents {
                            if store
                                .load_native(&doc.presentation().id)
                                .map_err(|error| error.to_string())?
                                .is_some_and(|bytes| bytes != doc.original_bytes())
                            {
                                return Err("An imported presentation conflicts with a preserved native source. Import it into a separate workspace.".into());
                            }
                        }
                        for playlist in &report.native_playlists {
                            let id =
                                format!("native-playlist-{}-{}", playlist.kind, playlist.root().id);
                            if store
                                .load_native(&id)
                                .map_err(|error| error.to_string())?
                                .is_some_and(|bytes| bytes != playlist.original_bytes())
                            {
                                return Err(
                                    "An imported native playlist conflicts with a preserved source"
                                        .into(),
                                );
                            }
                            additional_sources.push(NativeSource {
                                id,
                                name: match playlist.kind {
                                    1 => "Library",
                                    2 => "Media",
                                    _ => "Audio",
                                }
                                .into(),
                                kind: "propresenter-playlist".into(),
                            });
                        }
                        for doc in &report.native_documents {
                            store
                                .save_native(&doc.presentation().id, doc.original_bytes())
                                .map_err(|error| error.to_string())?;
                        }
                        for (source, playlist) in additional_sources.iter().zip(&report.native_playlists) {
                            store
                                .save_native(&source.id, playlist.original_bytes())
                                .map_err(|error| error.to_string())?;
                        }
                        Ok(())
                    });
                if let Err(error) = persisted {
                    self.status = format!(
                        "Import stopped: required native source could not be saved; existing workspace was preserved: {error}"
                    );
                    return;
                }
                self.checkpoint();
                // Publish imported documents only after every required source has been persisted.
                for doc in report.native_documents {
                    self.native.insert(doc.presentation().id, doc);
                }
                self.workspace = candidate;
                if n > 0 {
                    self.reveal_added_presentation(self.workspace.presentations.len() - n, false);
                }
                for source in additional_sources {
                    if !self
                        .workspace
                        .native_sources
                        .iter()
                        .any(|old| old.id == source.id)
                    {
                        self.workspace.native_sources.push(source);
                    }
                }
                self.status = format!(
                    "{} {n}. {} {}",
                    self.tr("Imported:", "Импортировано:"),
                    self.tr("Warnings:", "Замечаний:"),
                    report.warnings.len()
                );
                self.features.import_warnings = report.warnings;
                self.dirty = true;
            }
            Err(e) => self.status = format!("Import: {e}"),
        }
    }
    fn export(&mut self) {
        if let Some(p) = self.selected().cloned()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!(
                    "{}.{}",
                    p.name,
                    if p.category == "Theme" {
                        "proTheme"
                    } else {
                        "pro"
                    }
                ))
                .add_filter(
                    self.tr("Presentation or theme", "Презентация или тема"),
                    &["pro", "proTheme"],
                )
                .save_file()
        {
            let result = self.native_bytes(&p).and_then(|bytes| {
                presenter_store::atomic_write(&path, &bytes).map_err(|e| e.to_string())
            });
            match result {
                Ok(()) => self.status = format!("Exported {}", path.display()),
                Err(e) => self.status = format!("Export: {e}"),
            }
        }
    }
    fn save_bundle(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.presenter", self.workspace.name))
            .add_filter("Ekkya Studio", &["presenter"])
            .save_file()
        {
            match self
                .store
                .as_ref()
                .ok_or_else(|| "Storage unavailable".to_owned())
                .and_then(|s| {
                    s.export_bundle(&path, &self.workspace)
                        .map_err(|e| e.to_string())
                }) {
                Ok(()) => self.status = format!("Saved portable workspace: {}", path.display()),
                Err(e) => self.status = e,
            }
        }
    }
    fn refresh_workspace_fonts(&mut self) {
        match presenter_store::Store::read_fonts(&self.data_dir, &self.workspace) {
            Ok(fonts) => self.renderer.set_workspace_fonts(fonts),
            Err(error) => {
                self.renderer.set_workspace_fonts(Default::default());
                self.notify(error.to_string(), true);
            }
        }
    }
    fn open_bundle(&mut self, path: PathBuf) {
        if let Some(error) = &self.storage_error {
            self.status = error.clone();
            return;
        }
        let result = self
            .store
            .as_ref()
            .ok_or_else(|| "Storage unavailable".to_owned())
            .and_then(|s| s.import_bundle(&path).map_err(|e| e.to_string()));
        match result {
            Ok(workspace) => {
                self.checkpoint();
                self.imports.cancel_all();
                self.workspace = workspace;
                self.refresh_workspace_fonts();
                self.select_document(0);
                self.ui_state.library_scope = ui::LibraryScope::All;
                self.ui_state.grid_scroll_target = None;
                self.ui_state.collapsed_presentations.clear();
                self.search.clear();
                self.media_search.clear();
                self.media_ui = Default::default();
                self.native.clear();
                self.show_welcome = false;
                self.features.profile = None;
                self.features.pending_outputs.clear();
                self.features
                    .restore_sources(&self.workspace, self.store.as_ref());
                for p in &self.workspace.presentations {
                    if let Some(bytes) = self
                        .store
                        .as_ref()
                        .and_then(|s| s.load_native(&p.id).ok().flatten())
                        && let Ok(doc) = presenter_compat::ProDocument::parse(&bytes)
                    {
                        self.native.insert(p.id.clone(), doc);
                    }
                }
                self.save();
            }
            Err(e) => self.status = e,
        }
    }
    fn native_bytes(&self, p: &Presentation) -> Result<Vec<u8>, String> {
        if let Some(native) = self.native.get(&p.id) {
            return native.export_edited(p).map_err(|e| e.to_string());
        }
        if let Some(store) = &self.store
            && let Some(bytes) = store.load_native(&p.id).map_err(|e| e.to_string())?
        {
            return presenter_compat::ProDocument::parse(&bytes)
                .map_err(|e| e.to_string())?
                .export_edited(p)
                .map_err(|e| e.to_string());
        }
        if p.source_path.is_some() {
            return Err("The original native source is unavailable; export is blocked to preserve unknown data".into());
        }
        if p.category == "Theme" {
            presenter_compat::export_theme(p).map_err(|e| e.to_string())
        } else {
            presenter_compat::export_presentation(p).map_err(|e| e.to_string())
        }
    }
    fn add_media(&mut self) {
        self.open_local_media_dialog();
    }
    fn manage_asset(&self, path: &std::path::Path) -> Result<PathBuf, String> {
        if let Some(error) = &self.storage_error {
            return Err(error.clone());
        }
        if !self.workspace.settings.manage_assets {
            if !path.is_file() {
                return Err("Missing media file".into());
            }
            return path.canonicalize().map_err(|e| e.to_string());
        }
        self.store
            .as_ref()
            .ok_or_else(|| "Storage unavailable".to_owned())?
            .import_asset(path)
            .map_err(|e| e.to_string())
    }
    fn export_png(&mut self) {
        if let Some(slide) = self.slide().cloned()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!("{}.png", slide.name))
                .add_filter("PNG", &["png"])
                .save_file()
        {
            let result = (|| -> Result<(), String> {
                let image = self
                    .renderer
                    .export_slide(&slide, slide.width as u32, slide.height as u32)
                    .map_err(|e| e.to_string())?;
                let mut png = std::io::Cursor::new(Vec::new());
                image
                    .write_to(&mut png, image::ImageFormat::Png)
                    .map_err(|e| e.to_string())?;
                presenter_store::atomic_write(&path, &png.into_inner()).map_err(|e| e.to_string())
            })();
            self.status = match result {
                Ok(()) => format!("PNG: {}", path.display()),
                Err(error) => error,
            };
        }
    }
    fn reconcile_output_switches(&mut self, live: &LiveState) {
        for output in &mut self.workspace.outputs {
            if let Some(actual) = live.outputs.iter().find(|o| o.id == output.id) {
                match self.features.pending_outputs.get(&output.id).copied() {
                    Some(desired) if desired != actual.enabled => output.enabled = desired,
                    _ => {
                        output.enabled = actual.enabled;
                        self.features.pending_outputs.remove(&output.id);
                    }
                }
            }
        }
    }
    fn toggle_output(&mut self, role: ScreenRole) {
        let connection = self.client.snapshot();
        if !connection.connected {
            self.status = self
                .tr(
                    "The show process is not connected.",
                    "Нет связи с процессом показа.",
                )
                .into();
            return;
        }
        self.reconcile_output_switches(&connection.state);
        if !self.workspace.outputs.iter().any(|o| o.role == role) {
            self.open_screen_configuration();
            return;
        }
        let enabled = !self
            .workspace
            .outputs
            .iter()
            .any(|o| o.role == role && o.enabled);
        self.mark_changed();
        for o in self.workspace.outputs.iter_mut().filter(|o| o.role == role) {
            o.enabled = enabled && !o.routing.disabled;
            self.features
                .pending_outputs
                .insert(o.id.clone(), o.enabled);
            if o.enabled
                && o.routing.device_name.is_empty()
                && matches!(o.target, OutputTarget::Placeholder)
            {
                o.target = OutputTarget::System {
                    monitor: None,
                    fullscreen: false,
                };
            }
        }
        self.client.command(Command::SetOutputs {
            outputs: self.workspace.outputs.clone(),
        });
    }
    fn retry_show(&mut self) {
        if self.storage_error.is_none()
            && let Some(supervisor) = &mut self.supervisor
        {
            supervisor.retry();
            self.client.retry_connection();
        }
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // egui drops focus at the start of the Escape frame. Preserve who
        // owned the press so leaving a field cannot also clear a live slide.
        for event in &input.events {
            if let egui::Event::Key {
                key: egui::Key::Escape,
                pressed,
                repeat: false,
                ..
            } = event
            {
                if !pressed {
                    self.ui_state.escape_held = false;
                } else if !self.ui_state.escape_held {
                    self.ui_state.escape_held = true;
                    self.ui_state.escape_from_field = ctx.egui_wants_keyboard_input();
                }
            }
            if matches!(event, egui::Event::WindowFocused(false)) {
                self.ui_state.escape_held = false;
            }
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let closing = ctx.input(|i| i.viewport().close_requested());
        if !closing
            && self.startup.phase == startup::Phase::Studio
            && let Some(supervisor) = &mut self.supervisor
        {
            supervisor.manage(
                self.port,
                &self.data_dir,
                self.client.connected(),
                Instant::now(),
            );
        }
        if closing && self.imports.busy() {
            self.imports.cancel_all();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.notify(
                self.tr(
                    "Pending imports cancelled. Close again to exit.",
                    "Импорт отменён. Закройте окно ещё раз для выхода.",
                )
                .into(),
                false,
            );
        }
        if closing && self.dirty && !self.discard_close {
            self.save();
            if self.dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_failed = true;
            }
        }
    }
    fn on_exit(&mut self) {
        self.save_ui_preferences();
        if self.dirty && self.storage_error.is_none() && !self.discard_close {
            self.save();
        }
    }
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        if self.ui_state.reset_panels {
            self.ui_state.reset_panels = false;
            ctx.data_mut(|data| {
                for id in ["library_sidebar", "output_preview", "media_bin"] {
                    data.remove::<egui::containers::panel::PanelState>(egui::Id::new(id));
                }
            });
        }
        self.frames += 1;
        self.studio_account.tick();
        if self.startup_frame(root) {
            if self.screenshot.is_some() {
                self.capture_operator(&ctx, true);
            }
            return;
        }
        if self.frames == 1
            && let Some(size) = cli_window_size()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(1280., 688.)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
        }
        if self.last_ui_preferences_save.elapsed() > Duration::from_secs(2) {
            self.save_ui_preferences();
        }
        let connection = self.client.snapshot();
        if connection.pid != self.runtime_pid || !connection.connected {
            self.features.pending_outputs.clear();
            self.workspace_synced = false;
            self.runtime_pid = connection.pid;
        }
        if connection.connected && !self.show_screens {
            self.reconcile_output_switches(&connection.state);
        }
        if connection.connected && self.features.profile_pending {
            self.features.profile_pending = false;
            if let Err(error) = self.apply_profile() {
                self.status = error;
            }
        }
        self.midi_tick(&ctx);
        if self.should_sync_workspace(connection.connected) {
            self.client.workspace(&self.workspace);
            // A new show has no output configuration yet. Initialize it once;
            // a recovered show keeps its independently confirmed live outputs.
            if connection.state.revision == 0 && connection.state.outputs.is_empty() {
                let mut outputs = self.workspace.outputs.clone();
                if self.workspace.settings.auto_screens {
                    for output in &mut outputs {
                        if !output.routing.disabled
                            && matches!(output.target, OutputTarget::System { .. })
                        {
                            output.enabled = true;
                        }
                    }
                }
                self.client.command(Command::SetOutputs { outputs });
                if self.workspace.settings.starter_timers && connection.state.timers.is_empty() {
                    for timer in ui::timer_editor::starter_timers() {
                        self.client.command(Command::SetTimer { timer });
                    }
                }
                if !self.workspace.stage_layouts.is_empty() {
                    self.client.command(Command::SetStageLayouts {
                        layouts: self.workspace.stage_layouts.clone(),
                        assignments: self.workspace.stage_assignments.clone(),
                    });
                }
            }
            self.workspace_synced = true;
        } else if !connection.connected || self.storage_error.is_some() {
            self.workspace_synced = false;
        }
        if let Some(version) = self.updates.tick(
            self.ui_state.check_update,
            self.check_online
                && self.workspace.settings.notify_updates
                && self.started.elapsed() > Duration::from_secs(5),
            self.workspace.settings.beta_updates,
        ) {
            self.notify(
                format!(
                    "{} {version} · {}",
                    self.tr("Update available", "Доступно обновление"),
                    self.tr("Settings → Updates", "Настройки → Обновления")
                ),
                false,
            );
        }
        self.poll_translation_import(&ctx);
        self.poll_media_queue(&ctx);
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .collect::<Vec<_>>()
        });
        if !self.handle_bin_file_drop(&ctx) {
            for path in dropped {
                self.begin_file_import(path);
            }
        }
        self.media_ui.media_focus(&ctx);
        self.media_ui.reset_drop_regions();
        self.poll_slide_advance(&ctx);
        self.top(root);
        let stage_editor = self.ui_state.desktop_layout
            && self.show_stage_editor
            && !self.features.profile_pending;
        if self.mode != Mode::Edit && !stage_editor {
            self.preview_panel(root);
            if !self.show_bible || !self.ui_state.bible_view.quick_view() {
                self.bottom(root);
                self.sidebar(root);
            }
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(30, 30, 30))
                    .inner_margin(
                        if self.mode == Mode::Show || stage_editor || self.ui_state.desktop_layout {
                            0
                        } else {
                            8
                        },
                    ),
            )
            .show(root, |ui| {
                if stage_editor {
                    self.desktop_stage_editor(ui);
                } else if self.show_bible {
                    self.bible_workspace(ui);
                } else if self.mode == Mode::Show {
                    self.slide_grid(ui);
                } else if self.mode == Mode::Edit {
                    self.editor(ui);
                } else {
                    self.reflow(ui);
                }
            });
        self.dialogs(&ctx);
        self.automation_dialog(&ctx);
        self.feature_dialogs(&ctx);
        self.show_activity(&ctx);
        if self.dirty
            && self.last_save.elapsed() > Duration::from_secs(self.ui_state.autosave_seconds)
        {
            self.save();
        }
        if self.smoke
            && self.smoke_phase == 0
            && connection.connected
            && !self.features.profile_pending
        {
            self.take(0);
            self.toggle_output(ScreenRole::Audience);
            self.toggle_output(ScreenRole::Stage);
            self.smoke_phase = 1;
            self.smoke_changed_at = Instant::now();
        }
        if self.smoke
            && self.smoke_phase == 1
            && self.smoke_changed_at.elapsed() > Duration::from_secs(1)
        {
            self.selected_slide = 1;
            self.take(1);
            self.save();
            self.smoke_phase = 2;
            self.smoke_changed_at = Instant::now();
        }
        self.capture_operator(&ctx, false);
        let smoke_complete = self.smoke_phase == 2
            && self.smoke_changed_at.elapsed() > Duration::from_secs(3)
            && self.screenshot.as_ref().is_none_or(|path| path.is_file());
        if self.smoke && (smoke_complete || self.started.elapsed() > Duration::from_secs(60)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
impl App {
    fn capture_operator(&mut self, ctx: &egui::Context, startup: bool) {
        if !self.screenshot_requested
            && self.screenshot.is_some()
            && (startup
                || !self.posters.loading()
                || self.started.elapsed() > Duration::from_secs(7))
            && ((!self.smoke && self.frames > if startup { 5 } else { 45 })
                || (self.smoke
                    && self.smoke_phase == 2
                    && self.smoke_changed_at.elapsed() > Duration::from_millis(500)))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.screenshot_requested = true;
        }
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event
                && let Some(path) = &self.screenshot
            {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = image::save_buffer(
                    path,
                    &bytes,
                    image.size[0] as u32,
                    image.size[1] as u32,
                    image::ColorType::Rgba8,
                );
            }
        }
        if self.screenshot_requested
            && self.screenshot.as_ref().is_some_and(|p| p.is_file())
            && std::env::args().any(|a| a == "--exit-after-capture")
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if startup {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
    }
}
