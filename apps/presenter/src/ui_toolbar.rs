//! Native operator toolbar measured from the supplied 2× reference capture.
use super::*;
#[path = "ui_menu.rs"]
pub(crate) mod menu;
#[path = "ui_toolbar_popovers.rs"]
pub(crate) mod popovers;

const TOOLBAR_HEIGHT: f32 = 46.0;
const TOOLBAR_COLOR: Color32 = Color32::from_rgb(83, 83, 86);
const TOOLBAR_INK: Color32 = Color32::from_rgb(183, 183, 186);

fn button_at(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: &'static str,
    icon: Icon,
    label: &str,
    selected: bool,
    color: Color32,
) -> egui::Response {
    let response = ui.interact(rect, ui.id().with(id), Sense::click());
    let desktop = rect.height() > 48.;
    let scale = if desktop {
        (ui.max_rect().width() / 1384.).clamp(0.60, 1.)
    } else {
        (rect.height() / TOOLBAR_HEIGHT).min(1.)
    };
    let center = rect.center_top() + Vec2::new(0.0, if desktop { 25.0 } else { 14.0 * scale });
    if selected || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(
            egui::Rect::from_center_size(
                center,
                if desktop {
                    Vec2::new((60. * scale).min(rect.width()), 30.)
                } else {
                    Vec2::new(48.0, 22.0) * scale
                },
            ),
            4.0,
            if desktop {
                Color32::from_gray(if response.is_pointer_button_down_on() {
                    72
                } else if response.hovered() || response.has_focus() {
                    95
                } else {
                    80
                })
            } else if response.is_pointer_button_down_on() {
                Color32::from_gray(68)
            } else if selected {
                Color32::from_gray(96)
            } else {
                Color32::from_white_alpha(12)
            },
        );
    }
    let color = if desktop {
        color
    } else if response.hovered() || response.has_focus() {
        Color32::from_gray(239)
    } else if selected {
        Color32::from_gray(208)
    } else {
        color
    };
    if !matches!(icon, Icon::Status | Icon::Circle) {
        let size = if desktop {
            match icon {
                Icon::Play => 18.5,
                Icon::More => 22.5,
                Icon::LookDefault | Icon::Edit => 22.,
                Icon::Theme => 22.4,
                Icon::Search => 21.,
                _ => 22.,
            }
        } else {
            20.
        };
        let center = if desktop && matches!(icon, Icon::Text) {
            center - egui::vec2(0., 1.)
        } else {
            center
        };
        icon.paint(
            ui,
            center,
            size * scale.max(if desktop { 0.8 } else { 0. }),
            color,
        );
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        rect.center_bottom() - Vec2::new(0.0, if desktop { 5. } else { 2.0 * scale }),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(if desktop {
            12.9 * scale.max(0.8)
        } else {
            11.5 * scale.max(0.82)
        }),
        if desktop {
            Color32::from_gray(151)
        } else {
            color
        },
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    if desktop && id == "search" {
        response
    } else {
        response.on_hover_text(label)
    }
}

fn toolbar_rect(bar: egui::Rect, x: f32, width: f32, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        bar.min + Vec2::new(x, 0.0) * scale,
        Vec2::new(width, TOOLBAR_HEIGHT) * scale,
    )
}

impl App {
    pub(crate) fn top(&mut self, root: &mut egui::Ui) {
        self.handle_application_shortcuts(root.ctx());
        let desktop = self.ui_state.desktop_layout;
        if desktop {
            self.application_menu_window(root);
        }
        let height = if desktop { 64. } else { TOOLBAR_HEIGHT };
        let bar_color = if desktop {
            Color32::from_gray(66)
        } else {
            TOOLBAR_COLOR
        };
        let ink = if desktop {
            Color32::from_gray(194)
        } else {
            TOOLBAR_INK
        };
        egui::Panel::top("main_toolbar")
            .exact_size(height)
            .show_separator_line(!desktop)
            .frame(egui::Frame::new().fill(bar_color))
            .show(root, |ui| {
                let (bar, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
                let scale = (bar.width() / if desktop { 1384. } else { 1280. }).clamp(0.60, 1.0);
                let wide = desktop && bar.width() >= 1140.;
                let slot = |x: f32, width: f32| {
                    egui::Rect::from_min_size(
                        bar.min + Vec2::new((x - width * 0.5) * scale, 0.),
                        Vec2::new(width * scale, height),
                    )
                };
                let rect = |x, width| toolbar_rect(bar, x, width, scale);
                let middle = bar.width() / scale - 754.0;
                if desktop {
                    for x in [135., 422., 484., 546., bar.width() / scale - 374.] {
                        ui.painter().line_segment(
                            [
                                bar.min + Vec2::new(x * scale, 10.),
                                bar.min + Vec2::new(x * scale, 36.),
                            ],
                            Stroke::new(1.5, Color32::from_white_alpha(16)),
                        );
                    }
                } else {
                    for x in [57., 111., 243., 293., 343., 393., middle + 242.] {
                        ui.painter().line_segment(
                            [
                                bar.min + Vec2::new(x, 6.) * scale,
                                bar.min + Vec2::new(x, 22.) * scale,
                            ],
                            Stroke::new(1., Color32::from_white_alpha(17)),
                        );
                    }
                    let menu = ui.interact(
                        rect(163., 29.),
                        ui.id().with("main-menu-trigger"),
                        Sense::click(),
                    );
                    menu.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            self.tr("Application menu", "Меню приложения"),
                        )
                    });
                    let center = menu.rect.center_top() + Vec2::new(0., 14. * scale);
                    if menu.hovered() || self.ui_state.application_menu_open {
                        ui.painter().rect_filled(
                            egui::Rect::from_center_size(center, Vec2::splat(23. * scale)),
                            4.,
                            Color32::from_white_alpha(24),
                        );
                    }
                    Icon::Menu.paint(
                        ui,
                        center,
                        13.5 * scale,
                        if menu.hovered() {
                            Color32::WHITE
                        } else {
                            MUTED
                        },
                    );
                    if menu.clicked() {
                        self.toggle_application_menu(ui.ctx());
                    }
                    menu.on_hover_text(self.tr("Application menu · F10", "Меню приложения · F10"));
                }
                if button_at(
                    ui,
                    if desktop {
                        slot(35., 69.)
                    } else {
                        rect(0.0, 60.0)
                    },
                    "search",
                    Icon::Search,
                    self.tr("Search", "Поиск"),
                    self.ui_state.search_open,
                    ink,
                )
                .on_hover_text(self.tr(
                    "Search library, MultiTracks and SongSelect",
                    "Поиск в библиотеке, MultiTracks и SongSelect",
                ))
                .clicked()
                {
                    self.ui_state.search_open = !self.ui_state.search_open;
                    if desktop {
                        self.show_theme_picker = false;
                        self.ui_state.text_tools_open = false;
                    }
                    self.ui_state.search_focus = self.ui_state.search_open;
                }
                if button_at(
                    ui,
                    if desktop {
                        slot(104., 62.)
                    } else {
                        rect(62.0, 50.0)
                    },
                    "text",
                    Icon::Text,
                    self.tr("Text", "Текст"),
                    self.ui_state.text_tools_open,
                    ink,
                )
                .clicked()
                {
                    self.ui_state.text_tools_open = !self.ui_state.text_tools_open;
                    self.show_theme_picker = false;
                }
                if button_at(
                    ui,
                    if desktop {
                        slot(166., 60.)
                    } else {
                        rect(112.0, 50.0)
                    },
                    "theme",
                    Icon::Theme,
                    self.tr("Theme", "Тема"),
                    self.show_theme_picker,
                    ink,
                )
                .clicked()
                {
                    self.show_theme_picker = !self.show_theme_picker;
                    self.ui_state.text_tools_open = false;
                    self.features.theme_target = None;
                }
                for (index, mode, icon, en, ru) in [
                    (0, Mode::Show, Icon::Play, "Show", "Показ"),
                    (
                        1,
                        Mode::Edit,
                        Icon::Edit,
                        "Edit",
                        if wide {
                            "Редактирование"
                        } else {
                            "Правка"
                        },
                    ),
                    (2, Mode::Reflow, Icon::Reflow, "Reflow", "Разбивка"),
                ] {
                    if button_at(
                        ui,
                        if desktop {
                            slot([289., 370., 453.][index], [60., 102., 62.][index])
                        } else {
                            rect(193.0 + index as f32 * 50.0, 50.0)
                        },
                        en,
                        icon,
                        self.tr(en, ru),
                        self.is_main_mode(mode),
                        ink,
                    )
                    .clicked()
                    {
                        self.switch_main_mode(ui.ctx(), mode);
                    }
                }
                if self.workspace.settings.church_tools
                    && button_at(
                        ui,
                        if desktop {
                            slot(515., 60.)
                        } else {
                            rect(343.0, 50.0)
                        },
                        "bible",
                        Icon::Bible,
                        self.tr("Bible", "Библия"),
                        self.show_bible,
                        ink,
                    )
                    .clicked()
                {
                    self.open_bible_view(ui.ctx());
                }
                let more = button_at(
                    ui,
                    if desktop {
                        slot(595., 101.)
                    } else {
                        rect(393.0, 50.0)
                    },
                    "more",
                    Icon::More,
                    self.tr(
                        "More",
                        if wide {
                            "Дополнительно"
                        } else {
                            "Ещё"
                        },
                    ),
                    desktop && self.in_auxiliary_editor(),
                    ink,
                );
                let popup = if desktop {
                    popovers::dropdown(&more, 166.)
                } else {
                    egui::Popup::menu(&more)
                };
                popup.show(|ui| {
                    if desktop {
                        self.editor_picker(ui);
                        return;
                    }
                    for (action, en, ru) in [
                        (0, "Stage Editor…", "Редактор сцены…"),
                        (1, "Theme Editor…", "Редактор тем…"),
                        (2, "Arrangements…", "Порядок групп…"),
                        (3, "Macros and Timeline…", "Макросы и таймлайн…"),
                        (4, "Masks Editor…", "Редактор масок…"),
                        (5, "Props Editor…", "Редактор объектов…"),
                        (6, "Announcements Editor…", "Редактор объявлений…"),
                        (7, "Audience Looks…", "Вид зала…"),
                    ] {
                        if ui.button(self.tr(en, ru)).clicked() {
                            match action {
                                0 => self.show_stage_editor = true,
                                1 => self.open_theme_editor(),
                                2 => self.show_arrangements = true,
                                3 => self.show_automation = true,
                                4 => self.open_overlay_editor(Layer::Mask),
                                5 => self.open_overlay_editor(Layer::Props),
                                6 => self.open_overlay_editor(Layer::Announcements),
                                _ => self.open_audience_looks(),
                            }
                            ui.close();
                        }
                    }
                });
                let content = button_at(
                    ui,
                    if desktop {
                        slot(bar.width() / scale - 678., 82.)
                    } else {
                        rect(middle, 65.0)
                    },
                    "content",
                    Icon::Catalog,
                    self.tr("Content", "Контент"),
                    false,
                    ink,
                );
                if content.clicked() {
                    self.ui_state.media_visible = true;
                    self.media_ui.source = media::MediaSource::Catalog;
                    self.media_ui.selected_collection = None;
                }
                content.context_menu(|ui| {
                    ui.label(self.tr("Local collections", "Коллекции на этом компьютере"));
                    if ui
                        .button(self.tr("Open media library", "Открыть медиатеку"))
                        .clicked()
                    {
                        self.ui_state.media_visible = true;
                        self.media_ui.source = media::MediaSource::All;
                        self.media_ui.selected_collection = None;
                        ui.close();
                    }
                    if ui
                        .button(self.tr("Import local media…", "Импорт локальных медиа…"))
                        .clicked()
                    {
                        self.add_media();
                        ui.close();
                    }
                });
                if button_at(
                    ui,
                    if desktop {
                        slot(bar.width() / scale - 587., 98.)
                    } else {
                        rect(middle + 73.0, 50.0)
                    },
                    "media",
                    Icon::Media,
                    self.tr(
                        "Media",
                        if wide {
                            "Мультимедиа"
                        } else {
                            "Медиа"
                        },
                    ),
                    false,
                    ink,
                )
                .clicked()
                {
                    self.ui_state.media_visible = !self.ui_state.media_visible;
                }
                let looks = button_at(
                    ui,
                    if desktop {
                        slot(bar.width() / scale - 499., 71.)
                    } else {
                        rect(middle + 130.0, 50.0)
                    },
                    "looks",
                    Icon::LookDefault,
                    if desktop && self.active_look_title() == "Default" {
                        self.tr("Looks", "Вид зала")
                    } else if desktop {
                        self.active_look_title()
                    } else {
                        self.tr("Default", "Основной")
                    },
                    false,
                    ink,
                );
                if desktop {
                    self.toolbar_looks(&looks);
                } else if looks.clicked() {
                    self.open_audience_looks();
                }
                let snapshot = self.client.snapshot();
                let live = button_at(
                    ui,
                    if desktop {
                        slot(bar.width() / scale - 417., 90.)
                    } else {
                        rect(middle + 187.0, 50.0)
                    },
                    "live",
                    Icon::Live,
                    self.tr(
                        "Live",
                        if wide {
                            "Трансляция"
                        } else {
                            "Эфир"
                        },
                    ),
                    snapshot.capture.running,
                    if snapshot.capture.running {
                        Color32::from_rgb(241, 86, 80)
                    } else {
                        ink
                    },
                );
                if desktop {
                    self.toolbar_capture(&live);
                } else if live.clicked() {
                    self.open_capture_settings();
                }
                if !desktop {
                    live.context_menu(|ui| {
                        if ui
                            .button(self.tr("Capture settings…", "Настройки захвата…"))
                            .clicked()
                        {
                            self.open_capture_settings();
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                self.can_toggle_capture(),
                                egui::Button::new(self.capture_button_text()),
                            )
                            .clicked()
                        {
                            self.toggle_capture(ui.ctx());
                            ui.close();
                        }
                    });
                }
                for (x, role, en, ru) in [
                    (
                        middle + 247.0,
                        ScreenRole::Audience,
                        "Audience",
                        if wide {
                            "Зрительный зал"
                        } else {
                            "Аудитория"
                        },
                    ),
                    (middle + 307.0, ScreenRole::Stage, "Stage", "Сцена"),
                ] {
                    let enabled = snapshot
                        .state
                        .outputs
                        .iter()
                        .any(|output| output.role == role && output.enabled);
                    let response = button_at(
                        ui,
                        if desktop {
                            slot(
                                bar.width() / scale
                                    - if role == ScreenRole::Audience {
                                        317.
                                    } else {
                                        222.
                                    },
                                if role == ScreenRole::Audience {
                                    108.
                                } else {
                                    71.
                                },
                            )
                        } else {
                            rect(x, 60.0)
                        },
                        en,
                        Icon::Circle,
                        self.tr(en, ru),
                        false,
                        ink,
                    );
                    let center = response.rect.center_top()
                        + Vec2::new(0.0, if desktop { 25. } else { 14.0 * scale });
                    ui.painter().circle_filled(center, 8.0 * scale, bar_color);
                    let active = snapshot
                        .state
                        .outputs
                        .iter()
                        .filter(|o| o.role == role && o.enabled)
                        .flat_map(OutputConfig::projected_devices)
                        .filter(|o| matches!(o.target, OutputTarget::System { .. }))
                        .collect::<Vec<_>>();
                    let failed = active.iter().any(|o| {
                        snapshot
                            .displays
                            .windows
                            .get(&o.id)
                            .is_some_and(|w| w.error.is_some())
                    });
                    let rendered = enabled
                        && !active.is_empty()
                        && snapshot.connected
                        && active.iter().all(|o| {
                            matches!(o.target, OutputTarget::System { .. })
                                && snapshot
                                    .displays
                                    .windows
                                    .get(&o.id)
                                    .is_some_and(|w| w.frames > 0 && w.error.is_none())
                        });
                    if rendered {
                        ui.painter().circle_filled(center, 6.4 * scale, GREEN);
                    } else if enabled && snapshot.connected {
                        ui.painter().circle_stroke(
                            center,
                            5.7 * scale,
                            Stroke::new(
                                2. * scale,
                                if failed { Color32::LIGHT_RED } else { ORANGE },
                            ),
                        );
                        ui.painter().circle_filled(center, 2.1 * scale, ORANGE);
                    } else {
                        ui.painter().circle_stroke(
                            center,
                            if desktop { 6.1 * scale } else { 5.5 * scale },
                            Stroke::new(2.3 * scale, Color32::from_rgb(229, 90, 79)),
                        );
                    }
                    if response.clicked() {
                        self.toggle_output(role);
                    }
                    response.context_menu(|ui| {
                        if ui
                            .button(self.tr("Configure Screens…", "Настроить экраны…"))
                            .clicked()
                        {
                            self.open_screen_configuration();
                            ui.close();
                        }
                        ui.separator();
                        for o in snapshot.state.outputs.iter().filter(|o| o.role == role) {
                            let label = if !snapshot.connected {
                                self.tr("Disconnected", "Нет связи")
                            } else if !o.enabled {
                                self.tr("Off", "Выключен")
                            } else if matches!(o.target, OutputTarget::Placeholder) {
                                self.tr("Placeholder", "Виртуальный экран")
                            } else if let Some(w) = snapshot.displays.windows.get(&o.id) {
                                if w.error.is_some() {
                                    self.tr("Unavailable", "Недоступен")
                                } else if w.frames > 0 {
                                    self.tr("Active", "Работает")
                                } else {
                                    self.tr("Opening…", "Открытие…")
                                }
                            } else {
                                self.tr("Opening…", "Открытие…")
                            };
                            ui.label(format!("{} · {label}", o.name));
                        }
                    });
                }
                if !desktop {
                    let notifications = button_at(
                        ui,
                        rect(bar.width() / scale - 140., 80.),
                        "notifications",
                        Icon::Notifications,
                        self.tr("Notifications", "Уведомления"),
                        false,
                        ink,
                    );
                    let has_alert = snapshot.error.is_some()
                        || snapshot.command_error.is_some()
                        || snapshot.state.last_error.is_some()
                        || snapshot.workspace_error.is_some()
                        || self.ui_state.activity.save_error.is_some()
                        || snapshot
                            .displays
                            .windows
                            .values()
                            .any(|w| w.error.is_some())
                        || self.storage_error.is_some()
                        || !self.features.import_warnings.is_empty();
                    if has_alert {
                        ui.painter().circle_filled(
                            notifications.rect.center_top() + Vec2::new(6.0, 9.0) * scale,
                            3.5 * scale,
                            BLUE,
                        );
                    }
                    egui::Popup::menu(&notifications).width(330.0).show(|ui| {
                        self.notification_list(ui, &snapshot);
                    });
                }
                let status = button_at(
                    ui,
                    if desktop {
                        slot(bar.width() / scale - 28., 55.)
                    } else {
                        rect(bar.width() / scale - 60.0, 60.0)
                    },
                    "status",
                    Icon::Status,
                    self.tr("Status", "Статус"),
                    false,
                    ink,
                );
                let center = status.rect.center_top()
                    + Vec2::new(0., if desktop { 25.5 } else { 14. * scale });
                brand::mark(
                    ui,
                    egui::Rect::from_center_size(center, Vec2::splat(24. * scale)),
                    None,
                );
                if desktop || !snapshot.connected || snapshot.state.last_error.is_some() {
                    ui.painter()
                        .circle_filled(center + Vec2::new(8., -8.), 5.8, ORANGE);
                    ui.painter().text(
                        center + Vec2::new(8., -8.),
                        egui::Align2::CENTER_CENTER,
                        "!",
                        brand::font(10., true),
                        Color32::WHITE,
                    );
                }
                if desktop {
                    self.toolbar_status(&status);
                    return;
                }
                egui::Popup::menu(&status).width(330.0).show(|ui| {
                    self.show_process_controls(ui, &snapshot);
                });
            });
        if !desktop {
            self.application_menu_window(root);
        }
    }
    fn notification_list(&mut self, ui: &mut egui::Ui, snapshot: &client::Connection) {
        ui.strong(self.tr("Notifications", "Уведомления"));
        let mut any = false;
        let watch = self.supervisor.as_ref().filter(|_| !snapshot.connected);
        let problem = watch
            .and_then(|s| s.last_error.as_deref())
            .or(snapshot.error.as_deref());
        if let Some(watch) = watch {
            if watch.paused {
                ui.label(self.tr("Show stopped", "Показ остановлен"));
            } else if watch.starting() {
                ui.label(self.tr("Connecting to the show…", "Подключение к показу…"));
            } else if let Some(error) = problem {
                let message = if error.contains("another service or workspace") {
                    self.tr(
                        "Another service or workspace is using the local port.",
                        "Локальный порт занят другой программой или рабочим пространством.",
                    )
                } else if error.contains("another version") {
                    self.tr(
                        "The show is running a different version.",
                        "У запущенного показа другая версия.",
                    )
                } else if watch.last_error.is_some() {
                    self.tr("The show could not start.", "Не удалось запустить показ.")
                } else {
                    self.tr(
                        "The local show is not responding.",
                        "Локальный процесс показа не отвечает.",
                    )
                };
                ui.add(egui::Label::new(format!("{message} (127.0.0.1:{})", self.port)).wrap());
                if watch.last_error.is_some() {
                    ui.add(egui::Label::new(error).wrap());
                } else {
                    ui.small(error);
                }
            }
            if !watch.paused && !watch.starting() {
                let path = self.data_dir.join("runtime.log");
                if path.is_file()
                    && ui
                        .button(self.tr("Open show log", "Открыть журнал показа"))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    && let Err(error) = open::that_detached(path)
                {
                    self.notify(error.to_string(), true);
                }
            }
            any = true;
        }
        for error in [
            snapshot.error.as_deref().filter(|_| !any),
            snapshot.command_error.as_deref(),
            snapshot.state.last_error.as_deref(),
            snapshot.workspace_error.as_deref(),
            self.ui_state.activity.save_error.as_deref(),
            self.storage_error.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            ui.add(egui::Label::new(error).wrap());
            any = true;
        }
        if !self.features.import_warnings.is_empty() {
            ui.label(format!(
                "{} {}",
                self.features.import_warnings.len(),
                self.tr("import / export notices", "замечаний импорта / экспорта")
            ));
            if ui
                .button(self.tr("Open report…", "Открыть отчёт…"))
                .clicked()
            {
                self.features.show_import_report = true;
                ui.close();
            }
            any = true;
        }
        if self.ui_state.activity.notices().next().is_some() {
            any = true;
            ui.separator();
            ui.strong(self.tr("Recent activity", "Последние действия"));
            egui::ScrollArea::vertical()
                .id_salt("notification-history")
                .max_height(260.)
                .show(ui, |ui| {
                    for text in self.ui_state.activity.notices() {
                        ui.add(egui::Label::new(text).wrap());
                        ui.separator();
                    }
                });
        }
        if !any {
            ui.label(self.tr("No new notifications", "Новых уведомлений нет"));
        }
    }
    fn show_process_controls(&mut self, ui: &mut egui::Ui, snapshot: &client::Connection) {
        ui.set_min_width(238.);
        ui.strong(&self.workspace.name);
        ui.colored_label(
            if snapshot.connected {
                GREEN
            } else {
                Color32::LIGHT_RED
            },
            self.tr(
                if snapshot.connected {
                    "Show process connected"
                } else {
                    "Show process disconnected"
                },
                if snapshot.connected {
                    "Процесс показа подключён"
                } else {
                    "Процесс показа не подключён"
                },
            ),
        );
        if snapshot.connected {
            if ui
                .button(self.tr("Stop show…", "Остановить показ…"))
                .clicked()
            {
                self.ui_state.activity.stop_dialog = true;
                ui.close();
            }
        } else if ui
            .button(self.tr("Reconnect", "Подключить показ"))
            .clicked()
        {
            self.retry_show();
            ui.close();
        }
        let mut have_media = false;
        for (channel, title, ru) in [
            (
                presenter_media::transport::Channel::Background,
                "Background",
                "Фон",
            ),
            (
                presenter_media::transport::Channel::Announcements,
                "Announcements",
                "Объявления",
            ),
            (presenter_media::transport::Channel::Audio, "Audio", "Аудио"),
        ] {
            if let Some(media) = snapshot.asset(channel) {
                have_media = true;
                if ui
                    .selectable_label(
                        self.ui_state.transport == channel,
                        format!("{} · {}", self.tr(title, ru), media.name),
                    )
                    .clicked()
                {
                    self.ui_state.transport = channel;
                    ui.close();
                }
            }
        }
        if !have_media {
            ui.label(self.tr("No media playing", "Медиа не воспроизводится"));
        }
        ui.label(self.tr(
            if self.dirty {
                "Unsaved changes"
            } else {
                "Workspace saved"
            },
            if self.dirty {
                "Есть несохранённые изменения"
            } else {
                "Рабочее пространство сохранено"
            },
        ));
        ui.separator();
        if self.ui_state.desktop_layout
            && ui
                .button(self.tr("Local preferences…", "Локальные настройки…"))
                .clicked()
        {
            self.open_local_preferences();
            ui.close();
        }
        if ui.button(self.tr("Settings…", "Настройки…")).clicked() {
            self.open_preferences_window();
            ui.close();
        }
        if ui
            .button(self.tr("Application menu   F10", "Меню приложения   F10"))
            .clicked()
        {
            self.open_application_menu(ui.ctx(), "File");
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(app: &mut App, context: &egui::Context, width: f32, events: Vec<egui::Event>) -> f32 {
        let mut body_top = 0.0;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 951.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                app.top(ui);
                body_top = ui.available_rect_before_wrap().top();
            },
        );
        output.textures_delta.clear();
        body_top
    }

    fn click(app: &mut App, context: &egui::Context, width: f32, point: egui::Pos2) {
        frame(
            app,
            context,
            width,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            app,
            context,
            width,
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    #[test]
    fn native_toolbar_occupies_46_points_and_controls_work_in_both_languages() {
        for language in ["en", "ru"] {
            for width in [1280.0, 1728.0] {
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
                let before = serde_json::to_value(&app.workspace).unwrap();
                assert_eq!(frame(&mut app, &context, width, vec![]), 46.0);
                click(&mut app, &context, width, egui::pos2(30.0, 14.0));
                assert!(app.ui_state.search_open);
                click(&mut app, &context, width, egui::pos2(268.0, 14.0));
                assert!(app.mode == Mode::Edit);
                click(&mut app, &context, width, egui::pos2(width - 30.0, 14.0));
                assert!(
                    egui::Popup::is_any_open(&context),
                    "Status must open a real popover"
                );
                frame(
                    &mut app,
                    &context,
                    width,
                    vec![egui::Event::Key {
                        key: egui::Key::F10,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
                assert!(app.ui_state.application_menu_open);
                assert!(
                    egui::containers::panel::PanelState::load(
                        &context,
                        egui::Id::new("application-menu-window")
                    )
                    .is_some_and(|p| (p.outer_rect.top() - TOOLBAR_HEIGHT).abs() < 1.
                        && p.outer_rect.bottom() < 76.)
                );
                assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
            }
        }
    }
}
