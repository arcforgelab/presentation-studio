//! Native operator toolbar measured from the supplied 2× reference capture.
use super::*;
#[path = "ui_menu.rs"]
mod menu;

const TOOLBAR_HEIGHT: f32 = 46.0;
const TOOLBAR_COLOR: Color32 = Color32::from_rgb(83, 83, 85);
const TOOLBAR_INK: Color32 = Color32::from_rgb(171, 171, 174);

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
    let scale = (rect.height() / TOOLBAR_HEIGHT).min(1.0);
    let center = rect.center_top() + Vec2::new(0.0, 14.0 * scale);
    if selected || response.hovered() {
        ui.painter().rect_filled(
            egui::Rect::from_center_size(center, Vec2::new(48.0, 22.0) * scale),
            4.0,
            if selected {
                Color32::from_gray(100)
            } else {
                Color32::from_white_alpha(12)
            },
        );
    }
    icon.paint(ui, center, 20.0 * scale, color);
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        rect.center_bottom() - Vec2::new(0.0, 2.0 * scale),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(10.5 * scale.max(0.82)),
        color,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    response.on_hover_text(label)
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
        egui::Panel::top("main_toolbar")
            .exact_size(TOOLBAR_HEIGHT)
            .frame(egui::Frame::new().fill(TOOLBAR_COLOR))
            .show(root, |ui| {
                let (bar, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), TOOLBAR_HEIGHT),
                    Sense::hover(),
                );
                let scale = (bar.width() / 1280.0).clamp(0.60, 1.0);
                let rect = |x, width| toolbar_rect(bar, x, width, scale);
                if button_at(
                    ui,
                    rect(0.0, 60.0),
                    "search",
                    Icon::Search,
                    self.tr("Search", "Поиск"),
                    self.ui_state.search_open,
                    TOOLBAR_INK,
                )
                .clicked()
                {
                    self.ui_state.search_open = !self.ui_state.search_open;
                }
                if button_at(
                    ui,
                    rect(62.0, 50.0),
                    "text",
                    Icon::Text,
                    self.tr("Text", "Текст"),
                    false,
                    TOOLBAR_INK,
                )
                .clicked()
                {
                    self.ui_state.text_tools_open = !self.ui_state.text_tools_open;
                }
                if button_at(
                    ui,
                    rect(112.0, 50.0),
                    "theme",
                    Icon::Theme,
                    self.tr("Theme", "Тема"),
                    self.show_theme_picker,
                    TOOLBAR_INK,
                )
                .clicked()
                {
                    self.show_theme_picker = true;
                }
                for (index, mode, icon, en, ru) in [
                    (0, Mode::Show, Icon::Play, "Show", "Показ"),
                    (1, Mode::Edit, Icon::Edit, "Edit", "Правка"),
                    (2, Mode::Reflow, Icon::Reflow, "Reflow", "Разбивка"),
                ] {
                    if button_at(
                        ui,
                        rect(193.0 + index as f32 * 50.0, 50.0),
                        en,
                        icon,
                        self.tr(en, ru),
                        self.mode == mode,
                        TOOLBAR_INK,
                    )
                    .clicked()
                    {
                        self.mode = mode;
                        self.reflow_draft = None;
                    }
                }
                if button_at(
                    ui,
                    rect(343.0, 50.0),
                    "bible",
                    Icon::Bible,
                    self.tr("Bible", "Библия"),
                    self.show_bible,
                    TOOLBAR_INK,
                )
                .clicked()
                {
                    self.show_bible = true;
                }
                let more = button_at(
                    ui,
                    rect(393.0, 50.0),
                    "more",
                    Icon::More,
                    self.tr("More", "Ещё"),
                    false,
                    TOOLBAR_INK,
                );
                egui::Popup::menu(&more).show(|ui| {
                    for (action, en, ru) in [
                        (0, "Stage Editor…", "Редактор сцены…"),
                        (1, "Theme Editor…", "Редактор тем…"),
                        (2, "Arrangements…", "Порядок групп…"),
                        (3, "Macros and Timeline…", "Макросы и таймлайн…"),
                        (4, "Masks Editor…", "Редактор масок…"),
                        (5, "Props Editor…", "Редактор объектов…"),
                        (6, "Announcements Editor…", "Редактор объявлений…"),
                        (7, "Audience Looks…", "Audience Looks…"),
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
                                _ => self.ui_state.looks_open = true,
                            }
                            ui.close();
                        }
                    }
                });
                let middle = bar.width() / scale - 754.0;
                let content = button_at(
                    ui,
                    rect(middle, 65.0),
                    "procontent",
                    Icon::ProContent,
                    "ProContent",
                    false,
                    TOOLBAR_INK,
                );
                egui::Popup::menu(&content).show(|ui| {
                    ui.label(self.tr("ProContent is not connected", "ProContent не подключён"));
                    if ui
                        .button(self.tr("Open media library", "Открыть медиатеку"))
                        .clicked()
                    {
                        self.ui_state.media_visible = true;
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
                    rect(middle + 73.0, 50.0),
                    "media",
                    Icon::Media,
                    self.tr("Media", "Медиа"),
                    false,
                    TOOLBAR_INK,
                )
                .clicked()
                {
                    self.ui_state.media_visible = !self.ui_state.media_visible;
                }
                if button_at(
                    ui,
                    rect(middle + 130.0, 50.0),
                    "looks",
                    Icon::LookDefault,
                    self.tr("Default", "Основной"),
                    self.ui_state.looks_open,
                    TOOLBAR_INK,
                )
                .clicked()
                {
                    self.ui_state.looks_open = true;
                }
                let live = button_at(
                    ui,
                    rect(middle + 187.0, 50.0),
                    "live",
                    Icon::Live,
                    self.tr("Live", "Эфир"),
                    false,
                    TOOLBAR_INK,
                );
                egui::Popup::menu(&live).show(|ui| {
                    ui.label(self.tr(
                        "Recording and streaming require the capture module",
                        "Для записи и трансляции нужен модуль захвата",
                    ));
                    if ui
                        .button(self.tr("Screen settings…", "Настройки экранов…"))
                        .clicked()
                    {
                        self.show_screens = true;
                        ui.close();
                    }
                });
                let snapshot = self.client.snapshot();
                for (x, role, en, ru) in [
                    (
                        middle + 247.0,
                        ScreenRole::Audience,
                        "Audience",
                        "Аудитория",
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
                        rect(x, 60.0),
                        en,
                        Icon::Circle,
                        self.tr(en, ru),
                        false,
                        TOOLBAR_INK,
                    );
                    let center = response.rect.center_top() + Vec2::new(0.0, 14.0 * scale);
                    ui.painter()
                        .circle_filled(center, 8.0 * scale, TOOLBAR_COLOR);
                    if enabled {
                        ui.painter().circle_filled(center, 6.0 * scale, GREEN);
                    } else {
                        ui.painter().circle_stroke(
                            center,
                            5.5 * scale,
                            Stroke::new(2.0 * scale, Color32::from_rgb(255, 87, 79)),
                        );
                    }
                    if response.clicked() {
                        self.toggle_output(role);
                    }
                }
                let notifications = button_at(
                    ui,
                    rect(bar.width() / scale - 140.0, 80.0),
                    "notifications",
                    Icon::Notifications,
                    self.tr("Notifications", "Уведомления"),
                    false,
                    TOOLBAR_INK,
                );
                let has_alert = snapshot.error.is_some()
                    || snapshot.command_error.is_some()
                    || snapshot.state.last_error.is_some()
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
                    ui.strong(self.tr("Notifications", "Уведомления"));
                    let mut any = false;
                    for error in [
                        snapshot.error.as_deref(),
                        snapshot.command_error.as_deref(),
                        snapshot.state.last_error.as_deref(),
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
                    if !any {
                        ui.label(self.tr("No new notifications", "Новых уведомлений нет"));
                    }
                });
                let status = button_at(
                    ui,
                    rect(bar.width() / scale - 60.0, 60.0),
                    "status",
                    Icon::Status,
                    self.tr("Status", "Статус"),
                    false,
                    TOOLBAR_INK,
                );
                let center = status.rect.center_top() + Vec2::new(0.0, 14.0 * scale);
                ui.painter().circle_filled(center, 12.0 * scale, ORANGE);
                Icon::Status.paint(ui, center, 19.0 * scale, Color32::WHITE);
                egui::Popup::menu(&status).width(330.0).show(|ui| {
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
                    if let Some(media) = &snapshot.state.media {
                        ui.add(
                            egui::Label::new(format!(
                                "{}: {}",
                                self.tr("Media", "Медиа"),
                                media.name
                            ))
                            .wrap(),
                        );
                    } else {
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
                    if ui.button(self.tr("Settings…", "Настройки…")).clicked() {
                        self.show_settings = true;
                        ui.close();
                    }
                    if ui
                        .button(self.tr("Application menu   F10", "Меню приложения   F10"))
                        .clicked()
                    {
                        self.ui_state.application_menu_open = true;
                        ui.close();
                    }
                });
            });
        self.application_menu_window(root.ctx());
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
                    context
                        .memory(|memory| memory.area_rect(egui::Id::new("application-menu-window")))
                        .is_some()
                );
                assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
            }
        }
    }
}
