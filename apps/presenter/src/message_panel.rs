//! Named message templates. Timer references are stable ids, independent of
//! the display label. The show process owns a snapshot of the last sent preset.
use super::{
    control_bin::{self, Edit, Rename, inline},
    show_panel::*,
    toolbar::menu,
    *,
};
use egui::{Align2, FontId, Rect as Area, Ui, vec2};

fn dropdown(ui: &mut Ui, rect: Area, label: &str, key: &str, field: bool) -> egui::Response {
    let response = ui.interact(rect, ui.id().with(key), Sense::click());
    ui.painter().rect(
        rect,
        1.,
        Color32::from_gray(if field {
            34
        } else if response.hovered() {
            124
        } else {
            108
        }),
        Stroke::new(1., Color32::from_gray(93)),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .with_clip_rect(
            Area::from_min_max(rect.min, rect.max - vec2(19., 0.)).intersect(ui.clip_rect()),
        )
        .text(
            rect.left_center() + vec2(6., 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.),
            Color32::from_gray(if field { 149 } else { 238 }),
        );
    let point = rect.right_center() - vec2(9., 0.);
    if field {
        ui.painter().rect_filled(
            Area::from_center_size(point, vec2(18., 22.)),
            0.,
            Color32::from_gray(94),
        );
    }
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            point - vec2(5., 2.),
            point + vec2(5., -2.),
            point + vec2(0., 3.),
        ],
        Color32::from_gray(222),
        Stroke::NONE,
    ));
    response
}

fn append_token(preset: &mut MessagePreset, key: &str) {
    if !preset.body.is_empty() && !preset.body.ends_with(char::is_whitespace) {
        preset.body.push(' ');
    }
    preset.body.push_str(key);
}

fn display_tokens(preset: &MessagePreset, ru: bool) -> Vec<(String, String)> {
    let mut list = vec![
        (
            "{name}".into(),
            if ru { "Название" } else { "Name" }.to_owned(),
        ),
        (
            "{message}".into(),
            if ru { "Сообщение" } else { "Message" }.to_owned(),
        ),
        ("{room}".into(), if ru { "Зал" } else { "Room" }.to_owned()),
        (
            "{clock}".into(),
            if ru {
                "Системные часы"
            } else {
                "System Clock"
            }
            .to_owned(),
        ),
    ];
    for t in &preset.timers {
        list.push((MessagePreset::timer_key(&t.id), t.name.clone()));
    }
    list
}

fn edit_message(ui: &mut Ui, m: &mut MessagePreset, ru: bool) {
    let names = display_tokens(m, ru);
    // Display the token's readable caption inside brackets and preserve the id
    // when a different timer has the same caption.
    let mut text = m.body.clone();
    let mut friendly = Vec::<(String, String)>::new();
    for (key, label) in names {
        let mut caption = format!("‹{label}›");
        let mut i = 2;
        while friendly.iter().any(|(_, v)| v == &caption) {
            caption = format!("‹{label} {i}›");
            i += 1;
        }
        text = text.replace(&key, &caption);
        friendly.push((key, caption));
    }
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, width: f32| {
        let mut job = egui::text::LayoutJob::default();
        let plain = egui::TextFormat {
            font_id: FontId::proportional(12.),
            color: Color32::WHITE,
            ..Default::default()
        };
        let token = egui::TextFormat {
            background: Color32::from_rgb(11, 89, 158),
            ..plain.clone()
        };
        let mut rest = buf.as_str();
        while let Some((before, suffix)) = rest.split_once('‹') {
            job.append(before, 0., plain.clone());
            if let Some((name, next)) = suffix.split_once('›') {
                job.append(&format!("‹{name}›"), 0., token.clone());
                rest = next;
            } else {
                job.append("‹", 0., plain.clone());
                rest = suffix;
                break;
            }
        }
        job.append(rest, 0., plain);
        job.wrap.max_width = width;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let response = ui.add(
        egui::TextEdit::multiline(&mut text)
            .id(ui.id().with("message-body"))
            .char_limit(14000)
            .desired_width(ui.available_width())
            .desired_rows(4)
            .min_size(vec2(ui.available_width(), 70.))
            .layouter(&mut layouter),
    );
    if response.changed() {
        for (key, caption) in friendly {
            text = text.replace(&caption, &key);
        }
        m.body = text;
        m.timers
            .retain(|t| m.body.contains(&MessagePreset::timer_key(&t.id)));
        m.formats
            .retain(|id, _| m.timers.iter().any(|t| t.id == *id));
        if m.timers.is_empty() {
            m.until_timer = false;
        }
    }
}
fn token_menu(ui: &mut Ui, m: &mut MessagePreset, live: &LiveState, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    let r = dropdown(ui, bar, tr("Add token…", "Добавить токен…"), "token", true);
    egui::Popup::menu(&r)
        .frame(menu::menu_frame_for(true))
        .width(bar.width() - 3.)
        .gap(0.)
        .show(|ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(bar.width() - 9.);
            for (key, name) in display_tokens(m, ru).into_iter().take(4) {
                if ui.button(name).clicked() {
                    append_token(m, &key);
                    ui.close();
                }
            }
            ui.menu_button(tr("Timers", "Таймеры"), |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(162.);
                if live.timers.is_empty() {
                    ui.weak(tr("No timers", "Таймеров нет"));
                }
                for timer in &live.timers {
                    if ui.button(&timer.name).clicked() {
                        if !m.timers.iter().any(|t| t.id == timer.id) && m.timers.len() < 32 {
                            let mut t = timer.clone();
                            t.reset();
                            m.timers.push(t);
                        }
                        append_token(m, &MessagePreset::timer_key(&timer.id));
                        ui.close();
                    }
                }
            });
        });
}
fn select_theme(app: &mut App, ui: &mut Ui, m: &mut MessagePreset, ru: bool) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::hover());
    let thumb = Area::from_min_size(row.min + vec2(71., 0.), vec2(91., 52.));
    ui.painter().text(
        thumb.left_center() - vec2(5., 0.),
        Align2::RIGHT_CENTER,
        if ru { "Тема:" } else { "Theme:" },
        FontId::proportional(12.),
        Color32::LIGHT_GRAY,
    );
    checkerboard(ui, thumb);
    if let Some(template) = m
        .theme
        .as_deref()
        .and_then(|id| app.workspace.look_slide(id, "Theme"))
    {
        app.renderer
            .paint_slide(ui, thumb, template, &RenderOptions::default());
    }
    ui.painter()
        .rect_stroke(thumb, 0., Stroke::new(1., MUTED), egui::StrokeKind::Inside);
    Icon::ChevronDown.paint(ui, thumb.right_center() + vec2(6., 0.), 11., MUTED);
    let hit = ui.interact(
        thumb.expand2(vec2(9., 0.)),
        ui.id().with("message-theme"),
        Sense::click(),
    );
    egui::Popup::from_toggle_button_response(&hit)
        .width(374.)
        .show(|ui| {
            ui.set_width(374.);
            ui.horizontal(|ui| {
                ui.heading(if ru { "Темы" } else { "Themes" });
                if ui
                    .button(if ru { "Без темы" } else { "No theme" })
                    .clicked()
                {
                    m.theme = None;
                    ui.close();
                }
                if ui
                    .button("+")
                    .on_hover_text(if ru {
                        "Добавить тему"
                    } else {
                        "New theme"
                    })
                    .clicked()
                {
                    app.remember_main_document();
                    app.create_document_kind(
                        "Theme",
                        if ru {
                            "Новая тема"
                        } else {
                            "New Theme"
                        },
                    );
                    ui.close();
                }
            });
            egui::ScrollArea::vertical()
                .max_height(353.)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for p in app
                            .workspace
                            .presentations
                            .iter()
                            .filter(|p| p.category == "Theme")
                        {
                            for s in &p.slides {
                                let (r, b) =
                                    ui.allocate_exact_size(vec2(114., 87.), Sense::click());
                                let thumb = Area::from_min_size(r.min, vec2(114., 64.));
                                checkerboard(ui, thumb);
                                app.renderer
                                    .paint_slide(ui, thumb, s, &RenderOptions::default());
                                if b.hovered() || m.theme.as_ref() == Some(&s.id) {
                                    ui.painter().rect_stroke(
                                        thumb,
                                        2.,
                                        Stroke::new(2., BLUE),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                ui.painter()
                                    .with_clip_rect(r.intersect(ui.clip_rect()))
                                    .text(
                                        r.center_bottom() - vec2(0., 2.),
                                        Align2::CENTER_BOTTOM,
                                        &p.name,
                                        FontId::proportional(12.),
                                        Color32::WHITE,
                                    );
                                if b.clicked() {
                                    m.theme = Some(s.id.clone());
                                    ui.close();
                                }
                            }
                        }
                    });
                });
        });
}
fn duration_menu(ui: &mut Ui, m: &mut MessagePreset, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
    ui.painter().text(
        row.left_center() + vec2(66., 0.),
        Align2::RIGHT_CENTER,
        tr("Dismiss:", "Закрывать:"),
        FontId::proportional(12.),
        Color32::LIGHT_GRAY,
    );
    let label = if m.until_timer {
        tr("When timer ends", "Когда время таймера истекло").to_owned()
    } else if let Some(n) = m.seconds {
        if ru {
            format!("Через {n} сек.")
        } else {
            format!("After {n} s")
        }
    } else {
        tr("Manually", "Вручную").into()
    };
    let r = Area::from_min_size(
        row.min + vec2(71., 0.),
        vec2(
            (row.width() - 71.).min(if m.until_timer { 228. } else { 150. }),
            22.,
        ),
    );
    let hit = dropdown(ui, r, &label, "dismiss", false);
    egui::Popup::menu(&hit)
        .gap(0.)
        .frame(menu::menu_frame_for(true))
        .width(218.)
        .show(|ui| {
            menu::desktop_menu_style(ui);
            if ui
                .selectable_label(
                    !m.until_timer && m.seconds.is_none(),
                    tr("Manually", "Вручную"),
                )
                .clicked()
            {
                m.seconds = None;
                m.until_timer = false;
                ui.close();
            }
            if ui
                .add_enabled(
                    !m.timers.is_empty(),
                    egui::Button::new(tr("When timer ends", "Когда время таймера истекло"))
                        .selected(m.until_timer),
                )
                .clicked()
            {
                m.until_timer = true;
                m.seconds = None;
                ui.close();
            }
            ui.menu_button(
                tr("After time", "По истечении времени"),
                |ui| {
                    for n in [5, 10, 15, 20, 30, 45, 60] {
                        if ui
                            .selectable_label(
                                m.seconds == Some(n),
                                if ru {
                                    format!("{n} сек.")
                                } else {
                                    format!("{n} s")
                                },
                            )
                            .clicked()
                        {
                            m.seconds = Some(n);
                            m.until_timer = false;
                            ui.close();
                        }
                    }
                },
            );
        });
}
fn message_settings(app: &mut App, ui: &mut Ui, m: &mut MessagePreset, live: &LiveState, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    desktop_timers::style(ui);
    ui.spacing_mut().item_spacing = vec2(3., 5.);
    ui.set_width(ui.available_width());
    edit_message(ui, m, ru);
    token_menu(ui, m, live, ru);
    select_theme(app, ui, m, ru);
    duration_menu(ui, m, ru);
    ui.horizontal(|ui| {
        ui.add_space(66.);
        ui.add_enabled(
            false,
            egui::Checkbox::new(
                &mut false,
                tr("Show web notifications", "Показать веб-уведомления"),
            ),
        )
        .on_disabled_hover_text(tr("No web service connected", "Веб-сервис не подключён"));
    });
    for (key, title, value) in [
        ("{room}", tr("Room", "Зал"), &mut m.room),
        ("{message}", tr("Message", "Сообщение"), &mut m.value),
    ] {
        if m.body.contains(key) {
            ui.label(title);
            ui.add(
                egui::TextEdit::singleline(value)
                    .char_limit(240)
                    .desired_width(ui.available_width()),
            );
        }
    }
    for timer in &mut m.timers {
        ui.push_id(timer.id.clone(), |ui| {
            let exists = live.timers.iter().any(|t| t.id == timer.id);
            ui.label(&timer.name);
            if !exists {
                ui.colored_label(Color32::LIGHT_RED, tr("Timer removed", "Таймер удалён"));
                return;
            }
            let (r, _) = ui.allocate_exact_size(
                vec2(
                    ui.available_width(),
                    if timer.timing.elapsed { 114. } else { 88. },
                ),
                Sense::hover(),
            );
            desktop_timers::configuration(ui, r, timer, ru, false);
            let mut f = m
                .formats
                .get(&timer.id)
                .copied()
                .unwrap_or(StageTimerFormat::HoursMinutesSeconds);
            let old = f;
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 250.).clamp(0., 102.));
                ui.selectable_value(&mut f, StageTimerFormat::HoursMinutesSeconds, "hh:mm:ss");
                ui.selectable_value(&mut f, StageTimerFormat::MinutesSeconds, "mm:ss");
                ui.selectable_value(&mut f, StageTimerFormat::Seconds, "ss");
            });
            if f != old {
                m.formats.insert(timer.id.clone(), f);
            }
        });
    }
}

fn add(items: &mut Vec<MessagePreset>, bin: &mut control_bin::Bin, ru: bool) {
    if items.len() >= 256 {
        return;
    }
    let item = MessagePreset::new(if ru {
        "Новое сообщение"
    } else {
        "New Message"
    });
    bin.selected = item.id.clone();
    bin.name = Some(Rename::new(&item.id, &item.name));
    bin.collapsed = false;
    bin.details_collapsed = false;
    items.push(item);
}

impl App {
    pub(super) fn messages_panel(&mut self, ui: &mut Ui, conn: &client::Connection) {
        let mut bin = std::mem::take(&mut self.ui_state.message_bin);
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut items = self.workspace.settings.message_presets.clone();
        // Old workspaces used a vector of strings. Convert it lazily on edit.
        for (index, text) in self.workspace.settings.messages.iter().enumerate() {
            let mut item =
                MessagePreset::new(&format!("{} {}", tr("Message", "Сообщение"), index + 1));
            item.id = format!("legacy-message-{index}");
            item.body = text.clone();
            items.push(item);
        }
        let before = items.clone();
        let live = conn.state.message_run.as_ref().map(|v| &v.preset.id);
        let active = live.is_some() || !conn.state.message.is_empty();
        let r = ui.available_rect_before_wrap();
        ui.painter().rect_filled(r, 0., SURFACE);
        if let Some(pos) = control_bin::last_press(ui.ctx()) {
            bin.focused = r.contains(pos);
        }
        let head = Area::from_min_size(r.min, vec2(r.width(), 22.));
        title(ui, head, tr("MESSAGES", "СООБЩЕНИЯ"));
        let h = if bin.collapsed {
            26.
        } else {
            (r.height() * 0.168).clamp(32., 165.)
        };
        let list = Area::from_min_size(head.left_bottom(), vec2(r.width(), h));
        if items.is_empty() {
            if empty(
                ui,
                Area::from_min_max(head.left_bottom(), r.max),
                tr("Add Message", "Добавить сообщение"),
            )
            .clicked()
            {
                add(&mut items, &mut bin, ru);
            }
            if active
                && button(
                    ui,
                    head.right_center() - vec2(13., 0.),
                    Icon::Clear,
                    "clear-message",
                    tr("Clear message", "Убрать сообщение"),
                )
                .clicked()
            {
                self.client.command(Command::Clear {
                    layer: Some(Layer::Messages),
                });
            }
        } else {
            if button(
                ui,
                head.right_center() - vec2(14., 0.),
                if bin.collapsed {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronUp
                },
                "msg-list-toggle",
                tr("Messages", "Сообщения"),
            )
            .clicked()
            {
                bin.collapsed = !bin.collapsed;
            }
            if button(
                ui,
                head.right_center() - vec2(40., 0.),
                Icon::Plus,
                "msg-new",
                tr("Add message", "Добавить сообщение"),
            )
            .clicked()
            {
                add(&mut items, &mut bin, ru);
            }
            if !items.iter().any(|m| m.id == bin.selected) {
                bin.selected = items[0].id.clone();
            }
            let mut edit = bin.command.take();
            let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(list));
            sub.set_clip_rect(list.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .id_salt("message-list")
                .max_height(h)
                .show(&mut sub, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for item in &mut items {
                        if bin.collapsed && item.id != bin.selected {
                            continue;
                        }
                        let (r, hit) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
                        if hit.clicked() || hit.secondary_clicked() {
                            bin.selected.clone_from(&item.id);
                        }
                        if hit.double_clicked() {
                            bin.name = Some(Rename::new(&item.id, &item.name));
                        }
                        if bin.selected == item.id || hit.hovered() {
                            ui.painter().rect_filled(
                                r,
                                0.,
                                if bin.focused {
                                    SELECTED
                                } else {
                                    Color32::from_gray(90)
                                },
                            );
                        }
                        if live == Some(&item.id) {
                            ui.painter().rect_stroke(
                                r,
                                0.,
                                Stroke::new(2., ORANGE),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if bin.name.as_ref().is_some_and(|n| n.id == item.id) {
                            if let Some(value) = inline(ui, r.shrink2(vec2(8., 3.)), &mut bin.name)
                            {
                                item.name = value;
                            }
                        } else {
                            ui.painter()
                                .with_clip_rect(r.intersect(ui.clip_rect()))
                                .text(
                                    r.left_center() + vec2(10., 0.),
                                    Align2::LEFT_CENTER,
                                    &item.name,
                                    FontId::proportional(12.),
                                    Color32::from_gray(234),
                                );
                        }
                        egui::Popup::context_menu(&hit)
                            .frame(menu::menu_frame_for(true))
                            .show(|ui| {
                                menu::desktop_menu_style(ui);
                                ui.set_width(191.);
                                if ui.button(tr("Rename", "Переименовать")).clicked() {
                                    edit = Some(Edit::Name);
                                    ui.close();
                                }
                                ui.separator();
                                if let Some(cmd) = control_bin::operations(
                                    ui,
                                    ru,
                                    bin.copy_message.is_some(),
                                    false,
                                ) {
                                    edit = Some(cmd);
                                }
                            });
                    }
                });
            if let Some(edit) = edit
                && let Some(i) = items.iter().position(|m| m.id == bin.selected)
            {
                match edit {
                    Edit::Name => bin.name = Some(Rename::new(&items[i].id, &items[i].name)),
                    Edit::Cut | Edit::Copy | Edit::Delete => {
                        if !matches!(edit, Edit::Delete) {
                            bin.copy_message = Some(items[i].clone());
                        }
                        if !matches!(edit, Edit::Copy) {
                            items.remove(i);
                            bin.name = None;
                        }
                    }
                    Edit::Duplicate | Edit::Paste if items.len() < 256 => {
                        let source = if matches!(edit, Edit::Duplicate) {
                            Some(&items[i])
                        } else {
                            bin.copy_message.as_ref()
                        };
                        if let Some(m) = source {
                            let mut next = m.clone();
                            next.id = new_id();
                            next.name.push_str(tr(" copy", " — копия"));
                            bin.selected.clone_from(&next.id);
                            items.push(next);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(m) = items.iter_mut().find(|m| m.id == bin.selected) {
                let bar = Area::from_min_size(list.left_bottom(), vec2(list.width(), 22.));
                let details = Area::from_min_max(bar.left_bottom(), r.max - vec2(0., 30.));
                ui.painter().rect_filled(bar, 0., Color32::from_gray(33));
                ui.painter().rect_filled(details, 0., DETAIL);
                ui.painter().text(
                    bar.left_center() + vec2(7., 0.),
                    Align2::LEFT_CENTER,
                    tr("MESSAGE DETAILS", "ПОДРОБНОСТИ СООБЩЕНИЯ"),
                    FontId::proportional(11.),
                    MUTED,
                );
                let hit = ui.interact(
                    Area::from_min_size(bar.right_top() - vec2(92., 0.), vec2(88., 22.)),
                    ui.id().with("msg-edit"),
                    Sense::click(),
                );
                ui.painter().text(
                    hit.rect.left_center(),
                    Align2::LEFT_CENTER,
                    tr("Edit", "Редактир."),
                    FontId::proportional(12.),
                    Color32::LIGHT_GRAY,
                );
                if bin.details_collapsed {
                    Icon::ChevronDown.paint(ui, bar.right_center() - vec2(14., 0.), 14., MUTED);
                } else {
                    Icon::ChevronUp.paint(ui, bar.right_center() - vec2(14., 0.), 14., MUTED);
                }
                if hit.clicked() {
                    bin.details_collapsed = !bin.details_collapsed;
                }
                if !bin.details_collapsed {
                    let inner = details.shrink2(vec2(8., 4.));
                    let mut sub = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner)
                            .id_salt(("message-detail", &m.id)),
                    );
                    sub.set_clip_rect(inner.intersect(ui.clip_rect()));
                    egui::ScrollArea::vertical()
                        .max_height(inner.height())
                        .auto_shrink([false, false])
                        .show(&mut sub, |ui| {
                            message_settings(self, ui, m, &conn.state, ru)
                        });
                }
                let clear = live == Some(&m.id);
                let bounds = Area::from_min_size(r.right_bottom() - vec2(86., 26.), vec2(80., 22.));
                let can_show = conn.connected
                    && (clear
                        || !m.body.trim().is_empty()
                            && m.timers
                                .iter()
                                .all(|t| conn.state.timers.iter().any(|s| s.id == t.id)));
                let mut footer = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
                let send = footer.add_enabled(
                    can_show,
                    egui::Button::new(if clear {
                        tr("Clear", "Скрыть")
                    } else {
                        tr("Show", "Показать")
                    })
                    .fill(Color32::from_gray(102))
                    .min_size(bounds.size()),
                );
                if send.clicked() {
                    self.client.command(if clear {
                        Command::Clear {
                            layer: Some(Layer::Messages),
                        }
                    } else {
                        m.command(&self.workspace)
                    });
                }
                let at = r.left_bottom() + vec2(16., -15.);
                if button(
                    ui,
                    at,
                    Icon::Clear,
                    "clear-all",
                    tr("Clear Messages", "Убрать сообщения"),
                )
                .clicked()
                    && active
                {
                    self.client.command(Command::Clear {
                        layer: Some(Layer::Messages),
                    });
                }
                if button(
                    ui,
                    at + vec2(27., 0.),
                    Icon::Message,
                    "copy-message",
                    tr("Copy message text", "Копировать текст сообщения"),
                )
                .clicked()
                {
                    ui.ctx()
                        .copy_text(m.resolve(&conn.state.timers, chrono::Local::now()));
                }
            }
        }
        if before != items && items.len() <= 256 && items.iter().all(|m| m.validate().is_ok()) {
            self.checkpoint();
            self.workspace.settings.messages.clear();
            self.workspace.settings.message_presets = items;
        }
        self.ui_state.message_bin = bin;
    }
}
