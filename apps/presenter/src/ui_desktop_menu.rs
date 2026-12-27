//! Desktop menu sections matching the supplied 22.1 reference. The compact
//! toolbar and command palette retain the extra Studio document commands.
use super::*;
use std::path::Path;

pub(super) fn menu_bar() -> Vec<Item> {
    let mut bar = menus();
    bar.splice(1..=7, sections());
    bar
}
pub(super) fn sections() -> Vec<Item> {
    use Action::*;
    let remote = |en, ru| {
        unavailable(
            en,
            ru,
            "Requires the provider connector",
            "Нужен модуль подключения к сервису",
        )
    };
    vec![
        submenu(
            "File",
            "Файл",
            vec![
                shortcut(
                    "New Presentation",
                    "Создать презентацию",
                    "Ctrl+N",
                    NewPresentation,
                ),
                item("New Playlist", "Создать плейлист", NewPlaylist),
                item("New Library", "Создать библиотеку", NewLibrary),
                submenu(
                    "Import",
                    "Импорт",
                    vec![
                        shortcut("File…", "Файл…", "Ctrl+Shift+I", ImportFile),
                        item("Library…", "Библиотека…", ImportWorkspace),
                        item("Media…", "Мультимедиа…", ImportMedia),
                        item(
                            "Text from Clipboard…",
                            "Текст из буфера обмена…",
                            ImportClipboard,
                        ),
                        separator(),
                        remote("MultiTracks…", "MultiTracks…"),
                        remote("SongSelect by CCLI…", "SongSelect от CCLI…"),
                        separator(),
                        item(
                            "PowerPoint as Presentation…",
                            "PowerPoint в качестве презентации…",
                            ImportPpt,
                        ),
                        item(
                            "PowerPoint as Images…",
                            "PowerPoint как изображения…",
                            ImportPptImages,
                        ),
                    ],
                ),
                submenu(
                    "Export",
                    "Экспорт",
                    vec![
                        item("Presentation…", "Презентация…", ExportPresentation),
                        item("Presentation Bundle…", "Пакет презентации…", ExportBundle),
                        item("Text…", "Текст…", ExportText),
                        item("Slide Images…", "Изображения со слайдов…", ExportSlides),
                        separator(),
                        item("Playlist…", "Плейлист…", ExportPlaylist),
                        item("Themes…", "Темы…", ExportThemes),
                        separator(),
                        item(
                            "Legacy Workspace…",
                            "Устаревшая рабочая среда…",
                            ExportLegacy,
                        ),
                        remote("Send to display…", "На внешний дисплей…"),
                    ],
                ),
                separator(),
                shortcut("Print…", "Печать…", "Ctrl+P", Print),
            ],
        ),
        submenu(
            "Edit",
            "Правка",
            vec![
                shortcut("Undo", "Отменить действие", "Ctrl+Z", Undo),
                shortcut("Redo", "Повторить действие", "Ctrl+Y", Redo),
                separator(),
                shortcut("Cut", "Вырезать", "Ctrl+X", Cut),
                submenu(
                    "Copy",
                    "Копировать",
                    vec![
                        shortcut("Copy", "Копировать", "Ctrl+C", Copy),
                        shortcut(
                            "Copy Text Style",
                            "Копировать стиль текста",
                            "Alt+Shift+C",
                            CopyStyle,
                        ),
                    ],
                ),
                submenu(
                    "Paste",
                    "Вставить",
                    vec![
                        shortcut("Paste", "Вставить", "Ctrl+V", Paste),
                        shortcut(
                            "Paste and Match Style",
                            "Вставить с соответствием стиля",
                            "Alt+V",
                            MatchStyle,
                        ),
                        shortcut(
                            "Paste Text Style",
                            "Вставить стиль текста",
                            "Alt+Shift+V",
                            PasteStyle,
                        ),
                    ],
                ),
                shortcut("Duplicate", "Дублировать", "Ctrl+D", Duplicate),
                shortcut("Delete", "Удалить", "Delete", Delete),
                shortcut("Select All", "Выделить всё", "Ctrl+A", SelectAll),
                shortcut("Deselect", "Снять выделение", "Ctrl+Shift+D", Deselect),
                separator(),
                shortcut("Find", "Поиск", "Ctrl+F", Find),
                separator(),
                shortcut(
                    "Key Mappings…",
                    "Назначения клавиш…",
                    "Alt+K",
                    KeyboardMappings,
                ),
            ],
        ),
        submenu(
            "Presentation",
            "Презентация",
            vec![
                shortcut("New Slide", "Создать слайд", "Ctrl+Shift+N", NewSlide),
                separator(),
                shortcut("Next Slide", "Следующий слайд", "Right", Next),
                shortcut("Previous Slide", "Предыдущий слайд", "Left", Previous),
                shortcut(
                    "Next Background",
                    "Следующий фон",
                    "Alt+Right",
                    NextBackground,
                ),
                shortcut(
                    "Previous Background",
                    "Предыдущий фон",
                    "Alt+Left",
                    PreviousBackground,
                ),
                separator(),
                submenu(
                    "Clear Groups",
                    "Очистить группы",
                    vec![
                        shortcut("Clear All", "Clear All", "F1", ClearGroup),
                        separator(),
                        item(
                            "Configure Clear Groups…",
                            "Настроить очистку групп…",
                            ClearGroupSettings,
                        ),
                    ],
                ),
                shortcut("Clear Slide", "Убрать слайд", "F2", Clear(Layer::Slide)),
                shortcut(
                    "Clear Media",
                    "Убрать мультимедиа",
                    "F3",
                    Clear(Layer::Media),
                ),
                shortcut(
                    "Clear Overlays",
                    "Убрать оверлей",
                    "F4",
                    Clear(Layer::Props),
                ),
                shortcut("Clear Audio", "Убрать аудио", "F5", ClearAudio),
                shortcut(
                    "Clear Messages",
                    "Убрать сообщения",
                    "F6",
                    Clear(Layer::Messages),
                ),
                shortcut(
                    "Clear Announcements",
                    "Убрать оповещения",
                    "F7",
                    Clear(Layer::Announcements),
                ),
                separator(),
                shortcut(
                    "Show Triggered Presentation",
                    "Показать запущенную презентацию",
                    "Ctrl+L",
                    ShowLive,
                ),
                shortcut(
                    "Show Triggered Announcement",
                    "Показать запущенное оповещение",
                    "Ctrl+Shift+L",
                    ShowAnnouncement,
                ),
                shortcut(
                    "Reveal in Library",
                    "Показать в библиотеке",
                    "Ctrl+Alt+L",
                    Reveal,
                ),
                separator(),
                shortcut(
                    "Show Slide on Stage Screens Only",
                    "Показывать слайд только на экранах сцены",
                    "Ctrl+0",
                    StageOnly,
                ),
            ],
        ),
        submenu(
            "Screens",
            "Экраны",
            vec![
                unavailable(
                    "Audience",
                    "Зрительный зал",
                    "Audience screens",
                    "Экраны зала",
                ),
                shortcut("Enable", "Включить", "Ctrl+1", Audience),
                submenu(
                    "Active look",
                    "Активно",
                    vec![item("Default", "Default", Looks)],
                ),
                shortcut(
                    "Edit Audience Looks…",
                    "Редактировать вид зала…",
                    "Ctrl+!",
                    Looks,
                ),
                separator(),
                unavailable("Stage", "Сцена", "Stage screens", "Экраны сцены"),
                shortcut("Enable", "Включить", "Ctrl+2", Stage),
                submenu(
                    "Stage screen",
                    "Экран сцены",
                    vec![item(
                        "Edit selected layout…",
                        "Редактировать выбранный макет…",
                        StageEditor,
                    )],
                ),
                shortcut(
                    "Edit layouts…",
                    "Редактировать схемы…",
                    "Ctrl+4",
                    StageEditor,
                ),
                separator(),
                shortcut(
                    "Configure Screens…",
                    "Настроить экраны…",
                    "Ctrl+Alt+1",
                    Screens,
                ),
                separator(),
                item("Start Capture", "Начать трансляцию", CaptureToggle),
                item("Capture Settings…", "Настройки захвата…", CaptureSettings),
            ],
        ),
        submenu(
            "View",
            "Вид",
            vec![
                shortcut("Show", "Показ", "Ctrl+S", Show),
                shortcut(
                    "Presentation Editor",
                    "Редактор презентации",
                    "Ctrl+E",
                    Edit,
                ),
                shortcut("Reflow Editor", "Редактор разбивки", "Ctrl+R", Reflow),
                shortcut("Bibles", "Библии", "Ctrl+Alt+Shift+B", Bible),
                separator(),
                item(
                    "Continuous Playlist",
                    "Непрерывный плейлист",
                    ContinuousPlaylist,
                ),
                separator(),
                submenu(
                    "Slide View",
                    "Просмотр слайдов",
                    vec![
                        item("Grid View", "Просмотр в виде сетки", Grid),
                        item("Easy View", "Лёгкий просмотр", Easy),
                        item("Table View", "Табличный вид", Table),
                    ],
                ),
                separator(),
                shortcut("Audio Bin", "Аудиокорзина", "Ctrl+Shift+A", AudioPanel),
                shortcut("Stage", "Сцена", "Alt+S", StagePanel),
                shortcut("Timers", "Таймеры", "Ctrl+Shift+C", TimerPanel),
                shortcut("Messages", "Сообщения", "Ctrl+M", MessagePanel),
                shortcut("Overlays", "Оверлеи", "Ctrl+Shift+P", PropPanel),
                shortcut("Macros", "Макросы", "Ctrl+Shift+M", MacroPanel),
                separator(),
                shortcut("Timecode", "Таймкод", "Ctrl+Shift+T", Timecode),
                shortcut("Planning Center", "Planning Center", "Ctrl+Alt+P", Planning),
                shortcut("Media Bin", "Медиакорзина", "Ctrl+Shift+V", MediaBin),
                shortcut("Calendar", "Календарь", "Ctrl+Alt+C", Calendar),
                shortcut("Action Palette", "Панель действий", "Alt+A", CuePalette),
                item("Test Patterns", "Тестовые паттерны", TestPatterns),
                separator(),
                shortcut("Content", "Контент Ekkya", "Ctrl+Shift+R", ContentBrowser),
                separator(),
                unavailable(
                    "Ekkya Studio Control",
                    "Управление Ekkya Studio",
                    "Remote control is unavailable",
                    "Сетевой пульт недоступен в этой сборке",
                ),
                separator(),
                submenu(
                    "Preview",
                    "Предпросмотр",
                    vec![item("Select Screen", "Выбрать экран", Preview)],
                ),
            ],
        ),
        submenu(
            "Window",
            "Окно",
            vec![
                item("Restore", "Восстановить", Restore),
                item("Minimize", "Свернуть", Minimize),
                item("Maximize", "Развернуть", Maximize),
                separator(),
                submenu(
                    "New Windowed Output",
                    "Новый вывод в окне",
                    vec![item("Choose Screen…", "Выбрать экран…", Screens)],
                ),
            ],
        ),
        submenu(
            "Help",
            "Справка",
            vec![
                item("Ekkya Studio Support", "Поддержка Ekkya Studio", Support),
                item("Knowledge Base", "База знаний", Guide),
                item("All features ↗", "Все возможности ↗", FeatureCatalog),
                item("Training Videos", "Обучающие видео", Training),
                item("Load Sample Content", "Загрузить пробный контент", Samples),
                item("Ekkya Studio Status", "Статус Ekkya Studio", Status),
                separator(),
                item("Report a Problem…", "Сообщить о проблеме…", ReportIssue),
                item("Send Feedback…", "Отправить отзыв…", Feedback),
                separator(),
                item(
                    "What's New in Ekkya Studio",
                    "Что нового в Ekkya Studio",
                    WhatsNew,
                ),
                item("Release Notes", "Примечания к версии", ReleaseNotes),
                separator(),
                shortcut("Where's My Mouse?", "Где моя мышь?", "Alt+M", FindPointer),
            ],
        ),
    ]
}

impl App {
    pub(super) fn draw_submenu(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        children: &[Item],
        forced: &[String],
    ) {
        match name {
            "Preview" => self.output_choices(ui, false),
            "New Windowed Output" => self.output_choices(ui, true),
            "Active look" => self.audience_look_menu(ui),
            "Stage screen" => self.stage_layout_menu(ui),
            "Clear Groups" if self.ui_state.desktop_layout => {
                self.clear_groups_menu(ui);
                self.draw_menu_items(ui, &children[1..], forced);
            }
            _ => self.draw_menu_items(ui, children, forced),
        }
    }
    fn output_choices(&mut self, ui: &mut egui::Ui, windowed: bool) {
        menu_style(ui.style_mut());
        desktop_menu_style(ui);
        ui.set_min_width(146.);
        let conn = self.client.snapshot();
        let screens = if conn.state.outputs.is_empty() {
            self.workspace.outputs.clone()
        } else {
            conn.state.outputs
        };
        for (role, en, ru) in [
            (ScreenRole::Audience, "Audience", "Зрительный зал"),
            (ScreenRole::Stage, "Stage", "Сцена"),
        ] {
            let (line, _) = ui.allocate_exact_size(Vec2::new(146., 21.), Sense::hover());
            ui.painter().text(
                line.left_center() + Vec2::new(33., 0.),
                egui::Align2::LEFT_CENTER,
                self.tr(en, ru),
                egui::FontId::new(12., egui::FontFamily::Name("studio-ui-bold".into())),
                Color32::from_gray(190),
            );
            for o in screens.iter().filter(|o| o.role == role) {
                let mark = if !windowed && self.ui_state.preview_output == o.id {
                    " ✓      "
                } else {
                    "         "
                };
                let tip = if windowed {
                    self.tr("Move with left mouse, resize with right, Esc closes this window",
                        "Левая кнопка перемещает, правая меняет размер, Esc закрывает только это окно")
                } else {
                    &o.name
                };
                let response = ui.add_enabled(
                    !windowed || conn.connected,
                    egui::Button::new(format!("{mark}{}", o.name)).corner_radius(0.),
                );
                if response.on_hover_text(tip).clicked() {
                    if windowed {
                        self.client
                            .put_json("/windowed-outputs", serde_json::json!({"source":o.id}));
                    } else {
                        self.ui_state.preview_output = o.id.clone();
                    }
                    self.ui_state.application_menu_open = false;
                    ui.close();
                }
            }
        }
        desktop_menu_divider(ui);
        if windowed {
            for (id, s) in conn
                .displays
                .windows
                .iter()
                .filter(|(_, w)| w.source.is_some())
            {
                if let Some(o) = screens.iter().find(|o| Some(&o.id) == s.source.as_ref()) {
                    ui.push_id(id, |ui| {
                        if ui
                            .button(format!("{} · {}", self.tr("Close", "Закрыть"), o.name))
                            .clicked()
                        {
                            self.client
                                .put_json("/windowed-outputs", serde_json::json!({"close":id}));
                            self.ui_state.application_menu_open = false;
                            ui.close();
                        }
                    });
                }
            }
        }
    }
    pub(crate) fn reveal_current_library(&mut self) {
        let lib = self
            .selected()
            .and_then(|p| self.workspace.library_of(&p.id));
        self.ui_state.library_scope =
            lib.map_or(LibraryScope::All, |id| LibraryScope::Library(id.into()));
        self.ui_state.library_occurrence = None;
        self.ui_state.library_outline_open = true;
        self.search.clear();
    }
    pub(super) fn clipboard_text(&self, ctx: &egui::Context) -> Option<String> {
        if self.mode == Mode::Edit {
            return Self::editor_clipboard_text(ctx);
        }
        match ctx.data(|data| data.get_temp::<Clipboard>(egui::Id::new(CLIPBOARD)))? {
            Clipboard::Slides(slides) => Some(
                slides
                    .iter()
                    .map(Slide::plain_text)
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            ),
            Clipboard::Object(object) => {
                if let ObjectContent::Text { text } = object.content {
                    Some(text.text)
                } else {
                    None
                }
            }
        }
    }
    pub(super) fn paste_matching_style(&mut self, ctx: &egui::Context) {
        let Some(text) = self.clipboard_text(ctx) else {
            return;
        };
        let Some(index) = self.selected_object.or_else(|| {
            self.slide()?
                .objects
                .iter()
                .position(|o| matches!(o.content, ObjectContent::Text { .. }))
        }) else {
            return;
        };
        if self.selected_text().is_none() {
            return;
        }
        self.checkpoint();
        if let ObjectContent::Text { text: destination } = &mut self.workspace.presentations
            [self.selected_presentation]
            .slides[self.selected_slide]
            .objects[index]
            .content
        {
            destination.text = text;
            destination.spans.clear();
        }
    }
    pub(super) fn clipboard_import_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut text) = self.ui_state.clipboard_import.take() else {
            return;
        };
        let mut open = true;
        let mut commit = false;
        let mut cancel = false;
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        if let Some(paste) = ctx.input_mut(|input| {
            let i = input
                .events
                .iter()
                .position(|event| matches!(event, egui::Event::Paste(_)))?;
            if let egui::Event::Paste(value) = input.events.remove(i) {
                Some(value)
            } else {
                None
            }
        }) {
            if paste.len() > 4 * 1024 * 1024 {
                self.notify(
                    tr("Clipboard text exceeds 4 MiB", "Текст превышает 4 МиБ").into(),
                    true,
                );
            } else {
                text = paste;
            }
        }
        egui::Window::new(tr("Import Text", "Импорт текста"))
            .id("clipboard-import".into())
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(tr(
                    "Separate slides with a blank line.",
                    "Разделяйте слайды пустой строкой.",
                ));
                ui.add(
                    egui::TextEdit::multiline(&mut text)
                        .desired_rows(11)
                        .desired_width(440.)
                        .char_limit(1024 * 1024),
                );
                ui.horizontal(|ui| {
                    cancel = ui.button(tr("Cancel", "Отмена")).clicked();
                    commit = ui
                        .add_enabled(
                            !text.trim().is_empty(),
                            egui::Button::new(tr("Import", "Импортировать")),
                        )
                        .clicked();
                });
            });
        if commit {
            let name = text
                .trim()
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(65)
                .collect::<String>();
            match presentation_from_text_with_options(&text, &name, ru, &self.workspace.settings) {
                Ok(p) => {
                    let index = self.workspace.presentations.len();
                    let mut candidate = self.workspace.clone();
                    candidate.presentations.push(p);
                    if let Err(e) = candidate.validate() {
                        self.notify(e, true);
                    } else {
                        self.checkpoint();
                        self.workspace = candidate;
                        self.reveal_added_presentation(index, true);
                        return;
                    }
                }
                Err(e) => self.notify(e, true),
            }
        }
        if open
            && !cancel
            && !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.ui_state.clipboard_import = Some(text);
        }
    }
    pub(super) fn file_menu_export(&mut self, kind: Action) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let result = (|| -> Result<_, String> {
            if kind == Action::ExportSlides {
                let p = self.selected().ok_or("No active presentation")?.clone();
                let export = tempfile::Builder::new()
                    .prefix("Slides-")
                    .tempdir_in(&folder)
                    .map_err(|e| e.to_string())?;
                for (i, s) in p.slides.iter().enumerate() {
                    self.render_still(s, &export.path().join(format!("{:03}.png", i + 1)))?;
                }
                return Ok(export.keep());
            }
            if kind == Action::ExportThemes {
                let themes = self
                    .workspace
                    .presentations
                    .iter()
                    .filter(|p| p.category == "Theme")
                    .collect::<Vec<_>>();
                if themes.is_empty() {
                    return Err(self
                        .tr(
                            "No themes in this workspace",
                            "В рабочей области пока нет тем",
                        )
                        .into());
                }
                let dir = tempfile::Builder::new()
                    .prefix("Themes-")
                    .tempdir_in(&folder)
                    .map_err(|e| e.to_string())?;
                for (i, p) in themes.iter().enumerate() {
                    let file = dir.path().join(format!("{:03}.proTheme", i + 1));
                    presenter_store::atomic_write(&file, &self.native_bytes(p)?)
                        .map_err(|e| e.to_string())?;
                }
                return Ok(dir.keep());
            }
            let mut workspace = self.workspace.clone();
            if kind == Action::ExportPlaylist {
                let LibraryScope::Playlist(id) = &self.ui_state.library_scope else {
                    return Err("No playlist selected".into());
                };
                workspace.playlists.retain(|l| &l.id == id);
                let list = workspace.playlists.first().ok_or("No playlist")?;
                workspace
                    .presentations
                    .retain(|p| list.presentation_ids.contains(&p.id));
                workspace.libraries.clear();
                workspace.media.clear();
                workspace.media_collections.clear();
                workspace.name = list.name.clone();
            }
            self.export_legacy(&workspace, &folder)
        })();
        match result {
            Ok(path) => self.notify(
                format!(
                    "{}  {}",
                    self.tr("Exported", "Экспортировано"),
                    path.display()
                ),
                false,
            ),
            Err(e) => self.notify(e, true),
        }
    }
    fn render_still(&mut self, s: &Slide, path: &Path) -> Result<(), String> {
        let (w, h) = (s.width as u32, s.height as u32);
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16_777_216 {
            return Err(self
                .tr(
                    "Slide resolution is too high for PNG",
                    "Слишком большое разрешение для PNG",
                )
                .into());
        }
        self.renderer
            .export_slide(s, w, h)
            .map_err(|e| e.to_string())?
            .save_with_format(path, image::ImageFormat::Png)
            .map_err(|e| e.to_string())
    }
    pub(super) fn import_pptx_images(&mut self, path: &Path) {
        let result = (|| -> Result<_, String> {
            let assets = self.data_dir.join("assets");
            if let Some(error) = &self.storage_error {
                return Err(error.clone());
            }
            std::fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
            let dir = tempfile::Builder::new()
                .prefix("PowerPoint-")
                .tempdir_in(&assets)
                .map_err(|e| e.to_string())?;
            let mut report =
                presenter_pptx::import_path(path, dir.path()).map_err(|e| e.to_string())?;
            for (i, s) in report.presentation.slides.iter_mut().enumerate() {
                let dest = dir.path().join(format!("slide-{}-{i}.png", new_id()));
                self.render_still(s, &dest)?;
                s.objects = vec![SlideObject {
                    builds: Default::default(),
                    appearance: Default::default(),
                    id: new_id(),
                    name: s.name.clone(),
                    rect: Rect {
                        x: 0.,
                        y: 0.,
                        width: s.width,
                        height: s.height,
                    },
                    visible: true,
                    rotation: 0.,
                    fill: None,
                    content: ObjectContent::Image {
                        path: dest.to_string_lossy().into_owned(),
                        opacity: 1.,
                    },
                }];
                s.media = None;
                s.background = [0; 4];
            }
            let mut next = self.workspace.clone();
            next.presentations.push(report.presentation);
            next.validate()?;
            let _ = dir.keep();
            self.checkpoint();
            self.workspace = next;
            self.reveal_added_presentation(self.workspace.presentations.len() - 1, true);
            Ok(report.warnings)
        })();
        match result {
            Ok(warnings) => {
                self.status = format!(
                    "{}  {}",
                    self.tr(
                        "Slides rasterized. Warnings",
                        "Слайды преобразованы в PNG. Замечаний"
                    ),
                    warnings.len()
                );
                self.features.import_warnings = warnings;
            }
            Err(e) => self.notify(e, true),
        }
    }
}
