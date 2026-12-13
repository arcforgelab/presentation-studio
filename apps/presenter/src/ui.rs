use super::*;
use egui::{Color32, RichText, Sense, Stroke, Vec2};
#[path = "ui_document_tools.rs"]
mod document_tools;
#[path = "ui_grid.rs"]
mod grid;
#[path = "ui_icons.rs"]
mod icons;
#[path = "ui_library.rs"]
mod library;
#[path = "ui_media.rs"]
pub(crate) mod media;
#[path = "ui_playlist_sections.rs"]
mod playlist_sections;
#[path = "ui_preview.rs"]
mod preview;
#[path = "ui_settings.rs"]
pub(crate) mod settings;
#[path = "ui_test_patterns.rs"]
mod test_patterns;
#[path = "ui_text_tools.rs"]
mod text_tools;
#[path = "ui_timer_editor.rs"]
mod timer_editor;
#[path = "ui_toolbar.rs"]
mod toolbar;
use icons::Icon;
pub const BLUE: Color32 = Color32::from_rgb(0, 122, 255);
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
    Playlist(String),
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum GridMode {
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
#[derive(Clone, Copy)]
enum SlideMenuAction {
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
    pub documents: document_tools::DocumentToolsState,
    pub autosave_seconds: u64,
    pub continuous_playlist: bool,
    pub test_patterns_open: bool,
    pub application_menu_open: bool,
    pub library_outline_open: bool,
    pub library_occurrence: Option<(String, usize)>,
    pub grid_scroll_target: Option<(String, usize)>,
    pub collapsed_presentations: std::collections::HashSet<String>,
    section_editor: Option<playlist_sections::SectionDraft>,
    pub right_width: f32,
    pub media_height: f32,
    pub preview_height_fraction: f32,
    pub clear_group_layers: Vec<Layer>,
    pub go_to_end_seconds: f64,
    pub media_visible: bool,
    pub media_filter: MediaFilter,
    pub library_width: f32,
    pub about_open: bool,
    pub help_open: bool,
    pub library_scope: LibraryScope,
    pub show_control: ShowControl,
    pub grid_mode: GridMode,
    pub thumbnail_width: f32,
    pub search_open: bool,
    pub text_tools_open: bool,
    pub looks_open: bool,
    pub outline_fraction: f32,
    pub preview_output: String,
}
impl Default for UiState {
    fn default() -> Self {
        Self {
            settings: Default::default(),
            documents: Default::default(),
            autosave_seconds: 4,
            continuous_playlist: true,
            test_patterns_open: false,
            application_menu_open: false,
            library_outline_open: true,
            library_occurrence: None,
            grid_scroll_target: None,
            collapsed_presentations: Default::default(),
            section_editor: None,
            right_width: 510.0,
            media_height: 275.0,
            preview_height_fraction: 0.5,
            clear_group_layers: Layer::ALL.to_vec(),
            go_to_end_seconds: 10.,
            media_visible: true,
            media_filter: MediaFilter::All,
            library_width: 172.0,
            about_open: false,
            help_open: false,
            library_scope: LibraryScope::All,
            show_control: ShowControl::Audio,
            grid_mode: GridMode::Grid,
            thumbnail_width: 190.0,
            search_open: false,
            text_tools_open: false,
            looks_open: false,
            outline_fraction: 0.45,
            preview_output: String::new(),
        }
    }
}
pub fn configure_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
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
    style.visuals.selection.bg_fill = BLUE.gamma_multiply(0.7);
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
    if s.contains("chorus") || s.contains("припев") {
        Color32::from_rgb(164, 31, 81)
    } else if s == "group" || s == "группа" {
        Color32::from_rgb(94, 94, 94)
    } else if s.contains("preshow") || s.contains("loop") {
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
        if let Some(index) = self
            .workspace
            .media
            .iter()
            .position(|asset| asset.id == edited.id)
            && self.workspace.media[index] != edited
        {
            self.checkpoint();
            self.workspace.media[index] = edited.clone();
        }
    }
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        self.view_dialogs(ctx);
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
            egui::Window::new(self.tr("Workspace recovery","Восстановление рабочего пространства")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,Vec2::ZERO).show(ctx,|ui|{ui.set_width(520.0);ui.colored_label(Color32::from_rgb(245,168,112),&error);ui.label(self.data_dir.display().to_string());ui.label(self.tr("Existing data is preserved. Choose a separate directory to continue in a new workspace.","Существующие данные сохранены. Выберите отдельную папку для работы в новом пространстве."));if ui.button(self.tr("Create separate workspace…","Создать отдельное пространство…")).clicked()&& let Some(parent)=rfd::FileDialog::new().pick_folder(){let directory=parent.join(format!("presenter-{}",new_id()));match presenter_store::Store::open(&directory){Ok(store)=>{self.store=Some(store);self.data_dir=directory;self.storage_error=None;self.show_welcome=true;self.dirty=false;self.bible=presenter_bible::BibleLibrary::open(&self.data_dir.join("bibles")).ok();if let Ok(listener)=std::net::TcpListener::bind("127.0.0.1:0"){self.port=listener.local_addr().map(|a|a.port()).unwrap_or(18281);drop(listener);}self.status=client::ensure_runtime(self.port,&self.data_dir).err().unwrap_or_default();self.client=client::RuntimeClient::start(self.port,client::instance_id(&self.data_dir),ctx.clone());self.workspace_synced=false;},Err(e)=>self.status=e.to_string()}}});
        }
        if self.show_welcome {
            egui::Window::new(self.tr("Welcome","Добро пожаловать")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,Vec2::ZERO).show(ctx,|ui|{ui.set_width(460.0);ui.heading("Presentation Studio");ui.label(self.tr("A local presentation workspace for live events.","Локальное рабочее пространство для живых мероприятий."));ui.add_space(10.0);ui.horizontal(|ui|{ui.selectable_value(&mut self.workspace.language,"ru".into(),"Русский");ui.selectable_value(&mut self.workspace.language,"en".into(),"English");});ui.separator();ui.label(self.tr("Outputs start as placeholders. Enable and configure them when ready.","Экраны создаются как виртуальные. Включите и настройте вывод, когда будете готовы."));if ui.button(self.tr("Create empty workspace","Создать пустое пространство")).clicked(){self.show_welcome=false;self.add_presentation();self.save();}
if ui.button(self.tr("Load offline sample content","Загрузить автономный пример")).clicked(){let language=self.workspace.language.clone();self.workspace=Workspace::demo();self.workspace.language=language;self.selected_presentation=1;self.show_welcome=false;self.save();}
if ui.button(self.tr("Import presentation…","Импортировать презентацию…")).clicked(){self.show_welcome=false;self.import();}});
        }
        self.settings_dialog(ctx);
        self.screens_dialog(ctx);
        self.document_tools_dialogs(ctx);
        self.test_patterns_dialog(ctx);
    }
    fn view_dialogs(&mut self, ctx: &egui::Context) {
        if self.ui_state.about_open {
            let mut open = true;
            egui::Window::new(self.tr("About Presentation Studio","О Presentation Studio")).open(&mut open).resizable(false).default_width(430.0).show(ctx,|ui|{
                ui.heading("Presentation Studio");ui.label(format!("{} · {}",env!("CARGO_PKG_VERSION"),self.tr("Development build","Версия для разработки")));ui.add_space(8.0);
                ui.label(self.tr("Desktop presentations for live events. Offline workspace with an independent Audience and Stage show process.","Презентации для живых мероприятий. Автономное рабочее пространство с независимым выводом для аудитории и сцены."));
                ui.separator();ui.small(self.tr("Built with Rust, egui, wgpu, Parley and GStreamer.","Создано на Rust, egui, wgpu, Parley и GStreamer."));ui.small(self.tr("UI font: Roboto, Apache 2.0. Icons: Phosphor, MIT. Distribution license notices accompany the application.","Шрифт интерфейса: Roboto, Apache 2.0. Иконки: Phosphor, MIT. Условия лицензий входят в поставку приложения."));
                ui.separator();ui.label(self.tr("Compatibility and visual correspondence are being tested; this build is not certified as a complete ProPresenter replacement.","Совместимость и визуальное соответствие проверяются; эта сборка пока не прошла приёмку как полная замена ProPresenter."));
            });
            self.ui_state.about_open = open;
        }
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

        if self.ui_state.looks_open {
            let mut open = true;
            let mut outputs = self.workspace.outputs.clone();
            let mut changed = false;
            let state = self.client.snapshot().state;
            egui::Window::new(self.tr("Audience Looks", "Audience Looks"))
                .open(&mut open)
                .default_width(650.0)
                .show(ctx, |ui| {
                    ui.heading(self.tr("Default", "Основной"));
                    ui.label(self.tr(
                        "Choose the layers shown on each Audience screen.",
                        "Выберите слои для каждого экрана аудитории.",
                    ));
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        egui::Grid::new("looks_output_matrix")
                            .striped(true)
                            .min_col_width(100.0)
                            .spacing([14.0, 10.0])
                            .show(ui, |ui| {
                                ui.label("");
                                for output in
                                    outputs.iter().filter(|o| o.role == ScreenRole::Audience)
                                {
                                    ui.strong(&output.name);
                                }
                                ui.end_row();
                                for layer in Layer::ALL.into_iter().rev() {
                                    ui.label(layer_name(layer, self.workspace.language == "ru"));
                                    for output in outputs
                                        .iter_mut()
                                        .filter(|o| o.role == ScreenRole::Audience)
                                    {
                                        changed |= ui
                                            .checkbox(
                                                output.layers.entry(layer).or_insert(true),
                                                "",
                                            )
                                            .changed();
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                    ui.separator();
                    egui::CollapsingHeader::new(
                        self.tr("Global layer visibility", "Общая видимость слоёв"),
                    )
                    .show(ui, |ui| {
                        for layer in Layer::ALL.into_iter().rev() {
                            let mut value = state.layers.get(&layer).copied().unwrap_or(true);
                            if ui
                                .checkbox(
                                    &mut value,
                                    layer_name(layer, self.workspace.language == "ru"),
                                )
                                .changed()
                            {
                                self.client.command(Command::SetLayer {
                                    layer,
                                    visible: value,
                                });
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(self.tr("Configure screens…", "Настроить экраны…"))
                            .clicked()
                        {
                            self.show_screens = true;
                        }
                        if ui.button(self.tr("Apply", "Применить")).clicked() {
                            self.client.command(Command::SetOutputs {
                                outputs: outputs.clone(),
                            });
                            self.workspace.outputs = outputs.clone();
                            self.mark_changed();
                        }
                    });
                });
            if changed {
                self.workspace.outputs = outputs;
                self.client.command(Command::SetOutputs {
                    outputs: self.workspace.outputs.clone(),
                });
                self.mark_changed();
            }
            self.ui_state.looks_open = open;
        }
        if self.ui_state.search_open {
            let mut open = true;
            let mut select = None;
            let mut take = None;
            egui::Window::new(self.tr("Search Library", "Поиск в библиотеке"))
                .open(&mut open)
                .default_size([560.0, 420.0])
                .show(ctx, |ui| {
                    let hint = self.tr(
                        "Search presentations and lyrics…",
                        "Поиск презентаций и текстов…",
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                    ui.separator();
                    let query = self.search.to_lowercase();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (pi, p) in self.workspace.presentations.iter().enumerate() {
                            let title_match = p.name.to_lowercase().contains(&query);
                            for (si, s) in p.slides.iter().enumerate().filter(|(_, s)| {
                                title_match || s.plain_text().to_lowercase().contains(&query)
                            }) {
                                let response = ui.selectable_label(
                                    self.selected_presentation == pi && self.selected_slide == si,
                                    format!(
                                        "{} / {} — {}",
                                        p.name,
                                        s.name,
                                        s.plain_text().replace('\n', " ")
                                    ),
                                );
                                if response.clicked() {
                                    select = Some((pi, si));
                                }
                                if response.double_clicked() {
                                    take = Some((pi, si));
                                }
                            }
                        }
                    });
                    ui.small(self.tr(
                        "Double-click a result to take it live.",
                        "Дважды нажмите на результат для показа.",
                    ));
                });
            if let Some((pi, si)) = select {
                self.selected_presentation = pi;
                self.selected_slide = si;
                self.selected_object = None;
                self.ui_state.library_scope = LibraryScope::All;
            }
            if let Some((pi, si)) = take {
                self.selected_presentation = pi;
                self.take(si);
            }
            self.ui_state.search_open = open;
        }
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
    let step = 12.0;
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
