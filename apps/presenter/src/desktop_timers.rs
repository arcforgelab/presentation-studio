//! Show controls use the live timer id for all interaction. More than one row
//! may be expanded. Only an active input buffer lives in the operator.
use super::*;
use TimerAction as Action;
use TimerKind as Kind;
use egui::{Align2, FontId, Pos2, Rect as BoxRect, Response, Ui, vec2};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Panel {
    expanded: HashSet<String>,
    fresh: Option<String>,
}

pub(super) fn hms(n: u64) -> String {
    format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
}
fn clock_label(timer: &ShowTimer, pad: bool) -> String {
    let minute = timer.local_minute.unwrap_or(0);
    let hour = minute / 60 % 12;
    let hour = if hour == 0 { 12 } else { hour };
    let hour = if pad {
        format!("{hour:02}")
    } else {
        hour.to_string()
    };
    format!("{hour}:{:02}:{:02}", minute % 60, timer.timing.local_second)
}

fn action(ui: &mut Ui, area: BoxRect, key: &str, tip: &str) -> Response {
    let button = ui.interact(area, ui.id().with(key), Sense::click());
    if button.hovered() {
        ui.painter()
            .rect_filled(area, 2., Color32::from_white_alpha(19));
    }
    button
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tip));
    button.on_hover_text(tip)
}

fn symbol(ui: &Ui, p: Pos2, kind: Kind, color: Color32) {
    let line = Stroke::new(1.25, color);
    if kind == Kind::Countdown {
        Icon::Timer.paint(ui, p, 17., color);
        return;
    }
    let q = ui.painter();
    q.circle_stroke(p + vec2(0., 1.), 6., line);
    q.line_segment([p + vec2(0., -3.), p + vec2(0., 1.)], line);
    if kind == Kind::Clock {
        for s in [-1., 1.] {
            q.line_segment([p + vec2(4. * s, -7.), p + vec2(7. * s, -4.)], line);
            q.line_segment([p + vec2(4. * s, 5.), p + vec2(6. * s, 7.)], line);
        }
        q.line_segment([p + vec2(0., 1.), p + vec2(3., 2.)], line);
    } else {
        q.hline(p.x - 2.5..=p.x + 2.5, p.y - 7., line);
        q.line_segment([p + vec2(0., -7.), p + vec2(0., -5.)], line);
    }
}

fn edit(
    ui: &mut Ui,
    area: BoxRect,
    key: &str,
    initial: String,
    hint: &str,
    focus: bool,
) -> Option<String> {
    let id = ui.id().with(key);
    let cache = id.with("editing");
    let mut value = ui
        .data(|d| d.get_temp::<String>(cache))
        .unwrap_or_else(|| initial.clone());
    let output = ui.place(
        area,
        egui::TextEdit::singleline(&mut value)
            .font(FontId::proportional(12.))
            .id(id)
            .hint_text(hint)
            .char_limit(if key == "name" { 240 } else { 16 })
            .desired_width(area.width())
            .min_size(area.size())
            .horizontal_align(
                if key != "name" && area.width() >= 110. && hint.is_empty() {
                    egui::Align::Center
                } else {
                    egui::Align::Min
                },
            )
            .margin(egui::Margin::symmetric(2, 1)),
    );
    let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if focus || output.gained_focus() {
        super::creation::select_name(ui.ctx(), &output, &value);
    }
    if cancel || output.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(cache));
        if !cancel && value != initial {
            return Some(value.trim().to_owned());
        }
    } else if output.has_focus() || focus {
        ui.data_mut(|d| {
            d.insert_temp(cache, value);
        });
    } else {
        ui.data_mut(|d| d.remove::<String>(cache));
    }
    None
}

pub(super) fn combo(
    ui: &mut Ui,
    area: BoxRect,
    id: &str,
    names: &[&str],
    selected: usize,
    icon: bool,
) -> usize {
    let button = ui.interact(area, ui.id().with(id), Sense::click());
    let mut value = selected;
    let popup = egui::Popup::from_toggle_button_response(&button);
    ui.painter().rect_filled(
        area,
        0.,
        Color32::from_gray(if button.hovered() { 125 } else { 108 }),
    );
    let kinds = [Kind::Countdown, Kind::Clock, Kind::Elapsed];
    let paint = |ui: &Ui, row: BoxRect, idx: usize| {
        if icon {
            symbol(
                ui,
                row.left_center() + vec2(12., 0.),
                kinds[idx],
                Color32::WHITE,
            );
        }
        let text = names[idx];
        let avail = row.width() - if icon { 40. } else { 20. };
        let mut size = 12.;
        let font = FontId::proportional(size);
        let measured = ui
            .painter()
            .layout_no_wrap(text.into(), font, Color32::WHITE)
            .size()
            .x;
        if measured > avail {
            size = (size * avail / measured).max(10.);
        }
        ui.painter()
            .with_clip_rect(row.intersect(ui.clip_rect()))
            .text(
                row.left_center() + vec2(if icon { 22. } else { 7. }, 0.),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(size),
                Color32::WHITE,
            );
    };
    paint(ui, area, value);
    let a = area.right_center() - vec2(10., 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![a - vec2(5., 2.), a + vec2(5., -2.), a + vec2(0., 3.)],
        Color32::from_gray(222),
        Stroke::NONE,
    ));
    popup
        .width(area.width())
        .gap(0.)
        .frame(
            egui::Frame::new()
                .fill(Color32::from_gray(33))
                .stroke(Stroke::new(1., Color32::from_gray(89))),
        )
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_width(area.width());
            for idx in 0..names.len() {
                let (row, hit) = ui.allocate_exact_size(vec2(area.width(), 22.), Sense::click());
                if idx == value || hit.hovered() {
                    ui.painter()
                        .rect_filled(row, 0., Color32::from_rgb(24, 78, 135));
                }
                paint(ui, row, idx);
                if hit.clicked() {
                    value = idx;
                    ui.close();
                }
            }
            let delta = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    1i32
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            });
            value = (value as i32 + delta).clamp(0, names.len() as i32 - 1) as usize;
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                ui.close();
            }
        });
    value
}

/// Also used by the timer action inspector in a macro.
pub(super) fn configuration(
    ui: &mut Ui,
    area: BoxRect,
    timer: &mut ShowTimer,
    ru: bool,
    compact: bool,
) {
    let tr = |e, r| if ru { r } else { e };
    let label_w = if compact {
        0.
    } else {
        // The narrowest desktop pane is 280 points. Reserve the full Russian
        // duration label even when the scrollbar is visible.
        (area.width() - 210.).clamp(if ru { 88. } else { 73. }, 111.)
    };
    let x = area.left() + label_w;
    let left_space = area.right() - x - 5.;
    let field = |y: f32, w: f32| {
        BoxRect::from_min_size(egui::pos2(x, area.top() + y), vec2(w.min(left_space), 22.))
    };
    let label = |ui: &Ui, y: f32, s: &str| {
        if !compact {
            let font = FontId::proportional(if label_w < 93. { 11. } else { 12. });
            ui.painter().text(
                egui::pos2(x - 5., area.top() + y + 11.),
                Align2::RIGHT_CENTER,
                s,
                font,
                Color32::from_gray(160),
            );
        }
    };
    let kinds = [Kind::Countdown, Kind::Clock, Kind::Elapsed];
    let choices = [
        tr("Countdown timer", "Таймер обратного отсчета"),
        tr("Countdown to time", "Отсчет до времени"),
        tr("Elapsed time", "Прошедшее время"),
    ];
    let kind = timer.kind();
    let width = if compact {
        left_space
    } else {
        match kind {
            Kind::Countdown => 198.,
            Kind::Clock => 157.,
            Kind::Elapsed => 155.,
        }
    };
    label(ui, 8., tr("Type:", "Тип:"));
    let mode = combo(
        ui,
        field(if compact { 5. } else { 8. }, width),
        "kind",
        &choices,
        kinds.iter().position(|k| *k == kind).unwrap(),
        !compact,
    );
    timer.select_kind(kinds[mode]);
    // The action inspector places both values side by side, with small captions
    // below them. Both layouts share the very same parsing and commit path.
    let y = if compact { 32. } else { 37. };
    let first = field(y, if compact { 114. } else { 80. });
    let second = if compact {
        BoxRect::from_min_max(
            first.right_top() + vec2(5., 0.),
            egui::pos2(area.right() - 5., first.bottom()),
        )
    } else if timer.timing.elapsed {
        field(64., if ru { 112. } else { 80. })
    } else {
        field(y, 72.).translate(vec2(86., 0.))
    };
    if compact {
        let (one, two) = match timer.kind() {
            Kind::Countdown => (tr("Duration", "Продолжительность"), ""),
            Kind::Elapsed => (tr("Start", "Начало"), tr("End", "Окончание")),
            Kind::Clock => (tr("Time", "Время"), tr("Format", "Формат")),
        };
        for (field, label) in [(first, one), (second, two)] {
            ui.painter().text(
                field.center_bottom() + vec2(0., 2.),
                Align2::CENTER_TOP,
                label,
                FontId::proportional(9.5),
                Color32::from_gray(211),
            );
        }
    }
    let mut flag_y = if compact { 67. } else { 65. };
    if let Some(minute) = timer.local_minute {
        label(ui, y, tr("Time:", "Время:"));
        if let Some(text) = edit(ui, first, "target", clock_label(timer, true), "", false)
            && let Some((m, s)) = ShowTimer::parse_clock(&text, minute >= 720)
        {
            timer.local_minute = Some(m);
            timer.timing.local_second = s;
        }
        let minute = timer.local_minute.unwrap_or(minute);
        let period = combo(
            ui,
            second,
            "period",
            &["AM", "PM"],
            usize::from(minute >= 720),
            false,
        );
        timer.local_minute = Some(minute % 720 + 720 * period as u16);
    } else {
        let elapsed = timer.timing.elapsed;
        label(
            ui,
            y,
            if elapsed {
                tr("Start:", "Начало:")
            } else {
                tr("Duration:", "Длительность:")
            },
        );
        if let Some(text) = edit(
            ui,
            first,
            "duration",
            hms(timer.duration_seconds as u64),
            "",
            false,
        ) && let Some(seconds) = ShowTimer::parse_duration(&text)
        {
            timer.duration_seconds = seconds;
        }
        if elapsed {
            label(ui, 64., tr("End:", "Окончание:"));
            let value = timer
                .timing
                .end_seconds
                .map(|s| hms(s as u64))
                .unwrap_or_default();
            if let Some(text) = edit(
                ui,
                second,
                "end",
                value,
                tr("No limit", "Без ограничения"),
                false,
            ) {
                if text.is_empty() {
                    timer.timing.end_seconds = None;
                } else if let Some(end) = ShowTimer::parse_duration(&text) {
                    timer.timing.end_seconds = Some(end);
                }
            }
            if !compact {
                flag_y += 27.;
            }
        }
    }
    let flag = field(flag_y, 14.).translate(vec2(if compact { 6. } else { 0. }, 0.));
    let hit = ui.interact(
        BoxRect::from_min_max(flag.min, egui::pos2(area.right(), flag.bottom())),
        ui.id().with("overtime"),
        Sense::click(),
    );
    if hit.clicked() {
        timer.timing.allow_overrun = !timer.timing.allow_overrun;
    }
    let r = BoxRect::from_min_size(flag.min + vec2(0., 1.), Vec2::splat(14.));
    ui.painter().rect(
        r,
        0.,
        Color32::from_gray(33),
        Stroke::new(1., Color32::from_gray(105)),
        egui::StrokeKind::Inside,
    );
    if timer.timing.allow_overrun {
        ui.painter().line(
            vec![
                r.min + vec2(3., 7.),
                r.min + vec2(6., 10.),
                r.min + vec2(12., 3.),
            ],
            Stroke::new(1.8, Color32::from_gray(220)),
        );
    }
    let caption = tr("Allow overrun", "Продолжение отсчета в минус");
    let size = if left_space < 204. { 10.5 } else { 12. };
    ui.painter()
        .with_clip_rect(area.intersect(ui.clip_rect()))
        .text(
            r.right_center() + vec2(5., 0.),
            Align2::LEFT_CENTER,
            caption,
            FontId::proportional(size),
            Color32::from_gray(if hit.hovered() { 222 } else { 162 }),
        );
    hit.on_hover_text(caption);
}

fn render_control(ui: &Ui, center: Pos2, reset: bool, stop: bool, color: Color32) {
    let triangle = |x: f32, s: f32| {
        let p = center + vec2(x, 0.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![p + vec2(-s, -s), p + vec2(-s, s), p + vec2(s, 0.)],
            color,
            Stroke::NONE,
        ));
    };
    if reset {
        ui.painter().line_segment(
            [center - vec2(6., 5.8), center + vec2(-6., 5.8)],
            Stroke::new(2.2, color),
        );
        triangle(1.5, -5.75);
    } else if stop {
        ui.painter().rect_filled(
            BoxRect::from_center_size(center, Vec2::splat(15.5)),
            0.,
            color,
        );
    } else {
        triangle(0., 8.);
    }
}

pub(super) fn style(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.spacing_mut().interact_size.y = 18.;
    ui.visuals_mut().extreme_bg_color = Color32::from_gray(34);
    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1., Color32::from_gray(94));
    ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
    ui.visuals_mut().widgets.active.corner_radius = egui::CornerRadius::ZERO;
    ui.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(12.));
}

impl App {
    pub(crate) fn timers_panel(&mut self, ui: &mut Ui, connection: &client::Connection) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let timers = &connection.state.timers;
        let mut panel = std::mem::take(&mut self.ui_state.timers);
        panel
            .expanded
            .retain(|s| timers.iter().any(|t| &t.id == s) || panel.fresh.as_ref() == Some(s));
        style(ui);
        ui.set_width(ui.available_width());
        if !connection.connected {
            ui.disable();
        }
        let (heading, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
        ui.painter().text(
            heading.left_center() + vec2(7., 0.),
            Align2::LEFT_CENTER,
            tr("TIMERS", "ТАЙМЕРЫ"),
            brand::font(11.5, true),
            MUTED,
        );
        let add = action(
            ui,
            BoxRect::from_center_size(heading.right_center() - vec2(15., 0.), Vec2::splat(21.)),
            "add-timer",
            tr("Add timer", "Добавить таймер"),
        );
        Icon::Plus.paint(
            ui,
            add.rect.center(),
            16.,
            if add.hovered() { Color32::WHITE } else { MUTED },
        );
        if add.clicked() && timers.len() < 1024 {
            let new = ShowTimer::countdown(tr("Timer", "Таймер"), 0.);
            panel.expanded.insert(new.id.clone());
            panel.fresh = Some(new.id.clone());
            self.client.command(Command::SetTimer { timer: new });
        }
        let height = ui.available_height();
        egui::ScrollArea::vertical()
            .id_salt("timers-live")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for timer in timers {
                    let expanded = panel.expanded.contains(&timer.id);
                    let h = if expanded {
                        if timer.timing.elapsed { 172. } else { 145. }
                    } else {
                        56.
                    };
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
                    let fresh = panel.fresh.as_ref() == Some(&timer.id);
                    if fresh {
                        ui.scroll_to_rect(r, Some(egui::Align::Max));
                    }
                    if !ui.is_rect_visible(r) && !fresh {
                        continue;
                    }
                    let mut pane = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(r)
                            .id_salt(("timer", &timer.id)),
                    );
                    let ui = &mut pane;
                    let header = BoxRect::from_min_size(r.min, vec2(r.width(), 56.));
                    let (top, base) = if timer.finished() {
                        ([53, 67, 96], [38, 49, 68])
                    } else if timer.overrun() {
                        ([98, 58, 59], [66, 42, 43])
                    } else if timer.running {
                        ([61, 78, 60], [36, 48, 36])
                    } else {
                        ([69; 3], [46; 3])
                    };
                    ui.painter()
                        .rect_filled(r, 0., Color32::from_rgb(base[0], base[1], base[2]));
                    ui.painter()
                        .rect_filled(header, 0., Color32::from_rgb(top[0], top[1], top[2]));
                    ui.painter().hline(
                        r.x_range(),
                        r.bottom() - 0.5,
                        Stroke::new(1., Color32::from_gray(105)),
                    );
                    let hit = ui.interact(header, ui.id().with("row"), Sense::click_and_drag());
                    hit.dnd_set_drag_payload(views::DropAction::Direct(SlideAction::Timer {
                        id: timer.id.clone(),
                    }));
                    egui::Popup::context_menu(&hit)
                        .frame(super::toolbar::menu::menu_frame_for(true))
                        .show(|ui| {
                            super::toolbar::menu::desktop_menu_style(ui);
                            if ui.button(tr("Delete", "Удалить")).clicked() {
                                self.client.command(Command::RemoveTimer {
                                    id: timer.id.clone(),
                                });
                                ui.close();
                            }
                        });
                    if hit.context_menu_opened() {
                        ui.painter().rect_stroke(
                            header.shrink(1.),
                            0.,
                            Stroke::new(2., Color32::WHITE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let mut edited = timer.clone();
                    let title = BoxRect::from_min_size(
                        r.min + vec2(31., 9.),
                        vec2((r.width() - 104.).max(50.), 19.),
                    );
                    if expanded {
                        if let Some(name) = edit(ui, title, "name", timer.name.clone(), "", fresh)
                            && !name.is_empty()
                        {
                            edited.name = name;
                        }
                        if fresh {
                            panel.fresh = None;
                        }
                        let settings =
                            BoxRect::from_min_max(header.left_bottom(), r.right_bottom());
                        configuration(ui, settings, &mut edited, ru, false);
                    } else {
                        ui.painter()
                            .with_clip_rect(title.intersect(ui.clip_rect()))
                            .text(
                                title.left_center() + vec2(3., 0.),
                                Align2::LEFT_CENTER,
                                &timer.name,
                                FontId::proportional(12.),
                                Color32::from_gray(238),
                            );
                    }
                    let fold = action(
                        ui,
                        BoxRect::from_min_size(header.min, vec2(30., 56.)),
                        "fold",
                        tr("Edit timer", "Настроить таймер"),
                    );
                    let center = fold.rect.center();
                    let color = if fold.hovered() {
                        Color32::WHITE
                    } else {
                        MUTED
                    };
                    if expanded {
                        Icon::ChevronDown.paint(ui, center, 15., color);
                    } else {
                        Icon::ChevronRight.paint(ui, center, 15., color);
                    }
                    if fold.clicked() || hit.double_clicked() {
                        if expanded {
                            panel.expanded.remove(&timer.id);
                        } else {
                            panel.expanded.insert(timer.id.clone());
                        }
                    }
                    let c = r.min + vec2(39., 40.);
                    symbol(ui, c, timer.kind(), Color32::from_gray(220));
                    let clock = timer.kind() == Kind::Clock && timer.ready();
                    let label = if clock {
                        format!(
                            "{} {} {}",
                            tr("Countdown to", "Отсчет до"),
                            clock_label(timer, false),
                            if timer.local_minute.unwrap_or(0) >= 720 {
                                "PM"
                            } else {
                                "AM"
                            }
                        )
                    } else {
                        format_stage_timer(timer, StageTimerFormat::HoursMinutesSeconds)
                            .replace('−', "-")
                    };
                    let clip = BoxRect::from_min_max(r.min, header.right_bottom() - vec2(61., 0.));
                    ui.painter()
                        .with_clip_rect(clip.intersect(ui.clip_rect()))
                        .text(
                            c + vec2(15., 0.),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(if clock { 12. } else { 15. }),
                            if clock { MUTED } else { Color32::WHITE },
                        );
                    if &edited != timer {
                        self.client.command(edited.command(Action::Configure));
                    }
                    for reset in [false, true] {
                        if !reset && timer.finished() {
                            continue;
                        }
                        let area = BoxRect::from_center_size(
                            header.right_center()
                                - vec2(if reset && !timer.finished() { 45. } else { 16. }, 0.),
                            vec2(27., 38.),
                        );
                        let (command, tip) = if reset {
                            (Action::Reset, tr("Reset timer", "Сбросить таймер"))
                        } else if timer.running {
                            (Action::Pause, tr("Stop", "Остановить"))
                        } else {
                            (Action::Start, tr("Start", "Запустить"))
                        };
                        let b = action(ui, area, if reset { "reset" } else { "run" }, tip);
                        render_control(
                            ui,
                            area.center(),
                            reset,
                            timer.running,
                            if b.hovered() {
                                Color32::WHITE
                            } else {
                                Color32::from_gray(if timer.running { 215 } else { 171 })
                            },
                        );
                        if b.clicked() {
                            self.client.command(timer.command(command));
                        }
                    }
                }
            });
        self.ui_state.timers = panel;
    }
}
