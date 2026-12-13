#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod client;
mod editor;
mod features;
mod native_playlist_editor;
mod stage_editor;
#[cfg(test)]
mod tests;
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
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Presentation Studio\n  --ui-menu PATH       Open named menu for visual inspection (e.g. File/Import)\n  --workspace-file PATH Load JSON fixture in --demo only\n  --playlist NAME       Select playlist\n  --window-size WxH     Operator content size in points\n  --ui-scale NUMBER     Explicit display scale\n  --exit-after-capture  Close after saving screenshot\n  --demo                Separate offline sample workspace\n  --data-dir PATH       Local data directory\n  --port NUMBER         Loopback show-process port\n  --language ru|en      Interface language\n  --view show|edit|edit-shape|reflow|stage|themes|playlist|sources|timer|settings|screens|automation|props|masks  Initial view\n  --import PATH         Import a document or Documents workspace\n  --configuration PATH Import screens, Stage layouts and timers\n  --smoke-test          Isolated demo visual smoke test\n  --screenshot PATH     Save the operator window as PNG"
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("com.presentationstudio.Presenter")
            .with_icon(application_icon())
            .with_inner_size(cli_window_size().unwrap_or([1440.0, 920.0]))
            .with_min_inner_size([1280.0, 688.0]),
        renderer: eframe::Renderer::Wgpu,
        persist_window: !demo && cli_window_size().is_none(),
        ..Default::default()
    };
    eframe::run_native(
        "Presentation Studio",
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
    workspace: Workspace,
    store: Option<presenter_store::Store>,
    storage_error: Option<String>,
    renderer: Renderer,
    client: client::RuntimeClient,
    selected_presentation: usize,
    selected_slide: usize,
    selected_object: Option<usize>,
    mode: Mode,
    search: String,
    media_search: String,
    show_screens: bool,
    show_settings: bool,
    show_welcome: bool,
    status: String,
    dirty: bool,
    last_save: Instant,
    undo: Vec<Workspace>,
    redo: Vec<Workspace>,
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
    live_texture: Option<egui::TextureHandle>,
    last_preview: Option<std::sync::Arc<image::RgbaImage>>,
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
        let mut workspace = if demo {
            Workspace::demo()
        } else {
            match store.as_ref().map(|s| s.load_workspace()) {
                Some(Ok(Some(ws))) => ws,
                Some(Ok(None)) => Workspace::default(),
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
        let welcome = workspace.presentations.is_empty() && storage_error.is_none();
        let error = if launch_runtime {
            client::ensure_runtime(port, &data_dir).err()
        } else {
            None
        };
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
        let mut app = Self {
            workspace,
            store,
            storage_error,
            renderer: Renderer::default(),
            client,
            selected_presentation: if demo { 1 } else { 0 },
            selected_slide: 0,
            selected_object: if mode == Mode::Edit { Some(0) } else { None },
            mode,
            search: String::new(),
            media_search: String::new(),
            show_screens: false,
            show_settings: false,
            show_welcome: welcome,
            status: profile_error.or(error).unwrap_or_default(),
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
            live_texture: None,
            last_preview: None,
            message: String::new(),
            stage_message: String::new(),
            timer_seconds: 300.0,
            timer_name: "Countdown".into(),
            reflow_draft: None,
            workspace_synced: false,
            show_bible: false,
            bible,
            bible_translation: String::new(),
            bible_query: String::new(),
            bible_results: vec![],
            bible_import: None,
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
        app.load_ui_preferences();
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
            app.features.timer_editor = Some(ShowTimer {
                id: "operator-countdown".into(),
                name: app.tr("Countdown", "Обратный отсчёт").into(),
                duration_seconds: 300.,
                remaining_seconds: 300.,
                running: false,
            });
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
        if initial_view == Some("search") {
            app.ui_state.search_open = true;
        }
        if initial_view == Some("looks") {
            app.ui_state.looks_open = true;
        }
        if initial_view == Some("keymap") {
            app.open_keyboard_mapping_editor(ctx);
        }
        if initial_view == Some("settings") {
            app.show_settings = true;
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
    fn checkpoint(&mut self) {
        self.undo.push(self.workspace.clone());
        if self.undo.len() > 80 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }
    fn mark_changed(&mut self) {
        self.dirty = true;
    }
    fn should_sync_workspace(&self, connected: bool) -> bool {
        self.storage_error.is_none() && connected && !self.workspace_synced
    }
    fn save(&mut self) {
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
                self.status = self
                    .tr("Workspace saved", "Рабочее пространство сохранено")
                    .into();
                self.client.workspace(&self.workspace);
            }
            Err(e) => self.status = e,
        }
    }
    fn take(&mut self, index: usize) {
        let order = self.play_order();
        if let Some(position) = order.iter().position(|candidate| *candidate == index) {
            self.take_order_position(position);
        } else if let Some(p) = self.selected()
            && let Some(slide) = p.slides.get(index)
        {
            self.client.command(Command::Take {
                presentation_name: p.name.clone(),
                slide: slide.clone(),
                next: None,
            });
            self.selected_slide = index;
            self.features.playback_selection = None;
        }
    }
    fn next(&mut self, delta: isize) {
        let order = self.play_order();
        if order.is_empty() {
            return;
        }
        if !order.contains(&self.selected_slide) {
            self.take_order_position(if delta < 0 { order.len() - 1 } else { 0 });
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
        self.take_order_position(
            (position as isize + delta).clamp(0, order.len() as isize - 1) as usize,
        );
    }
    fn add_presentation(&mut self) {
        self.checkpoint();
        self.workspace.presentations.push(Presentation {
            id: new_id(),
            name: self.tr("New presentation", "Новая презентация").into(),
            category: "Presentation".into(),
            slides: vec![Slide::text("Slide 1", "", "")],
            arrangements: vec![],
            selected_arrangement: None,
            source_path: None,
        });
        self.selected_presentation = self.workspace.presentations.len() - 1;
        self.selected_slide = 0;
    }
    fn add_slide(&mut self) {
        self.checkpoint();
        let name = self.tr("New slide", "Новый слайд").to_owned();
        if let Some(p) = self
            .workspace
            .presentations
            .get_mut(self.selected_presentation)
        {
            p.slides.insert(
                (self.selected_slide + 1).min(p.slides.len()),
                Slide::text(&name, "", ""),
            );
            self.selected_slide = (self.selected_slide + 1).min(p.slides.len() - 1);
        }
    }
    fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.workspace, previous));
            self.selected_presentation = self
                .selected_presentation
                .min(self.workspace.presentations.len().saturating_sub(1));
            self.selected_slide = 0;
            self.reflow_draft = None;
            self.dirty = true;
        }
    }
    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.workspace, next));
            self.selected_presentation = self
                .selected_presentation
                .min(self.workspace.presentations.len().saturating_sub(1));
            self.selected_slide = 0;
            self.reflow_draft = None;
            self.dirty = true;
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
                    "presenter",
                ],
            )
            .pick_file()
        {
            self.import_path(path);
        }
    }
    fn import_path(&mut self, path: PathBuf) {
        if let Some(error) = &self.storage_error {
            self.status = error.clone();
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
                let mut candidate = self.workspace.clone();
                candidate.presentations.extend(report.presentations.clone());
                candidate.playlists.extend(report.playlists.clone());
                candidate.media.extend(report.media.clone());
                candidate
                    .media_collections
                    .extend(report.media_collections.clone());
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
                for p in &mut report.presentations {
                    if p.source_path.is_none() && native_ids.contains(&p.id) {
                        p.source_path = Some(format!("{}#{}", path.display(), p.id));
                    }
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
                let n = report.presentations.len();
                if n > 0 {
                    self.selected_presentation = self.workspace.presentations.len();
                    self.selected_slide = 0;
                }
                // Publish imported documents only after every required source has been persisted.
                for doc in report.native_documents {
                    self.native.insert(doc.presentation().id, doc);
                }
                self.workspace.presentations.extend(report.presentations);
                self.workspace.playlists.extend(report.playlists);
                self.workspace.media.extend(report.media);
                self.workspace
                    .media_collections
                    .extend(report.media_collections);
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
                .add_filter("ProPresenter", &["pro", "proTheme"])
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
            .add_filter("Presentation Studio", &["presenter"])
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
                self.workspace = workspace;
                self.selected_presentation = 0;
                self.selected_slide = 0;
                self.selected_object = None;
                self.reflow_draft = None;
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
            return native.export(p).map_err(|e| e.to_string());
        }
        if let Some(store) = &self.store
            && let Some(bytes) = store.load_native(&p.id).map_err(|e| e.to_string())?
        {
            return presenter_compat::ProDocument::parse(&bytes)
                .map_err(|e| e.to_string())?
                .export(p)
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
        if let Some(error) = &self.storage_error {
            self.status = error.clone();
            return;
        }
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Media",
                &[
                    "mp4", "mov", "mkv", "webm", "mp3", "wav", "flac", "png", "jpg", "jpeg",
                    "webp", "gif",
                ],
            )
            .pick_files()
        {
            self.checkpoint();
            for p in paths {
                let extension = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let kind = match extension.as_str() {
                    "png" | "jpg" | "jpeg" | "webp" | "gif" => MediaKind::Image,
                    "mp3" | "wav" | "flac" => MediaKind::Audio,
                    _ => MediaKind::Video,
                };
                let path = match self.manage_asset(&p) {
                    Ok(path) => path,
                    Err(error) => {
                        self.status = error;
                        continue;
                    }
                };
                self.workspace.media.push(MediaAsset {
                    id: new_id(),
                    name: p.file_name().unwrap_or_default().to_string_lossy().into(),
                    path: path.to_string_lossy().into(),
                    kind,
                    looping: true,
                    muted: true,
                });
            }
        }
    }
    fn manage_asset(&self, path: &std::path::Path) -> Result<PathBuf, String> {
        if let Some(error) = &self.storage_error {
            return Err(error.clone());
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
        self.checkpoint();
        if let Some(o) = self.workspace.outputs.iter_mut().find(|o| o.role == role) {
            o.enabled = !o.enabled;
            self.features
                .pending_outputs
                .insert(o.id.clone(), o.enabled);
            if o.enabled && matches!(o.target, OutputTarget::Placeholder) {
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
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        self.handle_application_shortcuts(ctx);
    }
}
impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.discard_close {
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
        self.frames += 1;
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
        self.handle_shortcuts(&ctx);
        let connection = self.client.snapshot();
        if connection.connected && !self.show_screens {
            self.reconcile_output_switches(&connection.state);
        }
        if connection.connected && self.features.profile_pending {
            self.features.profile_pending = false;
            if let Err(error) = self.apply_profile() {
                self.status = error;
            }
        }
        if self.should_sync_workspace(connection.connected) {
            self.client.workspace(&self.workspace);
            // A new show has no output configuration yet. Initialize it once;
            // a recovered show keeps its independently confirmed live outputs.
            if connection.state.revision == 0 && connection.state.outputs.is_empty() {
                self.client.command(Command::SetOutputs {
                    outputs: self.workspace.outputs.clone(),
                });
            }
            self.workspace_synced = true;
        } else if !connection.connected || self.storage_error.is_some() {
            self.workspace_synced = false;
        }
        if let Some(result) = self.bible_import.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.bible_import = None;
            self.bible_results.clear();
            match result {
                Ok(translation) => {
                    self.bible_translation = translation.id;
                    self.status = format!("{}: {}", translation.name, translation.verse_count);
                }
                Err(error) => self.status = error,
            }
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .collect::<Vec<_>>()
        });
        if !self.handle_bin_file_drop(&ctx) {
            for path in dropped {
                self.import_path(path);
            }
        }
        self.top(root);
        if self.mode != Mode::Edit {
            self.preview_panel(root);
            self.bottom(root);
            self.sidebar(root);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(30, 30, 30))
                    .inner_margin(if self.mode == Mode::Show { 0 } else { 8 }),
            )
            .show(root, |ui| {
                if self.mode == Mode::Show {
                    self.slide_grid(ui);
                } else if self.mode == Mode::Edit {
                    self.editor(ui);
                } else {
                    self.reflow(ui);
                }
            });
        self.dialogs(&ctx);
        self.bible_dialog(&ctx);
        self.automation_dialog(&ctx);
        self.feature_dialogs(&ctx);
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
        if !self.screenshot_requested
            && self.screenshot.is_some()
            && ((!self.smoke && self.frames > 60)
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
        let smoke_complete = self.smoke_phase == 2
            && self.smoke_changed_at.elapsed() > Duration::from_secs(3)
            && self.screenshot.as_ref().is_none_or(|path| path.is_file());
        if self.smoke && (smoke_complete || self.started.elapsed() > Duration::from_secs(60)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
