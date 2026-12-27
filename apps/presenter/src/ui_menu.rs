//! Source-backed application menus and one command route for pointer and keyboard use.
//!
//! The hierarchy follows MenuLayout in the supplied Windows 21.3.1 installation.
//! Commands needing an absent engine remain disabled with an explicit explanation.
use super::*;
#[path = "ui_keymap.rs"]
mod keymap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    About,
    Settings,
    SettingsSection(settings::SettingsPage),
    CheckUpdates,
    KeyboardMappings,
    TestPatterns,
    Quit,
    NewPresentation,
    NewLibrary,
    ImportClipboard,
    ImportPpt,
    ImportPptImages,
    Print,
    ExportSlides,
    ExportPlaylist,
    ExportThemes,
    ExportLegacy,
    MatchStyle,
    NextBackground,
    PreviousBackground,
    ShowAnnouncement,
    StageOnly,
    Timecode,
    Planning,
    Calendar,
    CuePalette,
    ContentBrowser,
    Support,
    Guide,
    FeatureCatalog,
    Training,
    Samples,
    Status,
    ReportIssue,
    Feedback,
    WhatsNew,
    ReleaseNotes,
    FindPointer,
    CaptureSettings,
    CaptureToggle,
    NewPlaylist,
    NewSection,
    NewSlide,
    ImportFile,
    ImportWorkspace,
    ImportProfile,
    ImportMedia,
    ImportText,
    OpenBundle,
    ExportPresentation,
    ExportBundle,
    ExportText,
    ExportTheme,
    ExportPng,
    SaveBundle,
    Sources,
    ImportReport,
    Save,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    CopyStyle,
    PasteStyle,
    Duplicate,
    Delete,
    Deselect,
    SelectAll,
    Find,
    Take,
    Next,
    Previous,
    ClearAll,
    Clear(Layer),
    ClearAudio,
    ClearGroup,
    ClearGroupSettings,
    ShowLive,
    Reveal,
    Arrangements,
    Themes,
    ThemeEditor,
    PropsEditor,
    MaskEditor,
    AnnouncementEditor,
    Properties,
    DuplicatePresentation,
    TextTools,
    Show,
    Edit,
    Reflow,
    Bible,
    StageEditor,
    Automation,
    Looks,
    Screens,
    Audience,
    Stage,
    MediaBin,
    MenuBar,
    ContinuousPlaylist,
    Grid,
    Easy,
    Table,
    AudioPanel,
    StagePanel,
    TimerPanel,
    MessagePanel,
    PropPanel,
    MacroPanel,
    Preview,
    Minimize,
    Maximize,
    Restore,
    Welcome,
    Shortcuts,
}
#[derive(Clone)]
struct Item {
    english: &'static str,
    russian: &'static str,
    shortcut: &'static str,
    content: Content,
}
#[derive(Clone)]
enum Content {
    Action(Action),
    Submenu(Vec<Item>),
    Unavailable(&'static str, &'static str),
    Separator,
}
fn item(english: &'static str, russian: &'static str, action: Action) -> Item {
    Item {
        english,
        russian,
        shortcut: "",
        content: Content::Action(action),
    }
}
fn shortcut(
    english: &'static str,
    russian: &'static str,
    key: &'static str,
    action: Action,
) -> Item {
    Item {
        shortcut: key,
        ..item(english, russian, action)
    }
}
fn submenu(english: &'static str, russian: &'static str, children: Vec<Item>) -> Item {
    Item {
        english,
        russian,
        shortcut: "",
        content: Content::Submenu(children),
    }
}
fn unavailable(
    english: &'static str,
    russian: &'static str,
    why: &'static str,
    why_ru: &'static str,
) -> Item {
    Item {
        english,
        russian,
        shortcut: "",
        content: Content::Unavailable(why, why_ru),
    }
}
fn separator() -> Item {
    Item {
        english: "",
        russian: "",
        shortcut: "",
        content: Content::Separator,
    }
}
#[path = "ui_desktop_menu.rs"]
mod desktop;
fn menus() -> Vec<Item> {
    use Action::*;
    vec![
        submenu(
            "Ekkya Studio",
            "Ekkya Studio",
            vec![
                item("About Ekkya Studio", "О приложении Ekkya Studio", About),
                Item {
                    english: "Settings",
                    russian: "Настройки",
                    shortcut: "Ctrl+,",
                    content: Content::Submenu(
                        settings::SettingsPage::ALL
                            .into_iter()
                            .map(|page| {
                                item(
                                    page.label(false),
                                    page.label(true),
                                    if page == settings::SettingsPage::General {
                                        Settings
                                    } else {
                                        SettingsSection(page)
                                    },
                                )
                            })
                            .collect(),
                    ),
                },
                item("Check for Updates", "Проверить обновления", CheckUpdates),
                separator(),
                shortcut("Quit", "Выйти", "Ctrl+Q", Quit),
            ],
        ),
        submenu(
            "File",
            "Файл",
            vec![
                submenu(
                    "New",
                    "Создать",
                    vec![
                        shortcut("Presentation", "Презентация", "Ctrl+N", NewPresentation),
                        shortcut("Playlist", "Плейлист", "Ctrl+Alt+N", NewPlaylist),
                        item("Playlist header…", "Заголовок плейлиста…", NewSection),
                        unavailable(
                            "Library…",
                            "Библиотека…",
                            "This version has one managed library per workspace",
                            "В пространстве этой версии доступна одна библиотека",
                        ),
                    ],
                ),
                submenu(
                    "Import",
                    "Импорт",
                    vec![
                        shortcut("File…", "Файл…", "Ctrl+O", ImportFile),
                        item(
                            "Library / legacy workspace…",
                            "Библиотека / рабочая область…",
                            ImportWorkspace,
                        ),
                        item("Media…", "Медиа…", ImportMedia),
                        item("PowerPoint (.pptx)…", "PowerPoint (.pptx)…", ImportFile),
                        item("Text file…", "Текстовый файл…", ImportText),
                        item(
                            "Screens and Stage configuration…",
                            "Конфигурация экранов и сцены…",
                            ImportProfile,
                        ),
                        item(
                            "Portable workspace…",
                            "Переносимое пространство…",
                            OpenBundle,
                        ),
                        separator(),
                        unavailable(
                            "SongSelect…",
                            "SongSelect…",
                            "The SongSelect integration is not implemented",
                            "Интеграция SongSelect пока не реализована",
                        ),
                        unavailable(
                            "MultiTracks…",
                            "MultiTracks…",
                            "The MultiTracks integration is not implemented",
                            "Интеграция MultiTracks пока не реализована",
                        ),
                    ],
                ),
                submenu(
                    "Export",
                    "Экспорт",
                    vec![
                        item("Presentation…", "Презентация…", ExportPresentation),
                        item(
                            "Presentation with media… (experimental)",
                            "Презентация с медиа… (экспериментально)",
                            ExportBundle,
                        ),
                        item("Text…", "Текст…", ExportText),
                        item("Selected theme…", "Выбранная тема…", ExportTheme),
                        item("Slide image…", "Изображение слайда…", ExportPng),
                        item(
                            "Retained playlists and themes…",
                            "Сохранённые плейлисты и темы…",
                            Sources,
                        ),
                        separator(),
                        item(
                            "Portable workspace…",
                            "Переносимое пространство…",
                            SaveBundle,
                        ),
                    ],
                ),
                separator(),
                shortcut("Save workspace", "Сохранить пространство", "Ctrl+S", Save),
                item("Original import files…", "Исходные файлы импорта…", Sources),
                item(
                    "Import and export report…",
                    "Отчёт импорта и экспорта…",
                    ImportReport,
                ),
                separator(),
                shortcut("Print…", "Печать…", "Ctrl+P", Print),
            ],
        ),
        submenu(
            "Edit",
            "Правка",
            vec![
                shortcut("Undo", "Отменить", "Ctrl+Z", Undo),
                shortcut("Redo", "Повторить", "Ctrl+Shift+Z", Redo),
                separator(),
                shortcut("Cut", "Вырезать", "Ctrl+X", Cut),
                shortcut("Copy", "Копировать", "Ctrl+C", Copy),
                item("Copy text style", "Копировать стиль текста", CopyStyle),
                shortcut("Paste", "Вставить", "Ctrl+V", Paste),
                item("Paste text style", "Вставить стиль текста", PasteStyle),
                separator(),
                shortcut("Duplicate", "Дублировать", "Ctrl+D", Duplicate),
                shortcut("Delete", "Удалить", "Delete", Delete),
                item("Deselect object", "Снять выделение объекта", Deselect),
                shortcut(
                    "Select all objects",
                    "Выделить все объекты",
                    "Ctrl+A",
                    SelectAll,
                ),
                unavailable(
                    "Paste and match style",
                    "Вставить с текущим стилем",
                    "Paste into a text field to use its text editing commands",
                    "Вставьте в текстовое поле с помощью его команд редактирования",
                ),
                separator(),
                shortcut("Find…", "Найти…", "Ctrl+F", Find),
                item("Key mappings…", "Назначения клавиш…", KeyboardMappings),
            ],
        ),
        submenu(
            "Presentation",
            "Презентация",
            vec![
                shortcut("New slide", "Новый слайд", "Ctrl+Shift+N", NewSlide),
                item("Take selected slide", "Показать выбранный слайд", Take),
                shortcut("Next slide", "Следующий слайд", "→ / Space", Next),
                shortcut("Previous slide", "Предыдущий слайд", "←", Previous),
                separator(),
                submenu(
                    "Clear",
                    "Очистить",
                    vec![
                        item("All layers", "Все слои", ClearAll),
                        item("Slide", "Слайд", Clear(Layer::Slide)),
                        item("Media", "Медиа", Clear(Layer::Media)),
                        item("Audio", "Аудио", ClearAudio),
                        item("Props", "Объекты", Clear(Layer::Props)),
                        item("Messages", "Сообщения", Clear(Layer::Messages)),
                        item("Announcements", "Объявления", Clear(Layer::Announcements)),
                        item("Video input", "Видеовход", Clear(Layer::VideoInput)),
                        item("Mask", "Маска", Clear(Layer::Mask)),
                        item("Screen color", "Цвет экрана", Clear(Layer::ScreenColor)),
                    ],
                ),
                submenu(
                    "Clear groups",
                    "Группы очистки",
                    vec![
                        item(
                            "Run selected clear group",
                            "Очистить выбранную группу",
                            ClearGroup,
                        ),
                        item(
                            "Configure clear group…",
                            "Настроить группу очистки…",
                            ClearGroupSettings,
                        ),
                    ],
                ),
                separator(),
                item(
                    "Show triggered presentation",
                    "Открыть показанную презентацию",
                    ShowLive,
                ),
                item("Reveal in library", "Показать в библиотеке", Reveal),
                item("Arrangements…", "Порядок групп…", Arrangements),
                item("Themes…", "Темы…", Themes),
                item("Properties…", "Свойства…", Properties),
                item(
                    "Duplicate presentation",
                    "Дублировать презентацию",
                    DuplicatePresentation,
                ),
                unavailable(
                    "Next background",
                    "Следующий фон",
                    "Independent background playlist navigation is not implemented",
                    "Независимое переключение фонового плейлиста пока не реализовано",
                ),
                unavailable(
                    "Previous background",
                    "Предыдущий фон",
                    "Independent background playlist navigation is not implemented",
                    "Независимое переключение фонового плейлиста пока не реализовано",
                ),
                unavailable(
                    "Clear to logo",
                    "Очистить до логотипа",
                    "A configured logo output is not implemented",
                    "Вывод на заданный логотип пока не реализован",
                ),
                unavailable(
                    "Show triggered announcement",
                    "Открыть показанное объявление",
                    "Announcement trigger history is not implemented",
                    "История запуска объявлений пока не реализована",
                ),
                unavailable(
                    "Slide on Stage screen only",
                    "Слайд только на сцене",
                    "Independent Stage-only slide triggering is not implemented",
                    "Независимый запуск слайда только на сцене пока не реализован",
                ),
            ],
        ),
        submenu(
            "Screens",
            "Экраны",
            vec![
                submenu(
                    "Audience",
                    "Аудитория",
                    vec![
                        item("Enable output", "Включить вывод", Audience),
                        item("Edit Looks…", "Редактировать Looks…", Looks),
                    ],
                ),
                submenu(
                    "Stage",
                    "Сцена",
                    vec![
                        item("Enable output", "Включить вывод", Stage),
                        item("Edit layouts…", "Редактировать раскладки…", StageEditor),
                    ],
                ),
                item("Configure screens…", "Настроить экраны…", Screens),
                separator(),
                unavailable(
                    "Start capture",
                    "Начать запись",
                    "The recording / streaming capture module is not implemented",
                    "Модуль записи и трансляции пока не реализован",
                ),
                unavailable(
                    "Capture settings…",
                    "Настройки записи…",
                    "The recording / streaming capture module is not implemented",
                    "Модуль записи и трансляции пока не реализован",
                ),
            ],
        ),
        submenu(
            "View",
            "Вид",
            vec![
                shortcut("Show", "Показ", "Ctrl+1", Show),
                shortcut("Slide Editor", "Редактор слайдов", "Ctrl+2", Edit),
                shortcut("Reflow Editor", "Разбивка текста", "Ctrl+3", Reflow),
                item("Bibles…", "Библия…", Bible),
                item("Text tools…", "Параметры текста…", TextTools),
                separator(),
                submenu(
                    "Slide view",
                    "Вид слайдов",
                    vec![
                        item("Grid", "Сетка", Grid),
                        item("Easy view", "Крупные слайды", Easy),
                        item("Table", "Таблица", Table),
                    ],
                ),
                item("Media bin", "Медиатека", MediaBin),
                item("Always show menu bar", "Всегда показывать меню", MenuBar),
                separator(),
                item("Audio bin", "Аудиотека", AudioPanel),
                item("Stage", "Сцена", StagePanel),
                item("Timers", "Таймеры", TimerPanel),
                item("Messages", "Сообщения", MessagePanel),
                item("Props", "Объекты", PropPanel),
                item("Macros", "Макросы", MacroPanel),
                unavailable(
                    "Timecode",
                    "Таймкод",
                    "External timecode is not implemented",
                    "Внешний таймкод пока не реализован",
                ),
                unavailable(
                    "Planning Center",
                    "Planning Center",
                    "The Planning Center integration is not implemented",
                    "Интеграция Planning Center пока не реализована",
                ),
                separator(),
                item(
                    "Macros, timelines and schedules…",
                    "Макросы, таймлайны и расписания…",
                    Automation,
                ),
                item("Test patterns…", "Тестовые изображения…", TestPatterns),
                item(
                    "Continuous playlist",
                    "Непрерывный плейлист",
                    ContinuousPlaylist,
                ),
                item(
                    "Calendar / schedules…",
                    "Календарь / расписания…",
                    Automation,
                ),
                unavailable(
                    "Action palette…",
                    "Палитра действий…",
                    "The slide action palette is not implemented",
                    "Палитра действий слайда пока не реализована",
                ),
                item("Ekkya Content", "Контент Ekkya", ContentBrowser),
                unavailable(
                    "Ekkya Studio Control…",
                    "Управление Ekkya Studio…",
                    "Remote discovery and authentication are not implemented",
                    "Обнаружение и авторизация Remote пока не реализованы",
                ),
                unavailable(
                    "Downloads…",
                    "Загрузки…",
                    "Online downloads are not implemented",
                    "Онлайн-загрузки пока не реализованы",
                ),
                submenu(
                    "Preview",
                    "Предпросмотр",
                    vec![item("Select output…", "Выбрать экран…", Preview)],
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
                item("Welcome…", "Добро пожаловать…", Welcome),
                item("Stage Editor…", "Редактор сцены…", StageEditor),
                item("Theme Editor…", "Редактор тем…", ThemeEditor),
                item("Props Editor…", "Редактор объектов…", PropsEditor),
                item("Masks Editor…", "Редактор масок…", MaskEditor),
                item(
                    "Announcements Editor…",
                    "Редактор объявлений…",
                    AnnouncementEditor,
                ),
                item("Original import files…", "Исходные файлы импорта…", Sources),
            ],
        ),
        submenu(
            "Help",
            "Справка",
            vec![
                shortcut("Keyboard shortcuts…", "Горячие клавиши…", "F1", Shortcuts),
                item(
                    "Import and export report…",
                    "Отчёт импорта и экспорта…",
                    ImportReport,
                ),
                separator(),
                item("Ekkya Studio Support", "Поддержка Ekkya Studio", Support),
                item("Knowledge Base", "База знаний", Guide),
                item("All features ↗", "Все возможности ↗", FeatureCatalog),
                item("Training Videos", "Обучающие видео", Training),
                item("Report a Problem…", "Сообщить о проблеме…", ReportIssue),
                item("Send Feedback…", "Отправить отзыв…", Feedback),
                item("Release Notes", "Примечания к версии", ReleaseNotes),
                item("About Ekkya Studio…", "О Ekkya Studio…", About),
            ],
        ),
    ]
}

#[derive(Clone, Default)]
struct MenuNavigation {
    target: Option<usize>,
    forced_path: Vec<String>,
    query: String,
    focus_query: bool,
    palette: bool,
    open_index: Option<usize>,
    selected: usize,
}
const NAVIGATION: &str = "application-menu-navigation";
#[derive(Clone)]
enum Clipboard {
    Slides(Vec<Slide>),
    Object(Box<SlideObject>),
}
const CLIPBOARD: &str = "application-object-clipboard";
const TEXT_STYLE: &str = "application-text-style";

fn menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = Vec2::new(6., 2.);
    style.spacing.item_spacing = Vec2::new(4., 1.);
    style.spacing.interact_size.y = 22.;
    style.visuals.widgets.hovered.weak_bg_fill = BLUE;
    style.visuals.widgets.open.weak_bg_fill = BLUE;
    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(34, 85, 187);
    style.visuals.override_text_color = Some(Color32::from_gray(236));
    style.visuals.window_fill = Color32::from_rgb(57, 57, 60);
}
pub(crate) fn desktop_menu_style(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    style.spacing.interact_size.y = 21.;
    style.spacing.item_spacing.y = 1.;
    style.spacing.button_padding = Vec2::new(5., 2.);
    style.spacing.menu_margin = egui::Margin::symmetric(3, 2);
    style.visuals.menu_corner_radius = egui::CornerRadius::ZERO;
    style.visuals.window_fill = Color32::from_gray(109);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(86, 113, 142);
    style.visuals.widgets.open.weak_bg_fill = Color32::from_rgb(86, 113, 142);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    style.visuals.widgets.open.corner_radius = egui::CornerRadius::ZERO;
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(12.));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(12.));
}

pub(crate) fn desktop_menu_divider(ui: &egui::Ui) {
    let area = ui.min_rect();
    let x = area.left() + 27.;
    ui.painter().line_segment(
        [egui::pos2(x, area.top()), egui::pos2(x, area.bottom())],
        Stroke::new(1., Color32::from_gray(124)),
    );
}

pub(crate) fn menu_frame_for(desktop: bool) -> egui::Frame {
    if desktop {
        return egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(4, 2))
            .fill(Color32::from_gray(109))
            .corner_radius(0.)
            .stroke(Stroke::new(1., Color32::from_gray(76)))
            .shadow(egui::epaint::Shadow {
                offset: [2, 2],
                blur: 7,
                spread: 1,
                color: Color32::from_black_alpha(100),
            });
    }

    egui::Frame::new()
        .inner_margin(5)
        .fill(Color32::from_rgb(57, 57, 60))
        .corner_radius(7.)
        .stroke(Stroke::new(1., Color32::from_gray(91)))
        .shadow(egui::epaint::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 1,
            color: Color32::from_black_alpha(145),
        })
}

impl App {
    pub(crate) fn open_application_menu(&mut self, ctx: &egui::Context, path: &str) {
        let parts = path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        let target = parts
            .first()
            .and_then(|name| {
                menus().iter().position(|entry| {
                    entry.english.eq_ignore_ascii_case(name) || entry.russian == *name
                })
            })
            .unwrap_or(1);
        self.ui_state.application_menu_open = true;
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::new(NAVIGATION),
                MenuNavigation {
                    target: Some(target),
                    forced_path: parts
                        .iter()
                        .skip(1)
                        .map(|part| (*part).to_owned())
                        .collect(),
                    ..Default::default()
                },
            );
        });
    }

    pub(super) fn toggle_application_menu(&mut self, ctx: &egui::Context) {
        egui::Popup::close_all(ctx);
        if self.ui_state.application_menu_open {
            self.ui_state.application_menu_open = false;
            ctx.data_mut(|d| d.remove::<MenuNavigation>(egui::Id::new(NAVIGATION)));
        } else {
            self.open_application_menu(ctx, "File");
        }
    }
    pub(crate) fn handle_application_shortcuts(&mut self, ctx: &egui::Context) {
        if self.capture_keymap_shortcut(ctx) {
            return;
        }
        let mut navigation = ctx.data_mut(|data| {
            data.get_temp::<MenuNavigation>(egui::Id::new(NAVIGATION))
                .unwrap_or_default()
        });
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F10)) {
            egui::Popup::close_all(ctx);
            self.ui_state.application_menu_open = !self.ui_state.application_menu_open;
            navigation = MenuNavigation {
                target: self.ui_state.application_menu_open.then_some(1),
                ..Default::default()
            };
        }
        let palette_key = if self.ui_state.desktop_layout {
            egui::Key::K
        } else {
            egui::Key::P
        };
        if ctx.input_mut(|input| {
            input.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                palette_key,
            )
        }) {
            self.ui_state.application_menu_open = true;
            egui::Popup::close_all(ctx);
            navigation = MenuNavigation {
                palette: true,
                focus_query: true,
                ..Default::default()
            };
        }
        for (key, target) in [
            (egui::Key::F, 1),
            (egui::Key::E, 2),
            (egui::Key::P, 3),
            (egui::Key::S, 4),
            (egui::Key::V, 5),
            (egui::Key::W, 6),
            (egui::Key::H, 7),
        ] {
            if (matches!(key, egui::Key::V | egui::Key::S) && self.ui_state.desktop_layout)
                || ctx.input(|i| i.modifiers.shift || i.modifiers.command || i.modifiers.ctrl)
            {
                continue;
            }
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::ALT, key)) {
                self.ui_state.application_menu_open = true;
                navigation = MenuNavigation {
                    target: Some(target),
                    ..Default::default()
                };
            }
        }
        if self.ui_state.application_menu_open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if egui::Popup::is_any_open(ctx) {
                egui::Popup::close_all(ctx);
                navigation.forced_path.clear();
                navigation.open_index = None;
            } else {
                self.ui_state.application_menu_open = false;
                navigation = Default::default();
            }
        }
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(NAVIGATION), navigation));
        self.handle_mapped_shortcuts(ctx);
    }

    pub(super) fn application_menu_window(&mut self, root: &mut egui::Ui) {
        let context = root.ctx().clone();
        let ctx = &context;
        self.application_menu_dialogs(ctx);
        self.keyboard_mapping_dialog(ctx);
        let desktop = self.ui_state.desktop_layout;
        if !self.ui_state.application_menu_open && !self.ui_state.menu_pinned && !desktop {
            return;
        }
        let mut navigation = ctx.data_mut(|data| {
            data.get_temp::<MenuNavigation>(egui::Id::new(NAVIGATION))
                .unwrap_or_default()
        });
        let mut open = true;
        if !navigation.palette || self.ui_state.menu_pinned || desktop {
            let mut showing = None;
            let panel = egui::Panel::top("application-menu-window")
                .exact_size(if desktop { 24. } else { 27. })
                .show_separator_line(!desktop)
                .frame(
                    egui::Frame::new()
                        .fill(if desktop {
                            Color32::from_gray(66)
                        } else {
                            Color32::from_rgb(54, 54, 57)
                        })
                        .inner_margin(if desktop {
                            egui::Margin::symmetric(0, 1)
                        } else {
                            egui::Margin::symmetric(6, 2)
                        }),
                )
                .show(root, |ui| {
                    if desktop && !cfg!(target_os = "macos") {
                        let bar = ui.max_rect();
                        let drag_area = egui::Rect::from_min_max(
                            bar.min
                                + Vec2::new(if self.mode == Mode::Edit { 680. } else { 485. }, 0.),
                            bar.max - Vec2::new(174., 0.),
                        );
                        let drag = ui.interact(
                            drag_area,
                            ui.id().with("title-drag"),
                            Sense::click_and_drag(),
                        );
                        if drag.drag_started_by(egui::PointerButton::Primary)
                            && drag.is_pointer_button_down_on()
                            && super::windows::primary_still_down()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        let large = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        if drag.double_clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!large));
                        }
                        if bar.width() > 1400. || self.mode != Mode::Edit {
                            ui.painter().text(
                                bar.center(),
                                egui::Align2::CENTER_CENTER,
                                "Ekkya Studio",
                                egui::FontId::proportional(13.5),
                                Color32::from_gray(225),
                            );
                        }
                        for (i, (en, ru)) in [
                            ("Close", "Закрыть"),
                            ("Restore / maximize", "Развернуть или восстановить"),
                            ("Minimize", "Свернуть"),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let center = bar.right_center() - Vec2::new(17. + i as f32 * 56., 0.);
                            let rect = egui::Rect::from_center_size(center, Vec2::new(54., 24.))
                                .intersect(bar);
                            let r = ui
                                .interact(rect, ui.id().with(("window-button", i)), Sense::click())
                                .on_hover_text(self.tr(en, ru));
                            if r.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    0.,
                                    if i == 0 {
                                        Color32::from_rgb(201, 45, 50)
                                    } else {
                                        Color32::from_gray(89)
                                    },
                                );
                            }
                            let stroke = Stroke::new(1., Color32::from_gray(214));
                            let line = |a, b, c, d| {
                                ui.painter().line_segment(
                                    [center + Vec2::new(a, b), center + Vec2::new(c, d)],
                                    stroke,
                                );
                            };
                            match i {
                                0 => {
                                    line(-4., -4., 4., 4.);
                                    line(-4., 4., 4., -4.);
                                }
                                1 => {
                                    if large {
                                        ui.painter().rect_stroke(
                                            egui::Rect::from_center_size(
                                                center + Vec2::new(1., -1.),
                                                Vec2::splat(8.),
                                            ),
                                            0.,
                                            stroke,
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    ui.painter().rect(
                                        egui::Rect::from_center_size(
                                            center - Vec2::new(1., -1.),
                                            Vec2::splat(8.),
                                        ),
                                        0.,
                                        Color32::from_gray(66),
                                        stroke,
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                _ => line(-5., 1., 5., 1.),
                            }
                            if r.clicked() {
                                ctx.send_viewport_cmd(match i {
                                    0 => egui::ViewportCommand::Close,
                                    1 => egui::ViewportCommand::Maximized(!large),
                                    _ => egui::ViewportCommand::Minimized(true),
                                });
                            }
                        }
                    }
                    ui.spacing_mut().item_spacing = Vec2::new(if desktop { 0. } else { 2. }, 0.);
                    ui.spacing_mut().interact_size.y = if desktop { 20. } else { 23. };
                    egui::MenuBar::new().ui(ui, |ui| {
                        ui.spacing_mut().button_padding =
                            Vec2::new(if desktop { 6. } else { 8. }, if desktop { 1. } else { 2. });
                        let entries = if desktop {
                            desktop::menu_bar()
                        } else {
                            menus()
                        };
                        for (index, menu) in entries.iter().enumerate() {
                            let Content::Submenu(children) = &menu.content else {
                                continue;
                            };
                            let text = self.tr(menu.english, menu.russian);
                            let label = if index == 0 && !desktop {
                                RichText::new(text).font(egui::FontId::new(
                                    12.5,
                                    egui::FontFamily::Name("studio-ui-bold".into()),
                                ))
                            } else {
                                RichText::new(text).size(if desktop { 12. } else { 12.5 })
                            };
                            let response = ui.add(
                                egui::Button::new(label)
                                    .corner_radius(if desktop { 0. } else { 4. })
                                    .selected(navigation.open_index == Some(index)),
                            );
                            let mut popup = egui::Popup::menu(&response)
                                .frame(menu_frame_for(self.ui_state.desktop_layout))
                                .style(menu_style);
                            if navigation.target == Some(index)
                                || (navigation.open_index.is_some()
                                    && navigation.open_index != Some(index)
                                    && response.hovered()
                                    && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO))
                            {
                                if navigation.target != Some(index) {
                                    navigation.forced_path.clear();
                                }
                                popup = popup.open_memory(Some(true.into()));
                                navigation.target = None;
                            }
                            if response.clicked() {
                                navigation.forced_path.clear();
                            }
                            if popup
                                .show(|ui| {
                                    self.draw_menu_items(ui, children, &navigation.forced_path)
                                })
                                .is_some()
                            {
                                showing = Some(index);
                            }
                            if desktop && index == 4 && self.ui_state.views.calendar {
                                ui.menu_button(self.tr("Calendar", "Календарь"), |ui| {
                                    if ui.button(self.tr("New event…", "Новое событие…")).clicked()
                                    {
                                        self.ui_state.views.new_event = true;
                                        ui.close();
                                    }
                                    if ui.button(self.tr("Close", "Закрыть")).clicked() {
                                        self.ui_state.views.calendar = false;
                                        ui.close();
                                    }
                                });
                            }
                            if index == 3
                                && (self.mode == Mode::Edit
                                    || self.show_stage_editor
                                    || desktop && self.mode == Mode::Reflow)
                            {
                                if desktop {
                                    let title =
                                        if self.mode == Mode::Reflow && !self.show_stage_editor {
                                            self.tr("Reflow", "Разбивка")
                                        } else {
                                            self.tr("Editor", "Редактор")
                                        };
                                    let hit = ui.add(
                                        egui::Button::new(RichText::new(title).size(12.))
                                            .corner_radius(0.),
                                    );
                                    egui::Popup::menu(&hit)
                                        .frame(menu_frame_for(true))
                                        .show(|ui| self.desktop_editor_menu(ui));
                                } else {
                                    ui.menu_button(self.tr("Insert", "Вставка"), |ui| {
                                        self.editor_insert_menu(ui)
                                    });
                                    ui.menu_button(
                                        self.tr("Arrange", "Расположение"),
                                        |ui| self.editor_arrange_menu(ui),
                                    );
                                }
                            }
                        }
                        if desktop {
                            return;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if Icon::Search
                                .button(
                                    ui,
                                    self.tr(
                                        "Find command · Ctrl+Shift+P",
                                        "Поиск команды · Ctrl+Shift+P",
                                    ),
                                )
                                .clicked()
                            {
                                navigation = MenuNavigation {
                                    palette: true,
                                    focus_query: true,
                                    ..Default::default()
                                };
                                self.ui_state.application_menu_open = true;
                                egui::Popup::close_all(ctx);
                            }
                            if ui
                                .button(self.tr(
                                    if self.ui_state.menu_pinned {
                                        "Unpin"
                                    } else {
                                        "Pin"
                                    },
                                    if self.ui_state.menu_pinned {
                                        "Открепить"
                                    } else {
                                        "Закрепить"
                                    },
                                ))
                                .clicked()
                            {
                                self.ui_state.menu_pinned = !self.ui_state.menu_pinned;
                                self.ui_state.application_menu_open = false;
                                egui::Popup::close_all(ctx);
                            }
                        });
                    });
                });
            if desktop && showing.is_some() && egui::Popup::is_any_open(ctx) {
                self.ui_state.application_menu_open = true;
            }
            if !navigation.palette {
                if !egui::Popup::is_any_open(ctx)
                    && panel.response.clicked_elsewhere()
                    && ctx.input(|i| {
                        i.pointer
                            .interact_pos()
                            .is_some_and(|p| p.y > panel.response.rect.bottom())
                    })
                {
                    self.ui_state.application_menu_open = false;
                }
                if desktop && showing.is_none() && navigation.open_index.is_some() {
                    self.ui_state.application_menu_open = false;
                }
                navigation.open_index = if egui::Popup::is_any_open(ctx) {
                    showing
                } else {
                    None
                };
            }
        }
        if navigation.palette && self.ui_state.application_menu_open {
            egui::Window::new(self.tr("Find command", "Поиск команды"))
                .id(egui::Id::new("command-palette-window"))
                .open(&mut open)
                .default_pos(egui::pos2(
                    (ctx.content_rect().width() - 610.).max(0.) * 0.5,
                    74.,
                ))
                .default_width(610.)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let palette_enter = !navigation.query.trim().is_empty()
                        && ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                        });
                    let palette_down = !navigation.query.trim().is_empty()
                        && ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                        });
                    let palette_up = !navigation.query.trim().is_empty()
                        && ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                        });
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut navigation.query)
                            .id(egui::Id::new("application-command-search"))
                            .hint_text(if desktop {
                                self.tr(
                                    "Find a command…   Ctrl+Shift+K",
                                    "Найти команду…   Ctrl+Shift+K",
                                )
                            } else {
                                self.tr(
                                    "Find a command…   Ctrl+Shift+P",
                                    "Найти команду…   Ctrl+Shift+P",
                                )
                            })
                            .desired_width(f32::INFINITY),
                    );
                    if navigation.focus_query {
                        response.request_focus();
                        navigation.focus_query = false;
                    }
                    if response.changed() {
                        navigation.selected = 0;
                    }
                    if navigation.query.trim().is_empty() {
                        ui.small(self.tr(
                            "Type a command name · ↑ ↓ to select · Enter to run",
                            "Введите название команды · ↑ ↓ для выбора · Enter для запуска",
                        ));
                    } else {
                        self.command_results(
                            ui,
                            &mut navigation,
                            palette_enter,
                            palette_down,
                            palette_up,
                        );
                    }
                });
        }
        if !open {
            self.ui_state.application_menu_open = false;
        }
        if !self.ui_state.application_menu_open {
            navigation = MenuNavigation::default();
        }
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(NAVIGATION), navigation));
    }

    fn draw_menu_items(&mut self, ui: &mut egui::Ui, items: &[Item], forced: &[String]) {
        menu_style(ui.style_mut());
        if self.ui_state.desktop_layout {
            desktop_menu_style(ui);
        }
        let preferences = items
            .first()
            .is_some_and(|entry| entry.english == "Account");
        if self.ui_state.desktop_layout {
            let first = items.first().map_or("", |e| e.english);
            ui.set_min_width(match first {
                "About Ekkya Studio" => 272.,
                "Restore" => 193.,
                "Ekkya Studio Support" => 267.,
                "Show" => 306.,
                "Grid View" => 178.,
                "Account" => 150.,
                "New Presentation" => 235.,
                "File…" => 345.,
                "Presentation…" => 206.,
                "Undo" => 272.,
                "Copy" => 278.,
                "Paste" => 315.,
                "New Slide" => 388.,
                "Audience" => 322.,
                "Clear All" => 207.,
                _ => 263.,
            });
        } else {
            ui.set_min_width(if preferences { 151. } else { 263. });
        }
        let indent = if self.ui_state.desktop_layout {
            "         "
        } else {
            "      "
        };
        for entry in items {
            let mut label = self.tr(entry.english, entry.russian).to_string();
            if entry.english == "Start Capture" {
                label = self.capture_button_text().into();
            }
            if self.ui_state.desktop_layout {
                if entry.english == "Active look" {
                    label = format!("{label} {}", self.active_look_title());
                }
                if entry.english == "Stage screen" {
                    label = format!("{label} {}", self.active_stage_title());
                }
                if matches!(entry.english, "Audience" | "Stage")
                    && matches!(entry.content, Content::Unavailable(..))
                {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("       {label}"))
                                .italics()
                                .strong()
                                .color(Color32::from_gray(202)),
                        )
                        .selectable(false),
                    );
                    continue;
                }
                if let Content::Action(action @ (Action::Audience | Action::Stage)) = entry.content
                    && self.menu_action_checked(action)
                {
                    label = self.tr("Disable", "Выключить").into();
                }
            }
            match &entry.content {
                Content::Separator => {
                    if self.ui_state.desktop_layout {
                        let start = ui.cursor().top();
                        let rect = ui.min_rect();
                        ui.painter().line_segment(
                            [
                                egui::pos2(rect.left() + 27., start),
                                egui::pos2(rect.right(), start),
                            ],
                            Stroke::new(1., Color32::from_gray(124)),
                        );
                        ui.add_space(1.);
                    } else {
                        ui.separator();
                    }
                }
                Content::Submenu(children) => {
                    let label = if entry.shortcut.is_empty() {
                        format!("{indent}{label}")
                    } else {
                        format!(
                            "{indent}{label}                             {}",
                            platform_shortcut(entry.shortcut)
                        )
                    };
                    if forced.first().is_some_and(|name| {
                        entry.english.eq_ignore_ascii_case(name) || entry.russian == name
                    }) {
                        let response = ui
                            .add(egui::Button::new(label).right_text(Icon::ChevronRight.text(13.)));
                        egui::Popup::from_response(&response)
                            .kind(egui::PopupKind::Menu)
                            .align(egui::RectAlign::RIGHT_START)
                            .frame(menu_frame_for(self.ui_state.desktop_layout))
                            .style(menu_style)
                            .layout(egui::Layout::top_down_justified(egui::Align::Min))
                            .show(|ui| {
                                self.draw_submenu(ui, entry.english, children, &forced[1..])
                            });
                    } else {
                        ui.menu_button(label, |ui| {
                            self.draw_submenu(ui, entry.english, children, &[])
                        });
                    }
                }
                Content::Unavailable(en, ru) => {
                    ui.add_enabled(
                        false,
                        egui::Button::new(format!("{indent}{label}")).right_text(entry.shortcut),
                    )
                    .on_disabled_hover_text(self.tr(en, ru));
                }
                Content::Action(action) => {
                    let enabled = self.menu_action_enabled(ui.ctx(), *action);
                    let desktop = self.ui_state.desktop_layout;
                    let checked = self.menu_action_checked(*action)
                        && (!desktop
                            || matches!(
                                action,
                                Action::ContinuousPlaylist
                                    | Action::StageOnly
                                    | Action::Grid
                                    | Action::Easy
                                    | Action::Table
                            ));
                    let label = if checked && !desktop {
                        format!("✓  {label}")
                    } else {
                        format!("{indent}{label}")
                    };
                    let shortcut = if preferences || (desktop && *action == Action::NewPlaylist) {
                        String::new()
                    } else {
                        self.menu_shortcut_label(ui.ctx(), *action, entry.shortcut)
                    };
                    let key_style = egui::FontId::proportional(12.);
                    let key_color = Color32::from_gray(if enabled { 202 } else { 177 });
                    let key_column = if items
                        .first()
                        .is_some_and(|item| item.english == "Ekkya Studio Support")
                    {
                        53.
                    } else {
                        106.
                    };
                    let align_key = desktop
                        && !shortcut.is_empty()
                        && ui
                            .painter()
                            .layout_no_wrap(label.clone(), key_style.clone(), Color32::WHITE)
                            .size()
                            .x
                            + key_column
                            + 10.
                            < ui.available_width()
                        && ui
                            .painter()
                            .layout_no_wrap(shortcut.clone(), key_style.clone(), key_color)
                            .size()
                            .x
                            <= key_column - 4.;
                    let mut button =
                        egui::Button::new(label).corner_radius(if desktop { 0. } else { 4. });
                    if !align_key {
                        button = button.right_text(shortcut.clone());
                    }
                    let response = ui.add_enabled(enabled, button);
                    if align_key {
                        ui.painter().text(
                            response.rect.right_center() - Vec2::new(key_column, 0.),
                            egui::Align2::LEFT_CENTER,
                            shortcut,
                            key_style,
                            key_color,
                        );
                    }
                    if checked && desktop {
                        let check = egui::Rect::from_min_size(
                            response.rect.min,
                            Vec2::splat(response.rect.height()),
                        );
                        ui.painter()
                            .rect_filled(check, 0., Color32::from_rgb(49, 110, 172));
                        let m = check.center();
                        ui.painter().line_segment(
                            [m + Vec2::new(-4., 0.), m + Vec2::new(-1., 3.)],
                            Stroke::new(1.8, Color32::WHITE),
                        );
                        ui.painter().line_segment(
                            [m + Vec2::new(-1., 3.), m + Vec2::new(5., -4.)],
                            Stroke::new(1.8, Color32::WHITE),
                        );
                    }
                    #[cfg(test)]
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            egui::Id::new(("menu-command-rect", format!("{action:?}"))),
                            response.rect,
                        );
                    });
                    if response.clicked() {
                        if preferences && *action == Action::Settings {
                            self.open_settings_page(settings::SettingsPage::General);
                        } else {
                            self.execute_menu_action(ui.ctx(), *action);
                        }
                        self.ui_state.application_menu_open = false;
                        ui.close();
                    }
                }
            }
        }
        if self.ui_state.desktop_layout {
            desktop_menu_divider(ui);
        }
    }

    fn command_results(
        &mut self,
        ui: &mut egui::Ui,
        navigation: &mut MenuNavigation,
        enter: bool,
        down: bool,
        up: bool,
    ) {
        let matches = command_matches(&navigation.query, self.workspace.language == "ru");
        if matches.is_empty() {
            ui.label(self.tr("No commands found", "Команды не найдены"));
            return;
        }
        navigation.selected = navigation.selected.min(matches.len() - 1);
        if down {
            navigation.selected = (navigation.selected + 1) % matches.len();
        }
        if up {
            navigation.selected = (navigation.selected + matches.len() - 1) % matches.len();
        }
        egui::ScrollArea::vertical()
            .max_height(330.)
            .show(ui, |ui| {
                for (index, (path, entry)) in matches.iter().enumerate() {
                    let Content::Action(action) = entry.content else {
                        continue;
                    };
                    let enabled = self.menu_action_enabled(ui.ctx(), action);
                    let response = ui.add_enabled(
                        enabled,
                        egui::Button::new(path)
                            .selected(index == navigation.selected)
                            .right_text(self.menu_shortcut_label(ui.ctx(), action, entry.shortcut)),
                    );
                    if index == navigation.selected && (up || down) {
                        response.scroll_to_me(None);
                    }
                    if index == navigation.selected && enter && enabled || response.clicked() {
                        self.execute_menu_action(ui.ctx(), action);
                        self.ui_state.application_menu_open = false;
                    }
                }
            });
    }

    pub(crate) fn menu_action_enabled(&self, ctx: &egui::Context, action: Action) -> bool {
        use Action::*;
        if let Some(enabled) = self.stage_menu_action_enabled(ctx, action) {
            return enabled;
        }
        if let Some(enabled) = self.media_menu_action_enabled(action) {
            return enabled;
        }
        let slide = self.slide().is_some();
        let object = self.mode == Mode::Edit
            && self
                .selected_object
                .and_then(|index| self.slide()?.objects.get(index))
                .is_some();
        let deletable = object
            || (self.mode == Mode::Show
                && self
                    .selected()
                    .is_some_and(|p| self.selected_slide_indices().len() < p.slides.len()));
        match action {
            MenuBar => !self.ui_state.desktop_layout,
            Edit | Reflow if self.ui_state.desktop_layout => slide,
            Bible => self.workspace.settings.church_tools,
            MatchStyle => self.selected_text().is_some() && self.clipboard_text(ctx).is_some(),
            NextBackground | PreviousBackground => {
                self.client.connected()
                    && self
                        .background_step(if action == NextBackground { 1 } else { -1 })
                        .is_some()
            }
            ShowAnnouncement => self
                .client
                .snapshot()
                .state
                .overlays
                .get(&Layer::Announcements)
                .is_some_and(|v| !v.is_empty()),
            StageOnly => self.client.connected(),
            Print | ExportSlides => slide,
            ExportPlaylist => {
                matches!(&self.ui_state.library_scope,LibraryScope::Playlist(id)if self.workspace.playlists.iter().any(|p|&p.id==id))
            }
            CaptureToggle => self.can_toggle_capture(),
            Maximize => !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
            Restore => ctx.input(|i| {
                i.viewport().maximized.unwrap_or(false) || i.viewport().minimized.unwrap_or(false)
            }),
            Undo => !self.undo.is_empty(),
            Redo => !self.redo.is_empty(),
            Delete => slide && deletable,
            Cut => slide && deletable && (self.mode != Mode::Edit || object),
            Copy => slide && (self.mode != Mode::Edit || object),
            Duplicate
            | ExportPresentation
            | ExportText
            | ExportPng
            | NewSlide
            | Themes
            | Arrangements
            | Properties
            | DuplicatePresentation => slide,
            ExportBundle => {
                slide
                    && self
                        .selected()
                        .is_some_and(|presentation| presentation.category != "Theme")
            }
            ExportTheme => {
                slide
                    && self
                        .selected()
                        .is_some_and(|presentation| presentation.category == "Theme")
            }
            Paste if self.mode == Mode::Edit => slide && Self::editor_has_clipboard(ctx),
            Paste => {
                slide
                    && ctx
                        .data(|data| data.get_temp::<Clipboard>(egui::Id::new(CLIPBOARD)))
                        .is_some()
            }
            CopyStyle => {
                self.selected_text().is_some()
                    && (self.mode != Mode::Edit || self.editor_selection(ctx).len() <= 1)
            }
            PasteStyle => {
                (self.mode != Mode::Edit || self.editor_selection(ctx).len() <= 1)
                    && self.selected_text().is_some()
                    && ctx
                        .data(|data| {
                            data.get_temp::<presenter_core::RichText>(egui::Id::new(TEXT_STYLE))
                        })
                        .is_some()
            }
            Deselect => {
                self.selected_object.is_some()
                    || self
                        .selected()
                        .is_some_and(|p| self.ui_state.slide_selection.active(&p.id))
            }
            SelectAll => match self.mode {
                Mode::Edit => self.slide().is_some_and(|slide| !slide.objects.is_empty()),
                Mode::Show => slide,
                Mode::Reflow => false,
            },
            NewSection => {
                matches!(&self.ui_state.library_scope, LibraryScope::Playlist(id) if self.workspace.playlists.iter().any(|playlist| &playlist.id == id))
            }
            Take if self.show_bible => self.can_take_bible(),
            Next | Previous if self.show_bible => !self.bible_results.is_empty(),
            Take => slide && self.client.connected(),
            Next | Previous => self.client.connected() && !self.play_order().is_empty(),
            ShowLive => self.client.snapshot().state.current.is_some(),
            Reveal => self.selected().is_some(),
            Save => self.storage_error.is_none() && self.store.is_some(),
            Audience | Stage | ClearAll | Clear(_) | ClearGroup | ClearAudio => {
                self.client.snapshot().connected
            }
            _ => true,
        }
    }

    pub(crate) fn clear_shortcut(&self, ctx: &egui::Context) -> String {
        self.menu_shortcut_label(ctx, Action::ClearGroup, "F1")
    }
    fn menu_action_checked(&self, action: Action) -> bool {
        use Action::*;
        match action {
            Show => self.mode == Mode::Show,
            Edit => self.mode == Mode::Edit,
            Reflow => self.mode == Mode::Reflow,
            Grid => self.ui_state.grid_mode == GridMode::Grid,
            Easy => self.ui_state.grid_mode == GridMode::Easy,
            Table => self.ui_state.grid_mode == GridMode::Table,
            MediaBin => self.ui_state.media_visible,
            MenuBar => self.ui_state.menu_pinned,
            StageOnly => self.client.snapshot().state.stage_only,
            ContinuousPlaylist => self.ui_state.continuous_playlist,
            AudioPanel => self.ui_state.show_control == ShowControl::Audio,
            StagePanel => self.ui_state.show_control == ShowControl::Stage,
            TimerPanel => self.ui_state.show_control == ShowControl::Timers,
            MessagePanel => self.ui_state.show_control == ShowControl::Messages,
            PropPanel => self.ui_state.show_control == ShowControl::Props,
            MacroPanel => self.ui_state.show_control == ShowControl::Macros,
            Audience | Stage => {
                let role = if action == Audience {
                    ScreenRole::Audience
                } else {
                    ScreenRole::Stage
                };
                self.client
                    .snapshot()
                    .state
                    .outputs
                    .iter()
                    .any(|output| output.role == role && output.enabled)
            }
            _ => false,
        }
    }

    pub(crate) fn selected_text(&self) -> Option<&presenter_core::RichText> {
        let slide = self.slide()?;
        let object = self
            .selected_object
            .and_then(|index| slide.objects.get(index))
            .or_else(|| {
                slide
                    .objects
                    .iter()
                    .find(|object| matches!(object.content, ObjectContent::Text { .. }))
            })?;
        if let ObjectContent::Text { text } = &object.content {
            Some(text)
        } else {
            None
        }
    }

    pub(crate) fn execute_menu_action(&mut self, ctx: &egui::Context, action: Action) {
        use Action::*;
        if let Some(enabled) = self.stage_menu_action_enabled(ctx, action) {
            if enabled {
                self.stage_editor_action(ctx, action);
            }
            return;
        }
        if let Some(enabled) = self.media_menu_action_enabled(action) {
            if enabled {
                self.execute_media_menu_action(action);
            }
            return;
        }
        if !self.menu_action_enabled(ctx, action) {
            return;
        }
        match action {
            About => {
                self.ui_state.about_open = true;
                self.ui_state.activate_tool = Some("about");
            }
            Settings => self.open_preferences_window(),
            SettingsSection(page) => self.open_settings_page(page),
            CheckUpdates => self.open_update_window(),
            KeyboardMappings => self.open_keyboard_mapping_editor(ctx),
            TestPatterns => self.open_test_patterns(),
            Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            NewPresentation => self.begin_presentation(),
            NewLibrary => self.library_create_library(),
            NewPlaylist => self.library_create_playlist(),
            ImportClipboard => {
                self.ui_state.clipboard_import = Some(String::new());
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            ImportPpt | ImportPptImages => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PowerPoint", &["pptx"])
                    .pick_file()
                {
                    if action == ImportPptImages {
                        self.import_pptx_images(&path);
                    } else {
                        self.import_powerpoint(&path);
                    }
                }
            }
            ExportSlides if self.ui_state.desktop_layout => self.start_export_images(),
            ExportPlaylist | ExportThemes | ExportLegacy | ExportSlides => {
                self.file_menu_export(action)
            }
            MatchStyle => self.paste_matching_style(ctx),
            NextBackground | PreviousBackground => {
                if let Some(asset) =
                    self.background_step(if action == NextBackground { 1 } else { -1 })
                {
                    self.take_media(&asset);
                }
            }
            StageOnly => self.client.command(Command::SetStageOnly {
                enabled: !self.client.snapshot().state.stage_only,
            }),
            Timecode => {
                self.ui_state.views.timecode = true;
                self.ui_state.activate_tool = Some("timecode");
            }
            Calendar => {
                self.ui_state.views.calendar = true;
                self.ui_state.activate_tool = Some("calendar");
            }
            Planning => self.ui_state.views.planning = true,
            CuePalette => self.ui_state.views.actions = true,
            ContentBrowser => {
                self.ui_state.media_visible = true;
                self.media_ui.source = media::MediaSource::Catalog;
            }
            FeatureCatalog => {
                if open::that_detached(crate::online::FEATURES).is_err() {
                    self.notify(
                        self.tr(
                            "Could not open the feature catalog.",
                            "Не удалось открыть каталог возможностей.",
                        )
                        .into(),
                        true,
                    );
                }
            }
            Samples => self.add_sample_content(),
            FindPointer => self.ui_state.views.pointer = Some(std::time::Instant::now()),
            Support | Guide | Status | ReportIssue | Feedback | WhatsNew | ReleaseNotes
            | Training => {
                self.ui_state.views.help = Some(match action {
                    Support => 0,
                    Guide => 1,
                    Status => 2,
                    ReportIssue => 3,
                    Feedback => 4,
                    WhatsNew => 5,
                    Training => 7,
                    _ => 6,
                })
            }
            CaptureSettings => self.open_capture_settings(),
            CaptureToggle => self.toggle_capture(ctx),
            NewSection => {
                if let LibraryScope::Playlist(id) = &self.ui_state.library_scope {
                    let id = id.clone();
                    let position = self
                        .workspace
                        .playlists
                        .iter()
                        .find(|playlist| playlist.id == id)
                        .map_or(0, |playlist| playlist.presentation_ids.len());
                    self.open_playlist_section_editor(&id, None, position);
                }
            }
            NewSlide => self.add_slide(),
            ImportFile => self.import(),
            ImportWorkspace => self.import_workspace(),
            ImportProfile => self.import_profile(),
            ImportMedia => self.add_media(),
            ImportText => self.import_text_dialog(),
            OpenBundle => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Ekkya Studio", &["presenter"])
                    .pick_file()
                {
                    self.open_bundle(path);
                }
            }
            ExportPresentation | ExportTheme => self.export(),
            ExportBundle => self.export_native_bundle(),
            Print => self.ui_state.views.print.open = true,
            ExportPng => self.export_png(),
            SaveBundle => self.save_bundle(),
            ExportText => {
                if let Some(presentation) = self.selected() {
                    let contents = presentation
                        .slides
                        .iter()
                        .map(Slide::plain_text)
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Text", &["txt"])
                        .set_file_name(format!("{}.txt", presentation.name))
                        .save_file()
                    {
                        match presenter_store::atomic_write(&path, contents.as_bytes()) {
                            Ok(()) => {
                                self.status = self.tr("Text exported", "Текст экспортирован").into()
                            }
                            Err(error) => self.status = error.to_string(),
                        }
                    }
                }
            }
            Sources => self.features.show_sources = true,
            ImportReport => self.features.show_import_report = true,
            Save => self.save(),
            Undo => self.undo(),
            Redo => self.redo(),
            Copy | Cut => {
                if self.mode == Mode::Edit && self.selected_object.is_some() {
                    self.editor_copy(ctx);
                } else {
                    self.menu_copy(ctx);
                }
                if action == Cut {
                    self.menu_delete(ctx);
                }
            }
            Paste => {
                if self.mode == Mode::Edit && Self::editor_has_clipboard(ctx) {
                    self.editor_paste(ctx);
                } else {
                    self.menu_paste(ctx);
                }
            }
            Duplicate => {
                if self.mode == Mode::Edit && self.selected_object.is_some() {
                    self.editor_selected_action(
                        crate::editor::commands::ObjectAction::Duplicate,
                        ctx,
                    );
                } else if self.mode == Mode::Show {
                    self.insert_slide_copies(self.selected_slides());
                } else {
                    self.duplicate_slide(self.selected_slide);
                }
            }
            Delete => self.menu_delete(ctx),
            Deselect => {
                self.selected_object = None;
                self.ui_state.slide_selection.clear();
            }
            SelectAll => {
                if self.mode == Mode::Edit {
                    self.editor_select_all(ctx);
                } else {
                    self.select_all_slides();
                }
            }
            CopyStyle => {
                if let Some(text) = self.selected_text() {
                    ctx.data_mut(|data| data.insert_temp(egui::Id::new(TEXT_STYLE), text.clone()));
                }
            }
            PasteStyle => {
                if let Some(style) = ctx.data(|data| {
                    data.get_temp::<presenter_core::RichText>(egui::Id::new(TEXT_STYLE))
                }) {
                    let index = self.selected_object.or_else(|| {
                        self.slide()?
                            .objects
                            .iter()
                            .position(|object| matches!(object.content, ObjectContent::Text { .. }))
                    });
                    if let Some(index) = index {
                        self.checkpoint();
                        if let ObjectContent::Text { text } = &mut self.workspace.presentations
                            [self.selected_presentation]
                            .slides[self.selected_slide]
                            .objects[index]
                            .content
                        {
                            let original_text = std::mem::take(&mut text.text);
                            *text = style;
                            text.text = original_text;
                            text.spans.clear();
                        }
                    }
                }
            }
            Find if self.show_bible => self.ui_state.bible_view.focus_keyword(),
            Find => {
                self.ui_state.search_open = true;
                self.ui_state.search_focus = true;
                self.ui_state.activate_tool = Some("search");
            }
            Take if self.show_bible => self.bible_command(None),
            Next | Previous if self.show_bible => self.bible_command(Some(action == Next)),
            Take => self.take(self.selected_slide),
            Next => self.next(1),
            Previous => self.next(-1),
            ClearAll => self.client.command(Command::Clear { layer: None }),
            Clear(layer) => self.client.command(Command::Clear { layer: Some(layer) }),
            ClearAudio => self.client.command(Command::ClearAudio),
            ClearGroup if self.ui_state.desktop_layout => {
                self.ui_state.remember_group();
                if let Some(g) = self.ui_state.clear_groups.first() {
                    self.client.command(g.command());
                }
            }
            ClearGroup => self.clear_selected_layers(),
            ClearGroupSettings => {
                ctx.data_mut(|data| {
                    data.insert_temp(egui::Id::new("clear-group-menu-settings"), true)
                });
            }
            ShowLive | ShowAnnouncement => {
                let live = self.client.snapshot().state;
                let slide = if action == ShowLive {
                    live.current
                } else {
                    live.overlays
                        .get(&Layer::Announcements)
                        .and_then(|v| v.first())
                        .cloned()
                };
                if let Some(slide) = slide
                    && let Some((presentation, selected)) =
                        self.workspace.presentations.iter().enumerate().find_map(
                            |(index, presentation)| {
                                presentation
                                    .slides
                                    .iter()
                                    .position(|candidate| candidate.id == slide.id)
                                    .map(|selected| (index, selected))
                            },
                        )
                {
                    self.select_document(presentation);
                    self.selected_slide = selected;
                    self.reveal_current_library();
                    self.ui_state.grid_reveal_slide = Some(slide.id);
                    self.mode = Mode::Show;
                }
            }
            Reveal => self.reveal_current_library(),
            Arrangements => self.show_arrangements = true,
            Themes => self.show_theme_picker = true,
            ThemeEditor => self.open_theme_editor(),
            PropsEditor => self.open_overlay_editor(Layer::Props),
            MaskEditor if self.ui_state.desktop_layout => self.open_studio_overlay("Mask"),
            MaskEditor => self.open_overlay_editor(Layer::Mask),
            AnnouncementEditor => self.open_overlay_editor(Layer::Announcements),
            Properties => self.open_presentation_properties(self.selected_presentation),
            DuplicatePresentation => self.duplicate_presentation(self.selected_presentation),
            TextTools => self.ui_state.text_tools_open = true,
            Show | Edit | Reflow => self.switch_main_mode(
                ctx,
                match action {
                    Edit => Mode::Edit,
                    Reflow => Mode::Reflow,
                    _ => Mode::Show,
                },
            ),
            Bible => self.open_bible_view(ctx),
            StageEditor => self.show_stage_editor = true,
            Automation => self.show_automation = true,
            Looks => self.open_audience_looks(),
            Screens => self.open_screen_configuration(),
            Audience => self.toggle_output(ScreenRole::Audience),
            Stage => self.toggle_output(ScreenRole::Stage),
            MediaBin => self.ui_state.media_visible = !self.ui_state.media_visible,
            MenuBar => {
                if !self.ui_state.desktop_layout {
                    self.ui_state.menu_pinned = !self.ui_state.menu_pinned;
                }
            }
            ContinuousPlaylist => {
                self.ui_state.continuous_playlist = !self.ui_state.continuous_playlist
            }
            Grid => self.ui_state.grid_mode = GridMode::Grid,
            Easy => self.ui_state.grid_mode = GridMode::Easy,
            Table => self.ui_state.grid_mode = GridMode::Table,
            AudioPanel | StagePanel | TimerPanel | MessagePanel | PropPanel | MacroPanel => {
                self.ui_state.show_control = match action {
                    StagePanel => ShowControl::Stage,
                    TimerPanel => ShowControl::Timers,
                    MessagePanel => ShowControl::Messages,
                    PropPanel => ShowControl::Props,
                    MacroPanel => ShowControl::Macros,
                    _ => ShowControl::Audio,
                }
            }
            Preview => {
                ctx.data_mut(|data| {
                    data.insert_temp(egui::Id::new("application-preview-selector"), true);
                });
            }
            Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Maximize => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)),
            Restore => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            }
            Welcome => self.show_welcome = true,
            Shortcuts => self.ui_state.help_open = true,
        }
    }

    fn import_text_dialog(&mut self) {
        if self.storage_error.is_some() {
            self.status = self.storage_error.clone().unwrap_or_default();
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("UTF-8 text", &["txt"])
            .pick_file()
        else {
            return;
        };
        self.import_text_path(&path);
    }
    pub(crate) fn import_text_path(&mut self, path: &std::path::Path) {
        let result = (|| -> Result<Presentation, String> {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|error| error.to_string())?
                .take(4 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            if bytes.len() > 4 * 1024 * 1024 {
                return Err(self
                    .tr("Text file exceeds 4 MiB", "Текстовый файл превышает 4 МиБ")
                    .into());
            }
            let text = std::str::from_utf8(&bytes).map_err(|_| {
                self.tr(
                    "Text import requires UTF-8",
                    "Для импорта нужен текст в UTF-8",
                )
                .to_owned()
            })?;
            presentation_from_text_with_options(
                text,
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("Text"),
                self.workspace.language == "ru",
                &self.workspace.settings,
            )
        })();
        match result {
            Ok(presentation) => {
                let mut candidate = self.workspace.clone();
                candidate.presentations.push(presentation.clone());
                if let Err(error) = candidate.validate() {
                    self.status = error;
                    return;
                }
                self.checkpoint();
                self.workspace.presentations.push(presentation);
                self.reveal_added_presentation(self.workspace.presentations.len() - 1, false);
                self.status = self
                    .tr(
                        "Text imported; blank lines separate slides",
                        "Текст импортирован; пустые строки разделяют слайды",
                    )
                    .into();
            }
            Err(error) => self.status = error,
        }
    }

    fn application_menu_dialogs(&mut self, ctx: &egui::Context) {
        self.update_notice(ctx);
        self.creation_dialog(ctx);
        self.clipboard_import_dialog(ctx);
        self.clear_groups_dialog(ctx);
        self.capture_dialog(ctx);
        self.view_tool_dialogs(ctx);
        let id = egui::Id::new("application-preview-selector");
        let mut open = ctx.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
        if open {
            egui::Window::new(self.tr("Preview output", "Экран предпросмотра"))
                .id(id)
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    if self.workspace.outputs.is_empty() {
                        ui.label(self.tr("No configured outputs", "Нет настроенных экранов"));
                    }
                    for output in &self.workspace.outputs {
                        ui.selectable_value(
                            &mut self.ui_state.preview_output,
                            output.id.clone(),
                            &output.name,
                        );
                    }
                });
            ctx.data_mut(|data| data.insert_temp(id, open));
        }
    }

    pub(crate) fn has_slide_clipboard(&self, ctx: &egui::Context) -> bool {
        ctx.data(|d| {
            matches!(
                d.get_temp::<Clipboard>(egui::Id::new(CLIPBOARD)),
                Some(Clipboard::Slides(_))
            )
        })
    }
    pub(crate) fn menu_copy(&self, ctx: &egui::Context) {
        let Some(slide) = self.slide() else {
            return;
        };
        let clipboard = if self.mode == Mode::Edit {
            self.selected_object
                .and_then(|index| slide.objects.get(index))
                .cloned()
                .map(Box::new)
                .map(Clipboard::Object)
        } else {
            None
        }
        .unwrap_or_else(|| Clipboard::Slides(self.selected_slides()));
        let text = match &clipboard {
            Clipboard::Slides(slides) => slides
                .iter()
                .map(Slide::plain_text)
                .collect::<Vec<_>>()
                .join("\n\n"),
            Clipboard::Object(object) => match &object.content {
                ObjectContent::Text { text } => text.text.clone(),
                _ => object.name.clone(),
            },
        };
        ctx.copy_text(text);
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(CLIPBOARD), clipboard));
    }
    pub(crate) fn menu_paste(&mut self, ctx: &egui::Context) {
        let Some(clipboard) = ctx.data(|data| data.get_temp::<Clipboard>(egui::Id::new(CLIPBOARD)))
        else {
            return;
        };
        match clipboard {
            Clipboard::Slides(slides) => self.insert_slide_copies(slides),
            Clipboard::Object(mut object) => {
                self.checkpoint();
                object.renew_id();
                object.rect.x += 20.;
                object.rect.y += 20.;
                let slide = &mut self.workspace.presentations[self.selected_presentation].slides
                    [self.selected_slide];
                slide.objects.push(*object);
                self.selected_object = Some(slide.objects.len() - 1);
            }
        }
        self.features.playback_selection = None;
    }
    fn menu_delete(&mut self, ctx: &egui::Context) {
        let object = (self.mode == Mode::Edit)
            .then_some(self.selected_object)
            .flatten();
        if object.is_some() {
            self.editor_selected_action(crate::editor::commands::ObjectAction::Delete, ctx);
            return;
        }
        self.delete_selected_slides();
    }
}
#[cfg(test)]
fn presentation_from_text(source: &str, name: &str, russian: bool) -> Result<Presentation, String> {
    presentation_from_text_with_options(source, name, russian, &StudioSettings::default())
}
fn presentation_from_text_with_options(
    source: &str,
    name: &str,
    russian: bool,
    settings: &StudioSettings,
) -> Result<Presentation, String> {
    let source = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut paragraphs = Vec::new();
    let mut lines = Vec::new();
    for line in source.lines() {
        if line.trim().is_empty() {
            if settings.import_empty_lines && !lines.is_empty() {
                paragraphs.push(lines.join("\n"));
                lines.clear();
            }
        } else {
            lines.push(line);
            if settings.import_lines > 0 && lines.len() >= usize::from(settings.import_lines) {
                paragraphs.push(lines.join("\n"));
                lines.clear();
            }
        }
    }
    if !lines.is_empty() {
        paragraphs.push(lines.join("\n"));
    }
    if paragraphs.is_empty() {
        return Err(if russian {
            "Файл не содержит текста"
        } else {
            "The file has no text"
        }
        .into());
    }
    if paragraphs.len() > 4096 {
        return Err(if russian {
            "Текст содержит более 4096 слайдов"
        } else {
            "Text contains more than 4096 slides"
        }
        .into());
    }
    Ok(Presentation {
        copyright: Default::default(),
        announcement: false,
        id: new_id(),
        name: name.into(),
        category: "Presentation".into(),
        slides: paragraphs
            .iter()
            .enumerate()
            .map(|(index, text)| {
                Slide::text(
                    &format!("{} {}", if russian { "Слайд" } else { "Slide" }, index + 1),
                    text,
                    "",
                )
            })
            .collect(),
        arrangements: vec![],
        selected_arrangement: None,
        source_path: None,
    })
}

fn platform_shortcut(shortcut: &str) -> String {
    if cfg!(target_os = "macos") {
        shortcut.replace("Ctrl", "⌘").replace("Alt", "⌥")
    } else {
        shortcut.into()
    }
}
fn command_matches(query: &str, russian: bool) -> Vec<(String, Item)> {
    fn collect(
        items: &[Item],
        parent: &str,
        query: &str,
        russian: bool,
        output: &mut Vec<(String, Item)>,
    ) {
        for entry in items {
            let label = if russian {
                entry.russian
            } else {
                entry.english
            };
            let path = if parent.is_empty() {
                label.to_owned()
            } else {
                format!("{parent} › {label}")
            };
            match &entry.content {
                Content::Submenu(children) => collect(children, &path, query, russian, output),
                Content::Action(_)
                    if path.to_lowercase().contains(query)
                        || entry.english.to_lowercase().contains(query)
                        || entry.russian.to_lowercase().contains(query) =>
                {
                    output.push((path, entry.clone()))
                }
                _ => {}
            }
        }
    }
    let mut output = vec![];
    collect(&menus(), "", &query.to_lowercase(), russian, &mut output);
    let mut extras = Vec::new();
    collect(
        &desktop::sections(),
        "",
        &query.to_lowercase(),
        russian,
        &mut extras,
    );
    for (path, item) in extras {
        if let Content::Action(action) = item.content
            && !output
                .iter()
                .any(|(_, old)| matches!(old.content,Content::Action(a) if a==action))
        {
            output.push((path, item));
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(app: &mut App, context: &egui::Context, events: Vec<egui::Event>) {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280., 720.),
                )),
                events,
                ..Default::default()
            },
            |ui| app.top(ui),
        );
        output.textures_delta.clear();
    }
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn click(app: &mut App, context: &egui::Context, action: Action) {
        let rect = context
            .data(|data| {
                data.get_temp::<egui::Rect>(egui::Id::new((
                    "menu-command-rect",
                    format!("{action:?}"),
                )))
            })
            .expect("menu command must be visible");
        let pos = rect.center();
        frame(
            app,
            context,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            app,
            context,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    #[test]
    fn desktop_menu_routes_clicks_and_keeps_dialog_state_separate() {
        for language in ["en", "ru"] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = egui::Context::default();
            let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
            app.ui_state.desktop_layout = true;
            app.workspace = crate::startup::blank("Live", language);
            assert!(!app.menu_action_enabled(&ctx, Action::Edit));
            assert!(!app.menu_action_enabled(&ctx, Action::Reflow));
            app.open_application_menu(&ctx, "File");
            for _ in 0..4 {
                frame(&mut app, &ctx, vec![]);
            }
            click(&mut app, &ctx, Action::NewPresentation);
            assert!(app.ui_state.new_document.take().is_some());
            assert!(app.workspace.presentations.is_empty());
            app.open_application_menu(&ctx, "View/Slide View");
            for _ in 0..4 {
                frame(&mut app, &ctx, vec![]);
            }
            click(&mut app, &ctx, Action::Table);
            assert!(app.ui_state.grid_mode == GridMode::Table);
            assert!(!app.ui_state.application_menu_open);
            app.open_application_menu(&ctx, "Help");
            for _ in 0..4 {
                frame(&mut app, &ctx, vec![]);
            }
            click(&mut app, &ctx, Action::Guide);
            assert_eq!(app.ui_state.views.help, Some(1));
            assert!(app.workspace.presentations.is_empty());
        }
    }
    #[test]
    fn native_menu_labels_exclude_third_party_product_names() {
        fn inspect(items: &[Item]) {
            for item in items {
                let mut labels = vec![item.english, item.russian, item.shortcut];
                match &item.content {
                    Content::Submenu(children) => inspect(children),
                    Content::Unavailable(en, ru) => labels.extend([*en, *ru]),
                    _ => {}
                }
                for label in labels {
                    let lower = label.to_lowercase();
                    assert!(
                        ![
                            "propresenter",
                            "procontent",
                            "prodisplay",
                            "prores",
                            "renewed vision"
                        ]
                        .iter()
                        .any(|name| lower.contains(name)),
                        "{label}"
                    );
                }
            }
        }
        inspect(&desktop::menu_bar());
        inspect(&menus());
    }
    #[test]
    fn desktop_view_window_and_help_have_their_own_routes() {
        let sections = desktop::sections();
        assert_eq!(
            sections.iter().map(|m| m.russian).collect::<Vec<_>>(),
            [
                "Файл",
                "Правка",
                "Презентация",
                "Экраны",
                "Вид",
                "Окно",
                "Справка"
            ]
        );
        let Content::Submenu(items) = &sections[5].content else {
            panic!()
        };
        assert_eq!(
            items
                .iter()
                .map(|item| item.russian)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>(),
            [
                "Восстановить",
                "Свернуть",
                "Развернуть",
                "Новый вывод в окне"
            ]
        );
        let Content::Submenu(items) = &sections[6].content else {
            panic!()
        };
        assert_eq!(items.last().unwrap().shortcut, "Alt+M");
        let commands = items
            .iter()
            .filter_map(|i| match i.content {
                Content::Action(action) => Some(action),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            commands,
            [
                Action::Support,
                Action::Guide,
                Action::FeatureCatalog,
                Action::Training,
                Action::Samples,
                Action::Status,
                Action::ReportIssue,
                Action::Feedback,
                Action::WhatsNew,
                Action::ReleaseNotes,
                Action::FindPointer,
            ]
        );
        assert_eq!(items[2].russian, "Все возможности ↗");
        assert_eq!(items[2].english, "All features ↗");
    }
    #[test]
    fn nested_file_menu_pointer_creates_real_presentation_in_both_languages() {
        for language in ["en", "ru"] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = App::open(
                &context,
                directory.path().to_owned(),
                0,
                true,
                None,
                false,
                false,
            );
            app.workspace.language = language.into();
            let count = app.workspace.presentations.len();
            app.open_application_menu(&context, "File/New");
            for _ in 0..3 {
                frame(&mut app, &context, vec![]);
            }
            click(&mut app, &context, Action::NewPresentation);
            assert_eq!(app.workspace.presentations.len(), count + 1);
            assert_eq!(app.selected_presentation, count);
            assert!(app.dirty);
            assert!(!app.ui_state.application_menu_open);
            app.undo();
            assert_eq!(app.workspace.presentations.len(), count);
        }
    }

    #[test]
    fn palette_keyboard_search_invokes_the_same_real_command_in_both_languages() {
        for (language, query) in [("en", "New › Playlist"), ("ru", "Создать › Плейлист")]
        {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = App::open(
                &context,
                directory.path().to_owned(),
                0,
                true,
                None,
                false,
                false,
            );
            app.workspace.language = language.into();
            let count = app.workspace.playlists.len();
            frame(
                &mut app,
                &context,
                vec![key(
                    egui::Key::P,
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                )],
            );
            assert!(app.ui_state.application_menu_open);
            frame(&mut app, &context, vec![egui::Event::Text(query.into())]);
            frame(
                &mut app,
                &context,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            assert_eq!(
                app.workspace.playlists.len(),
                count + 1,
                "{language} command must run"
            );
            assert!(matches!(
                app.ui_state.library_scope,
                LibraryScope::Playlist(_)
            ));
            assert!(!app.ui_state.application_menu_open);
        }
    }

    #[test]
    fn menu_states_and_clipboard_preserve_ids_history_and_final_slide() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().to_owned(),
            0,
            true,
            None,
            false,
            false,
        );
        app.mode = Mode::Show;
        assert!(!app.menu_action_enabled(&context, Action::Undo));
        assert!(!app.menu_action_enabled(&context, Action::Paste));
        assert!(app.menu_action_checked(Action::Show));
        assert!(!app.menu_action_checked(Action::Edit));
        let original = app.workspace.clone();
        let original_slide = app.slide().unwrap().clone();
        app.execute_menu_action(&context, Action::Copy);
        assert_eq!(
            serde_json::to_value(&app.workspace).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        assert!(app.menu_action_enabled(&context, Action::Paste));
        app.execute_menu_action(&context, Action::Paste);
        let pasted = app.slide().unwrap();
        assert_ne!(pasted.id, original_slide.id);
        assert_eq!(pasted.plain_text(), original_slide.plain_text());
        for (new, old) in pasted.objects.iter().zip(&original_slide.objects) {
            assert_ne!(new.id, old.id);
        }
        assert_eq!(app.undo.len(), 1);
        app.execute_menu_action(&context, Action::Undo);
        assert_eq!(
            serde_json::to_value(&app.workspace).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        app.workspace.presentations[app.selected_presentation]
            .slides
            .truncate(1);
        app.selected_slide = 0;
        assert!(!app.menu_action_enabled(&context, Action::Delete));
        assert!(!app.menu_action_enabled(&context, Action::Cut));
        let original = app.workspace.clone();
        app.execute_menu_action(&context, Action::Delete);
        assert_eq!(
            serde_json::to_value(&app.workspace).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        assert!(
            !app.menu_action_enabled(&context, Action::ClearAll),
            "offline output commands must be disabled"
        );
    }

    #[test]
    fn shortcuts_route_modes_and_context_commands_without_changing_the_document() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().to_owned(),
            0,
            true,
            None,
            false,
            false,
        );
        let original = app.workspace.clone();
        frame(
            &mut app,
            &context,
            vec![key(egui::Key::Num2, egui::Modifiers::COMMAND)],
        );
        assert!(app.mode == Mode::Edit);
        frame(
            &mut app,
            &context,
            vec![key(egui::Key::Num3, egui::Modifiers::COMMAND)],
        );
        assert!(app.mode == Mode::Reflow);
        frame(
            &mut app,
            &context,
            vec![key(egui::Key::F, egui::Modifiers::ALT)],
        );
        assert!(app.ui_state.application_menu_open);
        assert!(egui::Popup::is_any_open(&context));
        frame(
            &mut app,
            &context,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame(
            &mut app,
            &context,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(!app.ui_state.application_menu_open);
        assert_eq!(
            serde_json::to_value(&app.workspace).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
    }

    #[test]
    fn text_import_handles_bom_crlf_cyrillic_and_refuses_empty_or_oversized_slide_lists() {
        let document = presentation_from_text(
            "\u{feff}Первая строка\r\nВторая строка\r\n\r\nThird slide\r\n",
            "Песня",
            true,
        )
        .unwrap();
        assert_eq!(document.slides.len(), 2);
        assert_eq!(
            document.slides[0].plain_text(),
            "Первая строка\nВторая строка"
        );
        assert_eq!(document.slides[1].plain_text(), "Third slide");
        assert_eq!(document.slides[0].name, "Слайд 1");
        assert_ne!(document.slides[0].id, document.slides[1].id);
        assert!(presentation_from_text(" \r\n\r\n", "Empty", false).is_err());
        assert!(presentation_from_text(&"A\n\n".repeat(4097), "Too many", false).is_err());
    }

    #[test]
    fn menu_source_structure_has_bilingual_labels_and_explicit_unavailable_reasons() {
        fn check(items: &[Item]) -> usize {
            items
                .iter()
                .map(|entry| match &entry.content {
                    Content::Separator => 0,
                    Content::Submenu(children) => {
                        assert!(!entry.english.is_empty() && !entry.russian.is_empty());
                        assert!(!children.is_empty());
                        check(children)
                    }
                    Content::Action(_) => {
                        assert!(!entry.english.is_empty() && !entry.russian.is_empty());
                        1
                    }
                    Content::Unavailable(en, ru) => {
                        assert!(
                            !entry.english.is_empty()
                                && !entry.russian.is_empty()
                                && !en.is_empty()
                                && !ru.is_empty()
                        );
                        1
                    }
                })
                .sum()
        }
        assert!(check(&menus()) > 100);
        assert_eq!(
            command_matches("SongSelect", false).len(),
            0,
            "unimplemented services cannot be invoked from the palette"
        );
        assert!(
            !command_matches("Горячие клавиши", false).is_empty(),
            "either language can find a command"
        );
    }
}
