use super::*;
use egui::{Color32, RichText, Sense, Stroke, Vec2};
#[path = "ui_about.rs"]
mod about;
#[path = "ui_activity.rs"]
pub(crate) mod activity;
#[path = "ui_bible.rs"]
pub(crate) mod bible;
#[path = "ui_capture.rs"]
pub(crate) mod capture;
#[path = "ui_clear_groups.rs"]
pub(crate) mod clear_groups;
#[path = "control_bin.rs"]
mod control_bin;
#[path = "ui_creation.rs"]
mod creation;
#[path = "ui_cues.rs"]
pub(crate) mod cues;
#[path = "message_panel.rs"]
mod message_panel;
use cues::cue_badges;
#[path = "desktop_timers.rs"]
mod desktop_timers;
#[path = "ui_document_tools.rs"]
mod document_tools;
#[path = "ui_grid.rs"]
pub(crate) mod grid;
#[path = "ui_icons.rs"]
mod icons;
#[path = "ui_import.rs"]
pub(crate) mod import;
#[path = "ui_library.rs"]
mod library;
#[path = "ui_library_menus.rs"]
mod library_menus;
#[path = "ui_looks.rs"]
mod looks;
#[path = "ui_media.rs"]
pub(crate) mod media;
#[path = "ui_playlist_sections.rs"]
mod playlist_sections;
#[path = "ui_preview.rs"]
mod preview;
#[path = "ui_print.rs"]
mod print;
#[path = "ui_reflow.rs"]
mod reflow;
#[path = "ui_settings.rs"]
pub(crate) mod settings;
#[path = "show_panel.rs"]
mod show_panel;
#[path = "ui_slide_export.rs"]
mod slide_export;
#[path = "ui_slide_selection.rs"]
pub(crate) mod slide_selection;
#[path = "ui_test_patterns.rs"]
mod test_patterns;
#[path = "ui_text_palette.rs"]
pub(crate) mod text_palette;
#[path = "ui_text_tools.rs"]
mod text_tools;
#[path = "ui_themes.rs"]
pub(crate) mod themes;
#[path = "ui_timer_editor.rs"]
pub(crate) mod timer_editor;
#[path = "ui_toolbar.rs"]
pub(crate) mod toolbar;
#[path = "ui_views.rs"]
pub(crate) mod views;
#[path = "ui_windows.rs"]
mod windows;
pub(crate) use icons::Icon;
pub const BLUE: Color32 = Color32::from_rgb(53, 119, 235);
const LINE: Color32 = Color32::from_rgb(74, 74, 74);
const MUTED: Color32 = Color32::from_rgb(160, 160, 160);
const GREEN: Color32 = Color32::from_rgb(97, 186, 70);
const ORANGE: Color32 = Color32::from_rgb(247, 130, 28);
const HEADER: Color32 = Color32::from_rgb(66, 66, 66);
const DETAIL: Color32 = Color32::from_rgb(47, 47, 47);
#[derive(Clone, PartialEq)]
pub(crate) enum LibraryScope {
    All,
    Category(String),
    Library(String),
    Playlist(String),
}
#[derive(Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) enum GridMode {
    #[default]
    Grid,
    Table,
    Easy,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ShowControl {
    Audio,
    Stage,
    Timers,
    Messages,
    Props,
    Macros,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum MediaFilter {
    All,
    Images,
    Videos,
    Audio,
}
#[derive(Clone)]
enum SlideMenuAction {
    Desktop(cues::CueAction),
    Take,
    Edit,
    Duplicate,
    MoveUp,
    MoveDown,
    Delete,
}

fn slide_context_menu(
    response: &egui::Response,
    index: usize,
    slide_count: usize,
    russian: bool,
) -> Option<SlideMenuAction> {
    let tr = |en, ru| if russian { ru } else { en };
    let mut action = None;
    response.context_menu(|ui| {
        for (value, label, enabled) in [
            (SlideMenuAction::Take, tr("Take live", "Показать"), true),
            (
                SlideMenuAction::Edit,
                tr("Edit slide", "Редактировать слайд"),
                true,
            ),
            (
                SlideMenuAction::Duplicate,
                tr("Duplicate slide", "Дублировать слайд"),
                true,
            ),
            (
                SlideMenuAction::MoveUp,
                tr("Move up", "Переместить выше"),
                index > 0,
            ),
            (
                SlideMenuAction::MoveDown,
                tr("Move down", "Переместить ниже"),
                index + 1 < slide_count,
            ),
            (
                SlideMenuAction::Delete,
                tr("Delete slide", "Удалить слайд"),
                slide_count > 1,
            ),
        ] {
            if matches!(value, SlideMenuAction::Duplicate | SlideMenuAction::Delete) {
                ui.separator();
            }
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                action = Some(value);
                ui.close();
            }
        }
    });
    action
}
impl MediaFilter {
    pub(crate) fn accepts(self, kind: &MediaKind) -> bool {
        match self {
            Self::All => true,
            Self::Images => kind == &MediaKind::Image,
            Self::Videos => kind == &MediaKind::Video,
            Self::Audio => kind == &MediaKind::Audio,
        }
    }
}
pub(crate) struct UiState {
    pub settings: settings::SettingsUiState,
    timers: desktop_timers::Panel,
    pub(crate) macro_bin: control_bin::Bin,
    props_bin: control_bin::Bin,
    message_bin: control_bin::Bin,
    pub list_templates: Vec<Playlist>,
    pub edit_templates: bool,
    pub copied_document: Option<String>,
    pub bible_view: bible::BibleView,
    pub advance: Option<cues::Advance>,
    pub cue_dialog: Option<cues::CueDialog>,
    reflow: reflow::ReflowState,
    pub gallery: themes::Gallery,
    status_panel: Option<toolbar::popovers::StatusPanel>,
    pub status_workspaces: Vec<presenter_store::LocalWorkspace>,
    pub activity: activity::Activity,
    pub documents: document_tools::DocumentToolsState,
    pub autosave_seconds: u64,
    pub continuous_playlist: bool,
    pub test_patterns_open: bool,
    pub(crate) activate_tool: Option<&'static str>,
    pub application_menu_open: bool,
    pub menu_pinned: bool,
    pub desktop_layout: bool,
    pub escape_from_field: bool,
    pub escape_held: bool,
    pub check_update: bool,
    pub library_outline_open: bool,
    pub library_occurrence: Option<(String, usize)>,
    pub live_occurrence: Option<(String, usize, String, usize)>,
    pub live_announcement_occurrence: Option<(String, usize, String, usize)>,
    pub grid_scroll_target: Option<(String, usize)>,
    pub grid_reveal_slide: Option<String>,
    pub collapsed_presentations: std::collections::HashSet<String>,
    section_editor: Option<playlist_sections::SectionDraft>,
    pub right_width: f32,
    pub media_height: f32,
    pub preview_height_fraction: f32,
    pub clear_groups: Vec<clear_groups::ClearPreset>,
    pub clear_index: usize,
    pub views: views::ViewState,
    pub capture: capture::CaptureUi,
    pub clear_group_layers: Vec<Layer>,
    pub clear_group_audio: bool,
    pub transport: presenter_media::transport::Channel,
    pub transport_focus: Option<String>,
    pub go_to_end_seconds: f64,
    pub media_visible: bool,
    pub media_filter: MediaFilter,
    pub library_width: f32,
    pub about_open: bool,
    pub help_open: bool,
    pub library_scope: LibraryScope,
    imports: import::PendingImports,
    pub new_document: Option<creation::NewDocument>,
    pub rename_source: Option<creation::Rename>,
    pub clipboard_import: Option<String>,
    pub search_provider: usize,
    pub search_playlist: Option<String>,
    pub show_control: ShowControl,
    pub export_images: slide_export::SlideExport,
    pub grid_mode: GridMode,
    pub grid_options: grid::GridViewOptions,
    pub slide_selection: slide_selection::SlideSelection,
    pub thumbnail_width: f32,
    pub search_open: bool,
    pub search_query: String,
    pub search_focus: bool,
    pub search_index: usize,
    pub reset_panels: bool,
    pub text_tools_open: bool,
    pub looks_open: bool,
    pub look_editor: Option<looks::LookDraft>,
    pub outline_fraction: f32,
    pub preview_output: String,
}
impl Default for UiState {
    fn default() -> Self {
        Self {
            settings: Default::default(),
            list_templates: vec![],
            edit_templates: false,
            copied_document: None,
            bible_view: Default::default(),
            advance: None,
            cue_dialog: None,
            reflow: Default::default(),
            gallery: Default::default(),
            status_panel: None,
            status_workspaces: vec![],
            activity: Default::default(),
            documents: Default::default(),
            autosave_seconds: 4,
            continuous_playlist: true,
            test_patterns_open: false,
            activate_tool: None,
            application_menu_open: false,
            menu_pinned: false,
            desktop_layout: false,
            escape_from_field: false,
            escape_held: false,
            check_update: false,
            library_outline_open: true,
            library_occurrence: None,
            live_occurrence: None,
            live_announcement_occurrence: None,
            grid_scroll_target: None,
            grid_reveal_slide: None,
            collapsed_presentations: Default::default(),
            section_editor: None,
            right_width: 510.0,
            media_height: 275.0,
            preview_height_fraction: 0.5,
            clear_groups: vec![Default::default()],
            clear_index: 0,
            views: Default::default(),
            capture: Default::default(),
            clear_group_layers: clear_groups::ClearPreset::default().layers,
            clear_group_audio: true,
            transport: Default::default(),
            transport_focus: None,
            go_to_end_seconds: 10.,
            media_visible: true,
            media_filter: MediaFilter::All,
            library_width: 172.0,
            about_open: false,
            help_open: false,
            library_scope: LibraryScope::All,
            imports: Default::default(),
            new_document: None,
            rename_source: None,
            clipboard_import: None,
            search_provider: 0,
            search_playlist: None,
            show_control: ShowControl::Audio,
            timers: Default::default(),
            macro_bin: Default::default(),
            props_bin: Default::default(),
            message_bin: Default::default(),
            export_images: Default::default(),
            grid_mode: GridMode::Grid,
            grid_options: Default::default(),
            slide_selection: Default::default(),
            thumbnail_width: 190.0,
            search_open: false,
            search_query: String::new(),
            search_focus: false,
            search_index: 0,
            reset_panels: false,
            text_tools_open: false,
            looks_open: false,
            look_editor: None,
            outline_fraction: 0.45,
            preview_output: String::new(),
        }
    }
}
pub fn configure_style(ctx: &egui::Context) {
    // The operator's dark surfaces use fixed colours. A light desktop theme
    // must not change the foreground to black after the first native frame.
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut fonts = egui::FontDefinitions::default();
    crate::brand::install(&mut fonts);
    fonts.font_data.insert(
        "studio-ui".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Roboto-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "studio-ui-bold".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Roboto-Bold.ttf"
        ))),
    );
    fonts.families.insert(
        egui::FontFamily::Name("studio-ui-bold".into()),
        vec!["studio-ui-bold".into(), "studio-fallback".into()],
    );
    fonts.font_data.insert(
        "studio-fallback".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../crates/presenter-render/assets/DejaVuSans.ttf"
        ))),
    );
    fonts.font_data.insert(
        "studio-icons".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/icons/Phosphor.ttf"
        ))),
    );
    let family = fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap();
    family.insert(0, "studio-ui".into());
    family.push("studio-fallback".into());
    fonts.families.insert(
        egui::FontFamily::Name("studio-icons".into()),
        vec!["studio-icons".into(), "studio-fallback".into()],
    );
    ctx.set_fonts(fonts);
    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = Color32::from_rgb(30, 30, 30);
    style.visuals.window_fill = HEADER;
    style.visuals.faint_bg_color = DETAIL;
    style.visuals.extreme_bg_color = Color32::from_rgb(27, 27, 27);
    style.visuals.selection.bg_fill = Color32::from_rgb(37, 86, 190);
    style.visuals.handle_shape = egui::style::HandleShape::Circle;
    style.visuals.window_corner_radius = egui::CornerRadius::same(8);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(6);
    style.visuals.window_stroke = Stroke::new(1., Color32::from_gray(89));
    style.visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 1,
        color: Color32::from_black_alpha(110),
    };
    style.visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 1,
        color: Color32::from_black_alpha(120),
    };
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(4);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(4);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(4);
    style.spacing.menu_margin = egui::Margin::same(5);
    style.spacing.window_margin = egui::Margin::same(10);
    style.visuals.selection.stroke = Stroke::new(1.0, BLUE);
    style.visuals.override_text_color = Some(Color32::from_rgb(220, 220, 220));
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(80, 80, 80);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(100, 100, 100);
    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(110, 110, 110);
    style.spacing.item_spacing = Vec2::new(5.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 3.0);
    style.spacing.interact_size = Vec2::new(24.0, 23.0);
    for textstyle in [egui::TextStyle::Body, egui::TextStyle::Button] {
        style
            .text_styles
            .insert(textstyle, egui::FontId::proportional(13.0));
    }
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(11.0));
    ctx.set_global_style(style);
}
fn section_header(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(egui::Label::new(
        RichText::new(label).strong().size(11.0).color(MUTED),
    ))
}
fn group_color(group: &str) -> Color32 {
    let s = group.to_lowercase();
    if s.is_empty() {
        Color32::BLACK
    } else if s.contains("chorus") || s.contains("припев") {
        Color32::from_rgb(164, 31, 81)
    } else if s == "group" || s == "группа" {
        Color32::from_rgb(94, 94, 94)
    } else if s.contains("preshow") || s.contains("loop") || s.contains("до начала") {
        Color32::from_rgb(81, 14, 131)
    } else if s.contains("bridge") || s.contains("бридж") {
        Color32::from_rgb(100, 56, 157)
    } else if s.contains("ending") || s.contains("конец") {
        Color32::from_rgb(161, 120, 54)
    } else {
        Color32::from_rgb(49, 111, 179)
    }
}

impl App {
    fn update_media_options(&mut self, edited: MediaAsset) {
        self.apply_media_edit(edited, true);
    }
    fn apply_media_edit(&mut self, edited: MediaAsset, checkpoint: bool) {
        if let Some(index) = self
            .workspace
            .media
            .iter()
            .position(|asset| asset.id == edited.id)
            && self.workspace.media[index] != edited
        {
            if checkpoint {
                self.checkpoint();
            } else {
                self.dirty = true;
            }
            let old = std::mem::replace(&mut self.workspace.media[index], edited.clone());
            for presentation in &mut self.workspace.presentations {
                for media in presentation
                    .slides
                    .iter_mut()
                    .filter_map(|s| s.media.as_mut())
                    .filter(|m| m.id == edited.id)
                {
                    if media.path == old.path {
                        media.path.clone_from(&edited.path);
                    }
                    if media.name == old.name {
                        media.name.clone_from(&edited.name);
                    }
                    if media.looping == old.looping {
                        media.looping = edited.looping;
                    }
                    if media.muted == old.muted {
                        media.muted = edited.muted;
                    }
                    if media.markers == old.markers {
                        media.markers.clone_from(&edited.markers);
                    }
                    if media.presentation == old.presentation {
                        media.presentation = edited.presentation;
                    }
                }
            }
        }
    }
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        self.poll_media_commands(ctx);
        self.media_inspector_dialog(ctx);
        self.view_dialogs(ctx);
        self.template_dialog(ctx);
        self.import_destination_dialog(ctx);
        self.export_images_dialog(ctx);
        self.cue_dialog(ctx);
        self.quick_text_tools(ctx);
        self.playlist_section_dialog(ctx);
        if self.close_failed {
            egui::Window::new(self.tr("Save failed", "Ошибка сохранения"))
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(480.0);
                    ui.label(&self.status);
                    if ui
                        .button(self.tr("Try saving again", "Повторить сохранение"))
                        .clicked()
                    {
                        self.save();
                        if !self.dirty {
                            self.close_failed = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if ui
                        .button(self.tr("Close without saving", "Закрыть без сохранения"))
                        .clicked()
                    {
                        self.discard_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
        }

        if let Some(error) = self.storage_error.clone() {
            egui::Window::new(self.tr("Workspace recovery","Восстановление рабочего пространства")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,Vec2::ZERO).show(ctx,|ui|{ui.set_width(520.0);ui.colored_label(Color32::from_rgb(245,168,112),&error);ui.label(self.data_dir.display().to_string());ui.label(self.tr("Existing data is preserved. Choose a separate directory to continue in a new workspace.","Существующие данные сохранены. Выберите отдельную папку для работы в новом пространстве."));if ui.button(self.tr("Create separate workspace…","Создать отдельное пространство…")).clicked()&& let Some(parent)=rfd::FileDialog::new().pick_folder(){let directory=parent.join(format!("presenter-{}",new_id()));match presenter_store::Store::open(&directory){Ok(store)=>{self.store=Some(store);self.data_dir=directory;self.storage_error=None;self.show_welcome=true;self.dirty=false;self.bible=presenter_bible::BibleLibrary::open(&self.data_dir.join("bibles")).ok();if let Ok(listener)=std::net::TcpListener::bind("127.0.0.1:0"){self.port=listener.local_addr().map(|a|a.port()).unwrap_or(18281);drop(listener);}self.supervisor=Some(supervisor::ShowSupervisor::default()); self.status.clear();self.client=client::RuntimeClient::start(self.port,client::instance_id(&self.data_dir),ctx.clone());self.workspace_synced=false;},Err(e)=>self.status=e.to_string()}}});
        }
        if self.show_welcome {
            let mut open = true;
            let ru = self.workspace.language == "ru";
            let tr = |en, rus| if ru { rus } else { en };
            let mut close = false;
            egui::Window::new(tr("Welcome", "Добро пожаловать"))
                .id(egui::Id::new("studio-welcome"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(440.);
                    ui.horizontal(|ui| {
                        ui.heading("Ekkya Studio");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let en = ui.selectable_value(
                                &mut self.workspace.language,
                                "en".into(),
                                "English",
                            );
                            let ru = ui.selectable_value(
                                &mut self.workspace.language,
                                "ru".into(),
                                "Русский",
                            );
                            if en.changed() || ru.changed() {
                                self.mark_changed();
                            }
                        });
                    });
                    ui.add_space(8.);
                    ui.separator();
                    for (index, icon, en, rus) in [
                        (0, Icon::Plus, "New presentation", "Новая презентация"),
                        (
                            1,
                            Icon::Import,
                            "Import a presentation…",
                            "Импортировать презентацию…",
                        ),
                        (
                            2,
                            Icon::Playlist,
                            "Add sample playlist",
                            "Добавить пример плейлиста",
                        ),
                    ] {
                        let response = ui.add_sized(
                            [ui.available_width(), 34.],
                            egui::Button::new(tr(en, rus)).left_text(icon.text(18.)),
                        );
                        if response.clicked() {
                            match index {
                                0 => {
                                    self.add_presentation();
                                    self.mode = Mode::Edit;
                                    self.selected_object = Some(0);
                                    close = true;
                                }
                                1 => {
                                    let old = self.workspace.presentations.len();
                                    self.import();
                                    close = self.workspace.presentations.len() != old
                                        || !self.workspace.presentations.is_empty();
                                }
                                _ => {
                                    self.add_sample_content();
                                    close = true;
                                }
                            }
                        }
                    }
                    if !self.workspace.presentations.is_empty()
                        && ui
                            .button(tr("Return to my library", "Вернуться в библиотеку"))
                            .clicked()
                    {
                        close = true;
                    }
                });
            self.show_welcome = open && !close;
        }
        self.settings_dialog(ctx);
        self.screens_dialog(ctx);
        self.document_tools_dialogs(ctx);
        self.test_patterns_dialog(ctx);
    }
    fn view_dialogs(&mut self, ctx: &egui::Context) {
        self.about_dialog(ctx);
        if self.ui_state.help_open {
            let mut open = true;
            egui::Window::new(self.tr("Keyboard Shortcuts", "Горячие клавиши"))
                .id(egui::Id::new("keyboard-shortcuts-reference"))
                .open(&mut open)
                .default_size([680., 540.])
                .max_size(ctx.content_rect().size() - Vec2::splat(32.))
                .show(ctx, |ui| self.keyboard_shortcuts_reference(ui));
            self.ui_state.help_open = open;
        }

        self.looks_dialog(ctx);
        if self.ui_state.search_open {
            self.library_search(ctx);
        }
    }

    fn library_search(&mut self, ctx: &egui::Context) {
        if self.ui_state.desktop_layout {
            self.desktop_search(ctx);
            return;
        }
        let mut open = true;
        let mut picked = None;
        let mut take = None;
        let mut close = false;
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let keyboard = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let escape = keyboard(egui::Key::Escape);
        let enter = keyboard(egui::Key::Enter);
        let down = keyboard(egui::Key::ArrowDown);
        let up = keyboard(egui::Key::ArrowUp);
        egui::Window::new(tr("Search Library", "Поиск в библиотеке"))
            .id(egui::Id::new("studio-search-library"))
            .open(&mut open)
            .default_size([620., 440.])
            .min_size([380., 220.])
            .collapsible(false)
            .constrain_to(ctx.content_rect().shrink(8.))
            .show(ctx, |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.ui_state.search_query)
                        .hint_text(tr(
                            "Search titles, lyrics, groups and notes…",
                            "Название, текст, группа или заметки…",
                        ))
                        .desired_width(f32::INFINITY),
                );
                if self.ui_state.search_focus || down || up {
                    response.request_focus();
                    self.ui_state.search_focus = false;
                }
                if response.changed() {
                    self.ui_state.search_index = 0;
                }
                let query = self.ui_state.search_query.trim().to_lowercase();
                let words = query.split_whitespace().collect::<Vec<_>>();
                let mut results = vec![];
                for (pi, p) in self.workspace.presentations.iter().enumerate() {
                    let title = format!("{} {}", p.name, p.category).to_lowercase();
                    for (si, slide) in p.slides.iter().enumerate() {
                        let content = slide.plain_text();
                        let text = format!(
                            "{title} {} {} {} {}",
                            slide.name, slide.group, slide.notes, content
                        )
                        .to_lowercase();
                        if words.iter().all(|word| text.contains(word)) {
                            let detail = if content.trim().is_empty() {
                                slide.notes.clone()
                            } else {
                                content
                            };
                            results.push((pi, si, detail.replace(['\r', '\n'], " ")));
                        }
                    }
                }
                self.ui_state.search_index = self
                    .ui_state
                    .search_index
                    .saturating_add(usize::from(down))
                    .saturating_sub(usize::from(up))
                    .min(results.len().saturating_sub(1));
                if enter && let Some((pi, si, _)) = results.get(self.ui_state.search_index) {
                    picked = Some((*pi, *si));
                    close = true;
                }
                ui.horizontal(|ui| {
                    ui.weak(format!(
                        "{} {}",
                        results.len(),
                        tr("results", "результатов")
                    ));
                    ui.separator();
                    ui.small(tr(
                        "Enter selects · double-click takes live",
                        "Enter — выбрать · двойной щелчок — показать",
                    ));
                });
                ui.separator();
                if results.is_empty() {
                    ui.weak(tr("No matching slides", "Нет подходящих слайдов"));
                    return;
                }
                let mut scroll = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("search-results");
                if up || down || response.changed() {
                    let i = self.ui_state.search_index as f32;
                    scroll = scroll
                        .vertical_scroll_offset((i * 46. - ui.available_height() * 0.45).max(0.));
                }
                ui.spacing_mut().item_spacing.y = 0.;
                scroll.show_rows(ui, 46., results.len(), |ui, range| {
                    for i in range {
                        let (pi, si, content) = &results[i];
                        let p = &self.workspace.presentations[*pi];
                        let slide = &p.slides[*si];
                        let (rect, r) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 46.),
                            Sense::click(),
                        );
                        let focus = i == self.ui_state.search_index;
                        if r.hovered() || focus {
                            ui.painter().rect_filled(
                                rect,
                                3.,
                                if focus { BLUE } else { Color32::from_gray(80) },
                            );
                        }
                        let thumb = egui::Rect::from_min_size(
                            rect.min + Vec2::new(4., 4.),
                            Vec2::new(68., 38.),
                        );
                        checkerboard(ui, thumb);
                        paint_media_thumbnail(
                            &mut self.renderer,
                            &mut self.posters,
                            ui,
                            thumb,
                            slide,
                        );
                        let text_rect = egui::Rect::from_min_max(
                            rect.min + Vec2::new(80., 1.),
                            rect.max - Vec2::new(5., 1.),
                        );
                        let label = format!(
                            "{}   ·   {}    {}",
                            p.name,
                            si + 1,
                            if slide.name.is_empty() {
                                &slide.group
                            } else {
                                &slide.name
                            }
                        );
                        for (y, label, size, color) in [
                            (3., &label, 13., Color32::WHITE),
                            (
                                23.,
                                content,
                                12.,
                                if focus {
                                    Color32::WHITE
                                } else {
                                    Color32::from_gray(184)
                                },
                            ),
                        ] {
                            ui.painter()
                                .with_clip_rect(text_rect.intersect(ui.clip_rect()))
                                .text(
                                    text_rect.min + Vec2::new(0., y),
                                    egui::Align2::LEFT_TOP,
                                    label,
                                    egui::FontId::proportional(size),
                                    color,
                                );
                        }
                        if r.clicked() || r.double_clicked() {
                            self.ui_state.search_index = i;
                            picked = Some((*pi, *si));
                        }
                        if r.double_clicked() {
                            take = Some(*si);
                            close = true;
                        }
                    }
                });
            });
        if let Some((pi, si)) = picked {
            self.select_document(pi);
            self.selected_slide = si;
            self.search.clear();
            self.ui_state.library_scope = LibraryScope::All;
            self.ui_state
                .collapsed_presentations
                .remove(&self.workspace.presentations[pi].id);
            self.ui_state.grid_scroll_target = None;
            self.ui_state.grid_reveal_slide =
                Some(self.workspace.presentations[pi].slides[si].id.clone());
            if let Some(si) = take {
                self.take(si);
            }
        }
        self.ui_state.search_open = open && !close && !escape;
    }
}
/// An arrangement may contain the same physical slide more than once. The operator's
/// known sequence position disambiguates it; a remote slide without a known position
/// is represented by its first occurrence instead of lighting every matching cell.
fn arrangement_cursor(
    order: &[usize],
    physical_slide: usize,
    known_position: Option<usize>,
) -> Option<usize> {
    known_position
        .filter(|position| order.get(*position) == Some(&physical_slide))
        .or_else(|| order.iter().position(|index| *index == physical_slide))
}
/// Compose stills with the same relative ordering as the runtime. Media
/// outside a slide's aspect ratio belongs to the parent surface, not the cue.
pub(crate) fn paint_media_thumbnail(
    renderer: &mut Renderer,
    poster: &mut crate::thumbnails::Posters,
    ui: &mut egui::Ui,
    rect: egui::Rect,
    slide: &Slide,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let canvas = presenter_render::fit_rect(rect, slide.width, slide.height);
    if let Some(m) = slide.media.as_ref().filter(|m| !m.presentation.foreground) {
        poster.paint(ui, canvas, m, 0.);
    }
    paint_thumbnail(renderer, ui, rect, slide, &RenderOptions::default());
    if let Some(m) = slide.media.as_ref().filter(|m| m.presentation.foreground) {
        poster.paint(ui, canvas, m, 0.);
    }
}
pub(crate) fn paint_thumbnail(
    renderer: &mut Renderer,
    ui: &mut egui::Ui,
    rect: egui::Rect,
    slide: &Slide,
    options: &RenderOptions,
) -> bool {
    if !ui.is_rect_visible(rect) {
        return false;
    }
    renderer.paint_slide(ui, rect, slide, options);
    true
}
pub(crate) fn checkerboard(ui: &egui::Ui, rect: egui::Rect) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter()
        .rect_filled(rect, 0.0, Color32::from_rgb(12, 12, 12));
    let step = if rect.width() <= 350. { 8.0 } else { 12.0 };
    let visible = rect.intersect(ui.clip_rect());
    let first_row = ((visible.top() - rect.top()) / step).floor().max(0.0) as usize;
    let first_col = ((visible.left() - rect.left()) / step).floor().max(0.0) as usize;
    let rows = ((visible.bottom() - rect.top()) / step).ceil().max(0.0) as usize;
    let cols = ((visible.right() - rect.left()) / step).ceil().max(0.0) as usize;
    for y in first_row..rows {
        for x in first_col..cols {
            if (x + y) % 2 == 0 {
                let cell = egui::Rect::from_min_size(
                    rect.min + Vec2::new(x as f32 * step, y as f32 * step),
                    Vec2::splat(step),
                )
                .intersect(rect);
                ui.painter()
                    .rect_filled(cell, 0.0, Color32::from_rgb(33, 33, 33));
            }
        }
    }
}
pub(crate) fn layer_name(layer: Layer, russian: bool) -> &'static str {
    match (layer, russian) {
        (Layer::ScreenColor, false) => "Screen Color",
        (Layer::ScreenColor, true) => "Цвет экрана",
        (Layer::VideoInput, false) => "Video Input",
        (Layer::VideoInput, true) => "Видеовход",
        (Layer::Media, false) => "Media",
        (Layer::Media, true) => "Медиа",
        (Layer::Slide, false) => "Slide",
        (Layer::Slide, true) => "Слайд",
        (Layer::Announcements, false) => "Announcements",
        (Layer::Announcements, true) => "Объявления",
        (Layer::Props, false) => "Props",
        (Layer::Props, true) => "Объекты",
        (Layer::Messages, false) => "Messages",
        (Layer::Messages, true) => "Титры",
        (Layer::Mask, false) => "Mask",
        (Layer::Mask, true) => "Маска",
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 688.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            app.top(ui);
            app.preview_panel(ui);
            app.bottom(ui);
            app.sidebar(ui);
            egui::CentralPanel::default().show(ui, |ui| app.slide_grid(ui));
        });
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
    }
    #[test]
    fn operator_minimum_size_renders_all_grid_and_show_control_views() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().to_owned(), 0, true, None, false, false);
        for mode in [GridMode::Grid, GridMode::Table, GridMode::Easy] {
            app.ui_state.grid_mode = mode;
            for tab in [
                ShowControl::Audio,
                ShowControl::Stage,
                ShowControl::Timers,
                ShowControl::Messages,
                ShowControl::Props,
                ShowControl::Macros,
            ] {
                app.ui_state.show_control = tab;
                frame(&mut app, &ctx, vec![]);
            }
        }
        app.ui_state.media_visible = false;
        if let Some(playlist) = app.workspace.playlists.first() {
            app.ui_state.library_scope = LibraryScope::Playlist(playlist.id.clone());
        }
        frame(&mut app, &ctx, vec![]);
    }
    #[test]
    fn light_system_theme_does_not_make_the_operator_menu_unreadable() {
        let ctx = egui::Context::default();
        configure_style(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark, egui::Theme::Light] {
            let mut report = ctx.run_ui(
                egui::RawInput {
                    system_theme: Some(theme),
                    ..Default::default()
                },
                |ui| {
                    assert_eq!(ui.ctx().theme(), egui::Theme::Dark);
                    assert!(ui.visuals().dark_mode);
                    assert_eq!(ui.visuals().text_color(), Color32::from_gray(220));
                },
            );
            report.textures_delta.clear();
        }
    }
    #[test]
    fn repeated_arrangement_uses_one_known_cursor_or_first_remote_occurrence() {
        let order = [0, 1, 0];
        let local = arrangement_cursor(&order, 0, Some(2));
        assert_eq!(local, Some(2));
        assert_eq!(
            (0..order.len())
                .filter(|position| local == Some(*position))
                .count(),
            1
        );
        assert_eq!(arrangement_cursor(&order, 0, None), Some(0));
        assert_eq!(arrangement_cursor(&order, 0, Some(1)), Some(0));
        assert_eq!(arrangement_cursor(&order, 0, Some(99)), Some(0));
        assert_eq!(arrangement_cursor(&order, 9, Some(2)), None);
    }
    #[test]
    fn offscreen_thumbnail_does_not_read_an_image_until_visible() {
        let context = egui::Context::default();
        let mut renderer = Renderer::default();
        let mut slide = Slide::text("Image", "", "");
        slide.objects[0].content = ObjectContent::Image {
            path: "/nonexistent/presentation-studio-offscreen-thumbnail.png".into(),
            opacity: 1.0,
        };
        for (x, expected_paint) in [(900.0, false), (8.0, true)] {
            let mut painted = false;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::splat(160.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    painted = paint_thumbnail(
                        &mut renderer,
                        ui,
                        egui::Rect::from_min_size(egui::pos2(x, 8.0), Vec2::new(100.0, 56.0)),
                        &slide,
                        &RenderOptions::default(),
                    );
                },
            );
            output.textures_delta.clear();
            assert_eq!(painted, expected_paint);
            assert_eq!(
                renderer.take_errors().is_empty(),
                !expected_paint,
                "An offscreen card must not decode its image; a visible missing image must still report its failure"
            );
        }
    }
    #[test]
    fn media_loop_and_mute_edits_are_undoable_without_altering_other_assets() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().to_owned(), 0, true, None, false, false);
        let video = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: "Background".into(),
            path: "background.mp4".into(),
            kind: MediaKind::Video,
            looping: false,
            muted: false,
        };
        let other = MediaAsset {
            id: new_id(),
            name: "Other".into(),
            ..video.clone()
        };
        app.workspace.media = vec![video.clone(), other.clone()];
        let edited = MediaAsset {
            looping: true,
            muted: true,
            ..video.clone()
        };
        let undo_count = app.undo.len();
        app.update_media_options(edited.clone());
        assert_eq!(app.workspace.media, [edited.clone(), other.clone()]);
        assert_eq!(app.undo.len(), undo_count + 1);
        app.update_media_options(edited);
        assert_eq!(
            app.undo.len(),
            undo_count + 1,
            "A redraw must not add a history checkpoint"
        );
        app.undo();
        assert_eq!(app.workspace.media, [video, other]);
    }
    #[test]
    fn toolbar_search_toggles_from_pointer_events() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().to_owned(), 0, true, None, false, false);
        frame(&mut app, &ctx, vec![]);
        let position = egui::pos2(32.0, 14.0);
        for expected_open in [true, false] {
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(
                app.ui_state.search_open, expected_open,
                "Search toolbar response must toggle exactly once for each click"
            );
        }
    }
}
