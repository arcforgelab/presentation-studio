//! Source-backed application menus and one command route for pointer and keyboard use.
//!
//! The hierarchy follows MenuLayout in the supplied Windows 21.3.1 installation.
//! Commands needing an absent engine remain disabled with an explicit explanation.
use super::*;
#[path = "ui_keymap.rs"]
mod keymap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    About,
    Settings,
    KeyboardMappings,
    TestPatterns,
    Quit,
    NewPresentation,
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
fn menus() -> Vec<Item> {
    use Action::*;
    vec![
        submenu(
            "Presentation Studio",
            "Presentation Studio",
            vec![
                item(
                    "About Presentation Studio…",
                    "О Presentation Studio…",
                    About,
                ),
                shortcut("Settings…", "Настройки…", "Ctrl+,", Settings),
                unavailable(
                    "Account…",
                    "Учётная запись…",
                    "Online accounts are not connected",
                    "Онлайн-сервисы не подключены",
                ),
                separator(),
                item(
                    "Groups and arrangements…",
                    "Группы и порядок…",
                    Arrangements,
                ),
                unavailable(
                    "Slide labels…",
                    "Метки слайдов…",
                    "Custom slide label sets are not implemented",
                    "Наборы меток слайдов пока не реализованы",
                ),
                separator(),
                unavailable(
                    "Check for updates…",
                    "Проверить обновления…",
                    "Automatic updates are not configured",
                    "Автоматическое обновление не настроено",
                ),
                separator(),
                shortcut(
                    "Quit Presentation Studio",
                    "Завершить Presentation Studio",
                    "Ctrl+Q",
                    Quit,
                ),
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
                            "ProPresenter library / workspace…",
                            "Библиотека / пространство ProPresenter…",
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
                unavailable(
                    "Print…",
                    "Печать…",
                    "A print layout and system print integration are not implemented",
                    "Макет печати и системная печать пока не реализованы",
                ),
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
                unavailable(
                    "ProContent",
                    "ProContent",
                    "The online ProContent catalog is not connected; local media remains available",
                    "Онлайн-каталог ProContent не подключён; доступны локальные медиа",
                ),
                unavailable(
                    "ProPresenter Control…",
                    "ProPresenter Control…",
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
                unavailable(
                    "Contact support…",
                    "Обратиться в поддержку…",
                    "A product support service has not been configured",
                    "Служба поддержки продукта не настроена",
                ),
                unavailable(
                    "Knowledge base…",
                    "База знаний…",
                    "Product documentation is supplied with the source and Linux package",
                    "Документация продукта входит в исходники и пакет Linux",
                ),
                unavailable(
                    "Video tutorials…",
                    "Видеоуроки…",
                    "Product video tutorials are not available in this build",
                    "Видеоуроки продукта не включены в эту сборку",
                ),
                unavailable(
                    "Report issue / submit feedback…",
                    "Сообщить о проблеме / отправить отзыв…",
                    "An issue reporting destination has not been configured",
                    "Адрес для отправки отчётов не настроен",
                ),
                unavailable(
                    "What's new / release notes…",
                    "Что нового / история версий…",
                    "This development build has no published release feed",
                    "У этой сборки нет опубликованной ленты выпусков",
                ),
                item(
                    "About Presentation Studio…",
                    "О Presentation Studio…",
                    About,
                ),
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
    selected: usize,
}
const NAVIGATION: &str = "application-menu-navigation";
#[derive(Clone)]
enum Clipboard {
    Slide(Slide),
    Object(SlideObject),
}
const CLIPBOARD: &str = "application-object-clipboard";
const TEXT_STYLE: &str = "application-text-style";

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

    pub(crate) fn handle_application_shortcuts(&mut self, ctx: &egui::Context) {
        if self.capture_keymap_shortcut(ctx) {
            return;
        }
        let mut navigation = ctx.data_mut(|data| {
            data.get_temp::<MenuNavigation>(egui::Id::new(NAVIGATION))
                .unwrap_or_default()
        });
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F10)) {
            self.ui_state.application_menu_open = !self.ui_state.application_menu_open;
            navigation.target = self.ui_state.application_menu_open.then_some(1);
            navigation.forced_path.clear();
        }
        if ctx.input_mut(|input| {
            input.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::P,
            )
        }) {
            self.ui_state.application_menu_open = true;
            egui::Popup::close_all(ctx);
            navigation.query.clear();
            navigation.focus_query = true;
            navigation.target = None;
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
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::ALT, key)) {
                self.ui_state.application_menu_open = true;
                navigation.target = Some(target);
                navigation.forced_path.clear();
            }
        }
        if self.ui_state.application_menu_open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if egui::Popup::is_any_open(ctx) {
                egui::Popup::close_all(ctx);
            } else {
                self.ui_state.application_menu_open = false;
            }
        }
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(NAVIGATION), navigation));
        self.handle_mapped_shortcuts(ctx);
    }

    pub(super) fn application_menu_window(&mut self, ctx: &egui::Context) {
        self.application_menu_dialogs(ctx);
        self.keyboard_mapping_dialog(ctx);
        if !self.ui_state.application_menu_open {
            return;
        }
        let mut open = true;
        let mut navigation = ctx.data_mut(|data| {
            data.get_temp::<MenuNavigation>(egui::Id::new(NAVIGATION))
                .unwrap_or_default()
        });
        egui::Window::new(self.tr("Application menu", "Меню приложения"))
            .id(egui::Id::new("application-menu-window"))
            .open(&mut open)
            .default_pos(egui::pos2(12., 54.))
            .default_width(760.)
            .resizable(false)
            .show(ctx, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    for (index, menu) in menus().iter().enumerate() {
                        let Content::Submenu(children) = &menu.content else {
                            continue;
                        };
                        let response = ui.button(self.tr(menu.english, menu.russian));
                        let mut popup = egui::Popup::menu(&response);
                        if navigation.target == Some(index) {
                            popup = popup.open_memory(Some(true.into()));
                            response.request_focus();
                            navigation.target = None;
                        }
                        popup
                            .show(|ui| self.draw_menu_items(ui, children, &navigation.forced_path));
                        if index == 3 && self.mode == Mode::Edit {
                            ui.menu_button(self.tr("Insert", "Вставка"), |ui| {
                                self.editor_insert_menu(ui)
                            });
                            ui.menu_button(self.tr("Arrange", "Расположение"), |ui| {
                                self.editor_arrange_menu(ui)
                            });
                        }
                    }
                });
                ui.separator();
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
                        .hint_text(self.tr(
                            "Find a command…   Ctrl+Shift+P",
                            "Найти команду…   Ctrl+Shift+P",
                        ))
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
                        "Alt+F/E/P/S/V/W/H · Tab to move · Enter to open · Esc to close",
                        "Alt+F/E/P/S/V/W/H · Tab — переход · Enter — открыть · Esc — закрыть",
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
        self.ui_state.application_menu_open &= open;
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(NAVIGATION), navigation));
    }

    fn draw_menu_items(&mut self, ui: &mut egui::Ui, items: &[Item], forced: &[String]) {
        ui.set_min_width(245.);
        for entry in items {
            let label = self.tr(entry.english, entry.russian);
            match &entry.content {
                Content::Separator => {
                    ui.separator();
                }
                Content::Submenu(children) => {
                    if forced.first().is_some_and(|name| {
                        entry.english.eq_ignore_ascii_case(name) || entry.russian == name
                    }) {
                        let response = ui.button(egui::RichText::new(label));
                        egui::Popup::from_response(&response)
                            .kind(egui::PopupKind::Menu)
                            .align(egui::RectAlign::RIGHT_START)
                            .show(|ui| self.draw_menu_items(ui, children, &forced[1..]));
                    } else {
                        ui.menu_button(label, |ui| self.draw_menu_items(ui, children, &[]));
                    }
                }
                Content::Unavailable(en, ru) => {
                    ui.add_enabled(false, egui::Button::new(label))
                        .on_disabled_hover_text(self.tr(en, ru));
                }
                Content::Action(action) => {
                    let enabled = self.menu_action_enabled(ui.ctx(), *action);
                    let checked = self.menu_action_checked(*action);
                    let label = if checked {
                        format!("✓  {label}")
                    } else {
                        label.to_owned()
                    };
                    let button = egui::Button::new(label)
                        .selected(checked)
                        .right_text(self.menu_shortcut_label(ui.ctx(), *action, entry.shortcut));
                    let response = ui.add_enabled(enabled, button);
                    #[cfg(test)]
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            egui::Id::new(("menu-command-rect", format!("{action:?}"))),
                            response.rect,
                        );
                    });
                    if response.clicked() {
                        self.execute_menu_action(ui.ctx(), *action);
                        self.ui_state.application_menu_open = false;
                        ui.close();
                    }
                }
            }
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
                    if index == navigation.selected && enter && enabled || response.clicked() {
                        self.execute_menu_action(ui.ctx(), action);
                        self.ui_state.application_menu_open = false;
                    }
                }
            });
    }

    fn menu_action_enabled(&self, ctx: &egui::Context, action: Action) -> bool {
        use Action::*;
        let slide = self.slide().is_some();
        let object = self.mode == Mode::Edit
            && self
                .selected_object
                .and_then(|index| self.slide()?.objects.get(index))
                .is_some();
        let deletable = object
            || self
                .selected()
                .is_some_and(|presentation| presentation.slides.len() > 1);
        match action {
            Undo => !self.undo.is_empty(),
            Redo => !self.redo.is_empty(),
            Delete => slide && deletable,
            Cut => slide && deletable && (self.mode != Mode::Edit || object),
            Copy => slide && (self.mode != Mode::Edit || object),
            Duplicate
            | ExportPresentation
            | ExportText
            | ExportPng
            | Take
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
            Deselect => self.selected_object.is_some(),
            SelectAll => {
                self.mode == Mode::Edit
                    && self.slide().is_some_and(|slide| !slide.objects.is_empty())
            }
            NewSection => {
                matches!(&self.ui_state.library_scope, LibraryScope::Playlist(id) if self.workspace.playlists.iter().any(|playlist| &playlist.id == id))
            }
            Next | Previous => !self.play_order().is_empty(),
            ShowLive => self.client.snapshot().state.current.is_some(),
            Reveal => self.selected().is_some(),
            Save => self.storage_error.is_none() && self.store.is_some(),
            Audience | Stage | ClearAll | Clear(_) | ClearGroup | ClearAudio => {
                self.client.snapshot().connected
            }
            _ => true,
        }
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

    fn selected_text(&self) -> Option<&presenter_core::RichText> {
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

    fn execute_menu_action(&mut self, ctx: &egui::Context, action: Action) {
        use Action::*;
        if !self.menu_action_enabled(ctx, action) {
            return;
        }
        match action {
            About => self.ui_state.about_open = true,
            Settings => self.show_settings = true,
            KeyboardMappings => self.open_keyboard_mapping_editor(ctx),
            TestPatterns => self.open_test_patterns(),
            Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            NewPresentation => self.add_presentation(),
            NewPlaylist => {
                self.checkpoint();
                let id = new_id();
                self.workspace.playlists.push(Playlist {
                    id: id.clone(),
                    name: self.tr("New playlist", "Новый плейлист").into(),
                    presentation_ids: vec![],
                    sections: vec![],
                });
                self.ui_state.library_scope = LibraryScope::Playlist(id);
                self.ui_state.library_occurrence = None;
            }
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
                    .add_filter("Presentation Studio", &["presenter"])
                    .pick_file()
                {
                    self.open_bundle(path);
                }
            }
            ExportPresentation | ExportTheme => self.export(),
            ExportBundle => self.export_native_bundle(),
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
                } else {
                    self.duplicate_slide(self.selected_slide);
                }
            }
            Delete => self.menu_delete(ctx),
            Deselect => self.selected_object = None,
            SelectAll => self.editor_select_all(ctx),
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
            Find => {
                self.ui_state.search_open = true;
            }
            Take => self.take(self.selected_slide),
            Next => self.next(1),
            Previous => self.next(-1),
            ClearAll => self.client.command(Command::Clear { layer: None }),
            Clear(layer) => self.client.command(Command::Clear { layer: Some(layer) }),
            ClearAudio => {
                if self
                    .client
                    .snapshot()
                    .state
                    .media
                    .as_ref()
                    .is_some_and(|media| media.kind == MediaKind::Audio)
                {
                    self.client.command(Command::Clear {
                        layer: Some(Layer::Media),
                    });
                }
            }
            ClearGroup => {
                for layer in self.ui_state.clear_group_layers.clone() {
                    self.client.command(Command::Clear { layer: Some(layer) });
                }
            }
            ClearGroupSettings => {
                ctx.data_mut(|data| {
                    data.insert_temp(egui::Id::new("clear-group-menu-settings"), true)
                });
            }
            ShowLive => {
                if let Some(slide) = self.client.snapshot().state.current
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
                    self.selected_presentation = presentation;
                    self.selected_slide = selected;
                    self.mode = Mode::Show;
                }
            }
            Reveal => {
                self.ui_state.library_scope = LibraryScope::All;
                self.ui_state.library_occurrence = None;
                self.search.clear();
            }
            Arrangements => self.show_arrangements = true,
            Themes => self.show_theme_picker = true,
            ThemeEditor => self.open_theme_editor(),
            PropsEditor => self.open_overlay_editor(Layer::Props),
            MaskEditor => self.open_overlay_editor(Layer::Mask),
            AnnouncementEditor => self.open_overlay_editor(Layer::Announcements),
            Properties => self.open_presentation_properties(self.selected_presentation),
            DuplicatePresentation => self.duplicate_presentation(self.selected_presentation),
            TextTools => self.ui_state.text_tools_open = true,
            Show | Edit | Reflow => {
                self.mode = match action {
                    Edit => Mode::Edit,
                    Reflow => Mode::Reflow,
                    _ => Mode::Show,
                };
                self.reflow_draft = None;
            }
            Bible => self.show_bible = true,
            StageEditor => self.show_stage_editor = true,
            Automation => self.show_automation = true,
            Looks => self.ui_state.looks_open = true,
            Screens => self.show_screens = true,
            Audience => self.toggle_output(ScreenRole::Audience),
            Stage => self.toggle_output(ScreenRole::Stage),
            MediaBin => self.ui_state.media_visible = !self.ui_state.media_visible,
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
        let result = (|| -> Result<Presentation, String> {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(&path)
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
            presentation_from_text(
                text,
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("Text"),
                self.workspace.language == "ru",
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
                self.selected_presentation = self.workspace.presentations.len() - 1;
                self.selected_slide = 0;
                self.selected_object = None;
                self.features.playback_selection = None;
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
        let id = egui::Id::new("clear-group-menu-settings");
        let mut open = ctx.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
        if open {
            egui::Window::new(self.tr("Clear group", "Группа очистки"))
                .id(id)
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(self.tr(
                        "Choose the layers cleared together.",
                        "Выберите слои для одновременной очистки.",
                    ));
                    for layer in Layer::ALL {
                        let mut selected = self.ui_state.clear_group_layers.contains(&layer);
                        if ui
                            .checkbox(
                                &mut selected,
                                layer_name(layer, self.workspace.language == "ru"),
                            )
                            .changed()
                        {
                            if selected {
                                self.ui_state.clear_group_layers.push(layer);
                            } else {
                                self.ui_state
                                    .clear_group_layers
                                    .retain(|candidate| *candidate != layer);
                            }
                        }
                    }
                });
            ctx.data_mut(|data| data.insert_temp(id, open));
        }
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

    fn menu_copy(&self, ctx: &egui::Context) {
        let Some(slide) = self.slide() else {
            return;
        };
        let clipboard = if self.mode == Mode::Edit {
            self.selected_object
                .and_then(|index| slide.objects.get(index))
                .cloned()
                .map(Clipboard::Object)
        } else {
            None
        }
        .unwrap_or_else(|| Clipboard::Slide(slide.clone()));
        let text = match &clipboard {
            Clipboard::Slide(slide) => slide.plain_text(),
            Clipboard::Object(object) => match &object.content {
                ObjectContent::Text { text } => text.text.clone(),
                _ => object.name.clone(),
            },
        };
        ctx.copy_text(text);
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(CLIPBOARD), clipboard));
    }
    fn menu_paste(&mut self, ctx: &egui::Context) {
        let Some(clipboard) = ctx.data(|data| data.get_temp::<Clipboard>(egui::Id::new(CLIPBOARD)))
        else {
            return;
        };
        self.checkpoint();
        match clipboard {
            Clipboard::Slide(mut slide) => {
                slide.id = new_id();
                for object in &mut slide.objects {
                    object.id = new_id();
                }
                let index = self.selected_slide + 1;
                self.workspace.presentations[self.selected_presentation]
                    .slides
                    .insert(index, slide);
                self.selected_slide = index;
                self.selected_object = None;
            }
            Clipboard::Object(mut object) => {
                object.id = new_id();
                object.rect.x += 20.;
                object.rect.y += 20.;
                let slide = &mut self.workspace.presentations[self.selected_presentation].slides
                    [self.selected_slide];
                slide.objects.push(object);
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
        self.checkpoint();
        let slide = &mut self.workspace.presentations[self.selected_presentation].slides
            [self.selected_slide];
        if let Some(index) = object {
            slide.objects.remove(index);
            self.selected_object = None;
        } else {
            self.workspace.presentations[self.selected_presentation]
                .slides
                .remove(self.selected_slide);
            self.selected_slide = self.selected_slide.min(
                self.workspace.presentations[self.selected_presentation]
                    .slides
                    .len()
                    - 1,
            );
            self.selected_object = None;
        }
        self.features.playback_selection = None;
    }
}
fn presentation_from_text(source: &str, name: &str, russian: bool) -> Result<Presentation, String> {
    let source = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut paragraphs = Vec::new();
    let mut lines = Vec::new();
    for line in source.lines() {
        if line.trim().is_empty() {
            if !lines.is_empty() {
                paragraphs.push(lines.join("\n"));
                lines.clear();
            }
        } else {
            lines.push(line);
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
