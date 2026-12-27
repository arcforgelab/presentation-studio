//! Compact two-column settings controls shared by the thirteen preference pages.
use super::*;
use crate::ui::Icon;
use egui::{Align, Align2, Rect as BoxRect, Response, Sense, Stroke, StrokeKind, Ui, vec2};

pub(in crate::ui) fn row<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, 3., Color32::from_gray(35));
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1., Color32::from_gray(58)),
    );
    let inner = rect.shrink2(vec2(8., 3.));
    let mut sub = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    sub.set_clip_rect(inner.intersect(ui.clip_rect()));
    sub.spacing_mut().item_spacing = vec2(3., 1.);
    add(&mut sub)
}
pub(super) fn section(ui: &mut Ui, label: &str) {
    ui.add_space(26.);
    ui.label(
        RichText::new(label)
            .font(brand::font(12., true))
            .color(Color32::from_gray(230)),
    );
    ui.add_space(7.);
}
pub(super) fn muted(ui: &mut Ui, label: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(label)
                .size(12.)
                .color(Color32::from_gray(145)),
        )
        .wrap(),
    );
}
pub(super) fn switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (r, mut response) = ui.allocate_exact_size(vec2(33., 20.), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let on = *value;
    let bg = if on {
        Color32::from_rgb(59, 113, 169)
    } else {
        Color32::from_gray(30)
    };
    ui.painter().rect_filled(r, 10., bg);
    ui.painter().rect_stroke(
        r,
        10.,
        Stroke::new(
            1.,
            Color32::from_white_alpha(if response.hovered() { 96 } else { 21 }),
        ),
        StrokeKind::Inside,
    );
    ui.painter().circle_filled(
        r.center() + vec2(if on { 6.5 } else { -6.5 }, 0.),
        8.25,
        if on {
            Color32::from_rgb(188, 210, 230)
        } else {
            Color32::from_gray(224)
        },
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, label)
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub(in crate::ui) fn setting<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_min_height(28.);
        ui.label(RichText::new(label).size(12.5));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), add)
            .inner
    })
    .inner
}
pub(in crate::ui) fn option(ui: &mut Ui, label: &str, sub: &str, value: &mut bool) {
    let font = egui::FontId::proportional(12.);
    let height = if sub.is_empty() {
        38.
    } else {
        37. + ui
            .painter()
            .layout(
                sub.into(),
                font,
                Color32::WHITE,
                (ui.available_width() - 17.).max(10.),
            )
            .size()
            .y
    };
    row(ui, height, |ui| {
        setting(ui, label, |ui| switch(ui, value, label));
        if !sub.is_empty() {
            muted(ui, sub);
        }
    });
}
pub(super) fn disabled(ui: &mut Ui, label: &str, reason: &str) {
    ui.add_enabled_ui(false, |ui| option(ui, label, reason, &mut false))
        .response
        .on_disabled_hover_text(reason);
}
pub(super) fn link_row(ui: &mut Ui, icon: Icon, name: &str, detail: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 63.), Sense::click());
    ui.painter().rect_filled(
        rect,
        4.,
        Color32::from_gray(if response.hovered() { 54 } else { 35 }),
    );
    let badge = BoxRect::from_center_size(rect.left_center() + vec2(30., 0.), Vec2::splat(40.));
    ui.painter().rect_filled(badge, 8., Color32::from_gray(67));
    icon.paint(ui, badge.center(), 23., Color32::WHITE);
    let x = rect.left_center() + vec2(59., -9.);
    ui.painter().text(
        x,
        Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(13.),
        Color32::from_gray(213),
    );
    ui.painter().text(
        x + vec2(0., 20.),
        Align2::LEFT_CENTER,
        detail,
        egui::FontId::proportional(11.5),
        MUTED,
    );
    Icon::ChevronRight.paint(ui, rect.right_center() - vec2(17., 0.), 14., MUTED);
    response.clicked()
}
pub(super) fn set_widths(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(5., 1.);
    ui.spacing_mut().interact_size.y = 21.;
    ui.spacing_mut().button_padding = vec2(6., 2.);
    ui.visuals_mut().extreme_bg_color = Color32::from_gray(35);
    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(104);
    ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::same(3);
    ui.visuals_mut().selection.bg_fill = Color32::from_rgb(21, 93, 165);
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(12.5));
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(12.5));
}

fn row_icon(page: SettingsPage) -> (Icon, Color32) {
    use SettingsPage::*;
    let (icon, c) = match page {
        General => (Icon::Settings, 0x717171),
        Updates => (Icon::Import, 0x696969),
        Screens => (Icon::Monitor, 0xe94134),
        Audio => (Icon::Audio, 0xf34734),
        Network => (Icon::Globe, 0x5044ee),
        Inputs => (Icon::Video, 0x5043e8),
        Devices => (Icon::Timeline, 0x4439d5),
        Media => (Icon::Media, 0x27b7a1),
        Import => (Icon::Download, 0x1aa78f),
        Integrations => (Icon::Target, 0x9c32df),
        Groups => (Icon::Grid, 0x17a7d1),
        Labels => (Icon::Playlist, 0x1eaad1),
        Account => (Icon::Status, 0x5146e6),
    };
    (
        icon,
        Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8),
    )
}
#[path = "settings_search.rs"]
mod search;
pub(super) fn sidebar(
    ui: &mut Ui,
    page: &mut SettingsPage,
    query: &mut String,
    ru: bool,
    account_info: (&str, &str),
) -> bool {
    let mut activated = false;
    let tr = |en, rus| if ru { rus } else { en };
    let sidebar = ui.max_rect();
    ui.painter()
        .rect_filled(sidebar, 0., Color32::from_gray(46));
    let field = BoxRect::from_min_size(
        sidebar.min + vec2(6., 10.),
        vec2(sidebar.width() - 12., 22.),
    );
    ui.painter().rect_filled(field, 0., Color32::from_gray(34));
    ui.painter().rect_stroke(
        field,
        0.,
        Stroke::new(1., Color32::from_gray(95)),
        StrokeKind::Inside,
    );
    Icon::Search.paint(ui, field.left_center() + vec2(11., 0.), 13., MUTED);
    ui.put(
        BoxRect::from_min_max(field.min + vec2(22., 1.), field.max - vec2(19., 1.)),
        egui::TextEdit::singleline(query)
            .frame(egui::Frame::NONE)
            .font(egui::FontId::proportional(12.))
            .hint_text(tr("Search", "Поиск"))
            .desired_width(f32::INFINITY),
    );
    if !query.is_empty() {
        let r = BoxRect::from_center_size(field.right_center() - vec2(11., 0.), Vec2::splat(18.));
        let clear = ui.interact(r, ui.id().with("reset-preference-query"), Sense::click());
        Icon::Clear.paint(
            ui,
            r.center(),
            14.,
            if clear.hovered() {
                Color32::WHITE
            } else {
                MUTED
            },
        );
        if clear.clicked() {
            query.clear();
        }
    }
    let query = query.trim().to_lowercase().replace('ё', "е");
    let offset_id = ui.id().with(("settings-matches", &query));
    let offset = ui
        .data(|d| d.get_temp::<f32>(offset_id))
        .unwrap_or_default();
    ui.set_clip_rect(
        BoxRect::from_min_max(field.left_bottom() - vec2(5., -1.), sidebar.max)
            .intersect(ui.clip_rect()),
    );
    let mut top = field.bottom() + 11. - offset;
    let mut count = 0;
    for candidate in SettingsPage::ALL {
        let children = search::matching(candidate, &query, ru);
        if !query.is_empty()
            && children.is_empty()
            && !candidate.label(ru).to_lowercase().contains(&query)
            && !candidate.label(!ru).to_lowercase().contains(&query)
        {
            continue;
        }
        let account = candidate == SettingsPage::Account;
        if count != 0
            && matches!(
                candidate,
                SettingsPage::General
                    | SettingsPage::Screens
                    | SettingsPage::Media
                    | SettingsPage::Groups
            )
        {
            top += 16.;
        }
        let row = BoxRect::from_min_size(
            egui::pos2(sidebar.left() + 2., top),
            vec2(sidebar.width() - 3., if account { 46. } else { 28. }),
        );
        let response = ui.interact(row, ui.id().with(("pref", candidate as u8)), Sense::click());
        if response.clicked() {
            activated = true;
            *page = candidate;
        }
        let selected = *page == candidate;
        if selected || response.hovered() {
            ui.painter().rect_filled(
                row,
                1.,
                if selected {
                    Color32::from_rgb(15, 98, 181)
                } else {
                    Color32::from_gray(82)
                },
            );
        }
        if account {
            let brand =
                BoxRect::from_center_size(row.left_center() + vec2(24., 0.), Vec2::splat(36.));
            brand::mark(ui, brand, None);
            for (value, size, offset, color) in [
                (account_info.0, 12.5, -8., Color32::WHITE),
                (account_info.1, 10., 10., Color32::from_gray(219)),
            ] {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    value.to_owned(),
                    egui::FontId::proportional(size),
                    color,
                );
                job.wrap =
                    egui::text::TextWrapping::truncate_at_width((row.width() - 58.).max(10.));
                let galley = ui.painter().layout_job(job);
                let pos = row.left_center() + vec2(50., offset - galley.size().y / 2.);
                ui.painter().galley(pos, galley, color);
            }
        } else {
            let (icon, color) = row_icon(candidate);
            let icon_rect =
                BoxRect::from_center_size(row.left_center() + vec2(23., 0.), Vec2::splat(20.));
            ui.painter().rect_filled(
                icon_rect.translate(vec2(0., 2.)),
                4.,
                Color32::from_black_alpha(130),
            );
            ui.painter().rect_filled(icon_rect, 4., color);
            ui.painter().rect_stroke(
                icon_rect,
                4.,
                Stroke::new(1., Color32::from_white_alpha(43)),
                StrokeKind::Inside,
            );
            icon.paint(ui, icon_rect.center(), 14., Color32::WHITE);
            ui.painter().text(
                row.left_center() + vec2(41., 0.),
                Align2::LEFT_CENTER,
                candidate.label(ru),
                egui::FontId::proportional(12.5),
                Color32::from_gray(229),
            );
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                candidate.label(ru),
            )
        });
        top = row.bottom();
        for (i, title) in children.into_iter().enumerate() {
            let item = BoxRect::from_min_size(egui::pos2(row.left(), top), vec2(row.width(), 27.));
            let hit = ui.interact(
                item,
                ui.id().with(("match", candidate as u8, i)),
                Sense::click(),
            );
            if hit.hovered() {
                ui.painter().rect_filled(item, 1., Color32::from_gray(69));
            }
            ui.painter()
                .with_clip_rect(item.intersect(ui.clip_rect()))
                .text(
                    item.left_center() + vec2(41., 0.),
                    Align2::LEFT_CENTER,
                    title,
                    egui::FontId::proportional(12.),
                    Color32::from_gray(216),
                );
            if hit.on_hover_text(title).clicked() {
                activated = true;
                *page = candidate;
            }
            top = item.bottom();
        }
        count += 1;
    }
    let delta = if ui.rect_contains_pointer(sidebar) {
        ui.input(|i| i.smooth_scroll_delta.y)
    } else {
        0.
    };
    let remaining = (top + offset - sidebar.bottom() + 5.).max(0.);
    ui.data_mut(|d| d.insert_temp(offset_id, (offset - delta).clamp(0., remaining)));
    if count == 0 {
        ui.painter().text(
            field.left_bottom() + vec2(6., 12.),
            Align2::LEFT_TOP,
            tr("No matching settings", "Настройки не найдены"),
            egui::FontId::proportional(12.),
            MUTED,
        );
    }
    activated
}
#[path = "settings_color.rs"]
mod color;
pub(in crate::ui) fn swatch_picker(ui: &mut Ui, color: &mut Color) {
    color::pick(ui, color);
}

pub(super) fn palette(
    ui: &mut Ui,
    draft: &mut GeneralDraft,
    groups: bool,
    ru: bool,
    _actions: &mut SettingsActions,
) {
    let tr = |en, rus| if ru { rus } else { en };
    let entries = if groups {
        &mut draft.options.groups
    } else {
        &mut draft.options.labels
    };
    let selected = if groups {
        &mut draft.group_index
    } else {
        &mut draft.label_index
    };
    let width = ui.available_width();
    let header = ui.allocate_exact_size(vec2(width, 24.), Sense::hover()).0;
    ui.painter()
        .rect_filled(header, 0., Color32::from_gray(107));
    let text = |p: egui::Pos2, label: &str| {
        ui.painter().text(
            p,
            Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(12.),
            Color32::WHITE,
        );
    };
    text(
        header.left_center() + vec2(9., 0.),
        if groups {
            tr("Group name", "Название группы")
        } else {
            tr("Slide label", "Ярлык слайда")
        },
    );
    text(
        header.right_center() - vec2(89., 0.),
        if groups {
            tr("Group color", "Цвет группы")
        } else {
            tr("Label color", "Цвет ярлыка")
        },
    );
    ui.painter().vline(
        header.right() - 95.,
        header.y_range(),
        Stroke::new(1., Color32::from_gray(126)),
    );
    let height = (ui.available_height() - 59.).clamp(208., 841.);
    let editor_id = ui.id().with(("palette-entry-edit", groups));
    let mut editing = ui.data(|d| d.get_temp::<(usize, String, bool)>(editor_id));
    egui::Frame::new()
        .fill(Color32::from_gray(35))
        .show(ui, |ui| {
            ui.set_height(height);
            ui.set_width(width);
            egui::ScrollArea::vertical()
                .max_height(height)
                .id_salt(("preset-list", groups))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, entry) in entries.iter_mut().enumerate() {
                        ui.push_id(("palette-entry", i), |ui| {
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 21.),
                                Sense::click(),
                            );
                            if response.clicked() {
                                *selected = Some(i);
                            }
                            if *selected == Some(i) || response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    0.,
                                    if *selected == Some(i) {
                                        Color32::from_rgb(11, 96, 177)
                                    } else {
                                        Color32::from_gray(65)
                                    },
                                );
                            }
                            if response.double_clicked() {
                                editing = Some((i, entry.name.clone(), true));
                            }
                            let text_rect = BoxRect::from_min_max(
                                rect.min + vec2(4., 0.),
                                rect.max - vec2(99., 0.),
                            );
                            let mut finished = false;
                            if let Some((index, name, focus)) = &mut editing
                                && *index == i
                            {
                                let field = ui.put(
                                    text_rect,
                                    egui::TextEdit::singleline(name)
                                        .char_limit(100)
                                        .id_salt(("palette-edit", groups, i))
                                        .font(egui::FontId::proportional(12.)),
                                );
                                if *focus {
                                    crate::ui::creation::select_name(ui.ctx(), &field, name);
                                    field.scroll_to_me(None);
                                    *focus = false;
                                } else if ui.input_mut(|input| {
                                    input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                                }) {
                                    finished = true;
                                } else if field.lost_focus() {
                                    if !name.trim().is_empty() {
                                        entry.name = name.trim().to_owned();
                                    }
                                    finished = true;
                                }
                            } else {
                                ui.painter()
                                    .with_clip_rect(text_rect.intersect(ui.clip_rect()))
                                    .text(
                                        text_rect.left_center(),
                                        Align2::LEFT_CENTER,
                                        &entry.name,
                                        egui::FontId::proportional(12.),
                                        Color32::from_gray(232),
                                    );
                            }
                            if finished {
                                editing = None;
                            }
                            let mut row = ui.new_child(
                                egui::UiBuilder::new()
                                    .id_salt(("color", groups, i))
                                    .max_rect(BoxRect::from_min_size(
                                        rect.right_top() - vec2(73., 0.),
                                        vec2(50., 22.),
                                    )),
                            );
                            swatch_picker(&mut row, &mut entry.color);
                        });
                    }
                });
        });
    ui.horizontal(|ui| {
        if Icon::Plus.button(ui, tr("Add", "Добавить")).clicked() && entries.len() < 512 {
            let base = if groups {
                tr("New group", "Новая группа")
            } else {
                tr("New label", "Новый ярлык")
            };
            let mut name = base.to_owned();
            let mut index = 2;
            while entries.iter().any(|v| v.name == name) {
                name = format!("{base} {index}");
                index += 1;
            }
            *selected = Some(entries.len());
            editing = Some((entries.len(), name.clone(), true));
            entries.push(Swatch {
                name,
                key: String::new(),
                color: [0; 4],
            });
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new("−").frame(false))
            .clicked()
            && let Some(i) = selected.take()
            && i < entries.len()
        {
            entries.remove(i);
            editing = None;
        }
    });
    ui.data_mut(|d| {
        if let Some(ed) = editing {
            d.insert_temp(editor_id, ed);
        } else {
            d.remove::<(usize, String, bool)>(editor_id)
        }
    });
}

fn select_option(ui: &mut Ui, key: &str, selected: &mut u8, choices: &[&str], width: f32) {
    let current = choices.get(*selected as usize).copied().unwrap_or_default();
    egui::ComboBox::from_id_salt(key)
        .width(width)
        .selected_text(current)
        .truncate()
        .show_ui(ui, |ui| {
            for (i, name) in choices.iter().enumerate() {
                ui.selectable_value(selected, i as u8, *name);
            }
        });
}
pub(super) fn import_options(ui: &mut Ui, options: &mut StudioSettings, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let p = &mut options.media_import;
    let scale = [
        tr("Scale to fit", "Масштабировать по размеру"),
        tr("Scale to fill", "Масштабировать с заполнением"),
        tr("Stretch to fill", "Растянуть с заполнением"),
        tr("Scale + blur", "Масштаб + размытие"),
    ];
    let layers = [tr("Background", "Фон"), tr("Foreground", "Передний план")];
    let next = [
        tr("None", "Нет"),
        tr("Next", "Далее"),
        tr("Random", "Случайно"),
    ];
    ui.label(RichText::new(tr("Scaling", "Масштабир.")).font(brand::font(12., true)));
    ui.add_space(6.);
    for (index, title) in [layers[1], tr("Background", "Задний план")]
        .into_iter()
        .enumerate()
    {
        row(ui, 43., |ui| {
            setting(ui, title, |ui| {
                select_option(ui, title, &mut p.scaling[index], &scale, 218.)
            });
        });
    }
    for (index, title) in [tr("Image", "Изображ."), tr("Video", "Видео")]
        .into_iter()
        .enumerate()
    {
        ui.push_id(index, |ui| {
            section(ui, title);
            row(ui, 43., |ui| {
                setting(ui, tr("Behavior", "Поведение"), |ui| {
                    let mut value = u8::from(p.foreground[index]);
                    select_option(ui, "layer", &mut value, &layers, 132.);
                    p.foreground[index] = value == 1;
                });
            });
            if index == 0 {
                row(ui, 43., |ui| {
                    setting(ui, tr("Duration", "Продолжит."), |ui| {
                        let duration = p.duration_mode;
                        for i in (0..duration.min(2) as usize).rev() {
                            if ui
                                .add_sized(
                                    [58., 22.],
                                    egui::DragValue::new(&mut p.duration_seconds[i])
                                        .range(1..=86400)
                                        .suffix("s"),
                                )
                                .changed()
                                && duration == 2
                            {
                                if i == 0 {
                                    p.duration_seconds[1] =
                                        p.duration_seconds[0].max(p.duration_seconds[1]);
                                } else {
                                    p.duration_seconds[0] =
                                        p.duration_seconds[0].min(p.duration_seconds[1]);
                                }
                            }
                        }
                        select_option(
                            ui,
                            "duration",
                            &mut p.duration_mode,
                            &[
                                tr("None", "Ничего"),
                                tr("Time", "Время"),
                                tr("Random", "Случайно"),
                            ],
                            110.,
                        );
                    });
                });
            } else {
                row(ui, 43., |ui| {
                    setting(
                        ui,
                        tr("Playback behavior", "Поведение при воспроизведении"),
                        |ui| {
                            let mut value = u8::from(p.video_loop);
                            select_option(
                                ui,
                                "loop",
                                &mut value,
                                &[tr("Stop", "Остановить"), tr("Loop", "Зацикливать")],
                                135.,
                            );
                            p.video_loop = value == 1;
                        },
                    );
                });
                row(ui, 43., |ui| {
                    setting(
                        ui,
                        tr("End behavior", "Поведение для окончания"),
                        |ui| {
                            ui.add_enabled_ui(!p.video_loop, |ui| {
                                select_option(
                                    ui,
                                    "end",
                                    &mut p.video_end,
                                    &[
                                        tr("Hold last frame", "Удерживать последний кадр"),
                                        tr(
                                            "Black after last frame",
                                            "Черный экран после последнего кадра",
                                        ),
                                        tr(
                                            "Clear after last frame",
                                            "Очистить после последнего кадра",
                                        ),
                                        tr("Fade to black", "Уход в черное"),
                                        tr("Fade to transparent", "Уход в прозрачность"),
                                    ],
                                    235.,
                                );
                            });
                        },
                    );
                });
            }
            row(ui, 43., |ui| {
                setting(
                    ui,
                    tr("Next behavior", "Следующее поведение"),
                    |ui| {
                        ui.add_enabled_ui(
                            if index == 0 {
                                p.duration_mode != 0
                            } else {
                                !p.video_loop
                            },
                            |ui| {
                                select_option(ui, "next", &mut p.next[index], &next, 122.);
                            },
                        );
                    },
                );
            });
        });
    }
    section(ui, tr("Audio", "Аудио"));
    row(ui, 43., |ui| {
        setting(
            ui,
            tr("Playback behavior", "Поведение при воспроизведении"),
            |ui| {
                select_option(
                    ui,
                    "playback",
                    &mut p.audio_playback,
                    &[
                        tr("Stop", "Остановить"),
                        tr("Loop", "Петля"),
                        tr("Next", "Далее"),
                    ],
                    132.,
                );
            },
        );
    });
}

pub(super) fn ndi_settings(ui: &mut Ui, options: &mut StudioSettings, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    set_widths(ui);
    option(
        ui,
        tr(
            "Show sources on this computer",
            "Показать источники, работающие на данном компьютере",
        ),
        "",
        &mut options.ndi_local,
    );
    for (label, text) in [
        (
            tr("Receive groups", "Группы получения"),
            &mut options.ndi_groups,
        ),
        (
            tr("Additional IPs", "Дополнительный поиск IP"),
            &mut options.ndi_lookup,
        ),
    ] {
        row(ui, 42., |ui| {
            setting(ui, label, |ui| {
                ui.add_sized(
                    [125., 22.],
                    egui::TextEdit::singleline(text).char_limit(200),
                )
            });
        });
    }
    ui.add_space(12.);
    muted(
        ui,
        tr(
            "Saved for an NDI adapter. No network discovery runs in this build.",
            "Сохраняется для адаптера NDI. Сетевой поиск в этой сборке не выполняется.",
        ),
    );
}
pub(super) fn midi_editor(ui: &mut Ui, draft: &mut GeneralDraft, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let Some(i) = draft.selected_device else {
        return;
    };
    let Some(device) = draft.options.midi.get_mut(i) else {
        draft.detail = None;
        return;
    };
    row(ui, 38., |ui| {
        setting(
            ui,
            tr("Device name", "Название устройства"),
            |ui| {
                ui.add_sized(
                    [(ui.available_width() - 3.).clamp(150., 310.), 22.],
                    egui::TextEdit::singleline(&mut device.name).char_limit(80),
                )
            },
        );
    });
    option(
        ui,
        tr("Auto reconnect", "Автопереподключение"),
        "",
        &mut device.reconnect,
    );
    let mut remove = false;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 34.),
        egui::Layout::right_to_left(Align::Center),
        |ui| {
            remove = ui
                .add(
                    egui::Button::new(tr("Delete device", "Удалить устройство"))
                        .fill(Color32::from_rgb(102, 16, 12)),
                )
                .clicked();
        },
    );
    for (direction, field, label) in [
        ("midi-in", &mut device.source, tr("Sources", "Источники")),
        (
            "midi-out",
            &mut device.target,
            tr("Destinations", "Места назначения"),
        ),
    ] {
        section(ui, label);
        let mut found = false;
        for (_, name) in draft.devices.iter().filter(|(kind, _)| kind == direction) {
            found = true;
            let mut checked = field.as_ref() == Some(name);
            row(ui, 40., |ui| {
                setting(ui, name, |ui| {
                    if switch(ui, &mut checked, name).changed() {
                        *field = checked.then(|| name.clone());
                    }
                });
            });
        }
        if !found {
            row(ui, 31., |ui| {
                muted(ui, tr("No MIDI ports found", "MIDI-порты не обнаружены"))
            });
        }
    }
    if remove {
        draft.options.midi.remove(i);
        draft.selected_device = None;
        draft.detail = None;
    }
}
pub(super) fn midi(ui: &mut Ui, draft: &mut GeneralDraft, ru: bool, actions: &mut SettingsActions) {
    let tr = |en, rus| if ru { rus } else { en };
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 430.), Sense::hover());
    ui.painter().rect_filled(area, 9., Color32::from_gray(46));
    if draft.options.midi.is_empty()
        && add_button(
            ui,
            area.center(),
            "add-midi",
            tr("Add device", "Добавить устройство"),
        )
    {
        let id = ui.id().with("device-types");
        egui::Popup::open_id(ui.ctx(), id);
    }
    let rect = BoxRect::from_min_max(area.min, area.max - vec2(0., 27.));
    let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("device-rows"));
    sub.set_clip_rect(rect.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .max_height(rect.height())
        .show(&mut sub, |ui| {
            for (i, d) in draft.options.midi.iter().enumerate() {
                let (r, hit) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 61.), Sense::click());
                if hit.hovered() {
                    ui.painter()
                        .rect_filled(r, 4., Color32::from_white_alpha(10));
                }
                let center = r.left_center() + vec2(37., -4.);
                ui.painter().rect_filled(
                    BoxRect::from_center_size(center, Vec2::splat(40.)),
                    6.,
                    Color32::from_gray(70),
                );
                ui.painter().line(
                    vec![
                        center - vec2(8., 10.),
                        center - vec2(8., 4.),
                        center + vec2(8., 4.),
                        center + vec2(8., 10.),
                    ],
                    Stroke::new(2., Color32::WHITE),
                );
                for d in [-1., 1.] {
                    ui.painter().rect_filled(
                        BoxRect::from_center_size(center + vec2(8., 10.) * d, Vec2::splat(8.)),
                        2.,
                        Color32::WHITE,
                    );
                }
                let active = draft.active_midi.contains(&i);
                let extra =
                    |key: &str| draft.devices.iter().filter(|(kind, _)| kind == key).count();
                let subline = format!(
                    "MIDI  ∶  {} {}/{}, {} {}/{}",
                    tr("In:", "Вх.:"),
                    usize::from(d.source.is_some() && active),
                    extra("midi-in"),
                    tr("out:", "вых.:"),
                    usize::from(d.target.is_some() && active),
                    extra("midi-out")
                );
                let clip =
                    BoxRect::from_min_max(r.min, r.max - vec2(142., 0.)).intersect(ui.clip_rect());
                ui.painter().with_clip_rect(clip).text(
                    r.left_center() + vec2(65., -14.),
                    egui::Align2::LEFT_CENTER,
                    &d.name,
                    egui::FontId::proportional(12.),
                    Color32::from_gray(231),
                );
                ui.painter().with_clip_rect(clip).text(
                    r.left_center() + vec2(65., 6.),
                    egui::Align2::LEFT_CENTER,
                    subline,
                    egui::FontId::proportional(12.),
                    MUTED,
                );
                let button =
                    BoxRect::from_center_size(r.right_center() + vec2(-74., 4.), vec2(103., 22.));
                let send = ui.place(
                    button,
                    egui::Button::new(if active {
                        tr("Disconnect", "Отключиться")
                    } else {
                        tr("Connect", "Подключиться")
                    })
                    .min_size(button.size()),
                );
                Icon::ChevronRight.paint(ui, r.right_center() - vec2(13., 0.), 16., MUTED);
                if send.clicked() {
                    actions.midi_toggle = Some(i);
                } else if hit.clicked() {
                    draft.detail = Some(tr("Device Settings", "Настройки устройства").into());
                    draft.selected_device = Some(i);
                }
                ui.painter().hline(
                    r.x_range(),
                    r.bottom(),
                    Stroke::new(1., Color32::from_gray(94)),
                );
            }
        });
    let center = area.left_bottom() + vec2(18., -13.);
    let plus = ui.interact(
        BoxRect::from_center_size(center, Vec2::splat(22.)),
        ui.id().with("device-plus"),
        Sense::click(),
    );
    Icon::Plus.paint(
        ui,
        center,
        17.,
        if plus.hovered() {
            Color32::WHITE
        } else {
            MUTED
        },
    );
    egui::Popup::menu(&plus)
        .id(ui.id().with("device-types"))
        .frame(crate::ui::toolbar::menu::menu_frame_for(true))
        .show(|ui| {
            crate::ui::toolbar::menu::desktop_menu_style(ui);
            ui.set_min_width(80.);
            if ui
                .add_enabled(draft.options.midi.len() < 32, egui::Button::new("MIDI"))
                .clicked()
            {
                draft.options.midi.push(MidiDevice {
                    name: "MIDI".into(),
                    reconnect: true,
                    ..Default::default()
                });
                draft.selected_device = Some(draft.options.midi.len() - 1);
                draft.detail = Some(tr("Device Settings", "Настройки устройства").into());
                ui.close();
            }
        });
}
fn add_button(ui: &mut Ui, center: egui::Pos2, id: &str, label: &str) -> bool {
    let rect = BoxRect::from_center_size(center, Vec2::splat(80.));
    let response = ui.interact(rect.expand(3.), ui.id().with(id), Sense::click());
    ui.painter().rect_filled(
        rect,
        10.,
        Color32::from_gray(if response.hovered() { 87 } else { 65 }),
    );
    ui.painter().rect_stroke(
        rect,
        10.,
        Stroke::new(1., Color32::from_gray(90)),
        StrokeKind::Inside,
    );
    for v in [Vec2::X, Vec2::Y] {
        ui.painter().line_segment(
            [center - 16. * v, center + 16. * v],
            Stroke::new(3., Color32::from_gray(212)),
        );
    }
    ui.painter().text(
        rect.center_bottom() + vec2(0., 12.),
        Align2::CENTER_TOP,
        label,
        egui::FontId::proportional(13.),
        MUTED,
    );
    response.clicked()
}
pub(super) fn inputs(
    ui: &mut Ui,
    draft: &mut GeneralDraft,
    ru: bool,
    actions: &mut SettingsActions,
) {
    let tr = |en, rus| if ru { rus } else { en };
    let rect_width = ui.available_width();
    egui::Frame::new().fill(Color32::from_gray(35)).inner_margin(8).corner_radius(4.).show(ui,|ui|{
        ui.set_width(rect_width-16.);
        ui.spacing_mut().item_spacing.x=0.;
        ui.horizontal(|ui|{
            let half=ui.available_width()*0.5;
            for (audio,title) in [(false,tr("Video Inputs","Видеовходы")),(true,tr("Audio Inputs","Аудиовходы"))]{
                let selected=draft.audio_mode==audio;
                if ui.add_sized([half,21.],egui::Button::new(title).fill(Color32::from_gray(if selected{107}else{47}))).clicked(){
                    draft.audio_mode=audio;draft.input_index=0;
                }
            }
        });
        ui.add_space(6.);ui.separator();ui.add_space(6.);
        let audio=draft.audio_mode;
        let slots=if audio{&mut draft.options.audio_inputs}else{&mut draft.options.video_inputs};
        let mut add=false;
        if slots.is_empty(){
            let (r,_)=ui.allocate_exact_size(vec2(ui.available_width(),(ui.available_height()-184.).clamp(205.,673.)),Sense::hover());
            let center=r.center()-vec2(0.,9.);
            ui.painter().vline(center.x,center.y-40.0..=center.y+40.,Stroke::new(1.,MUTED));
            add=add_button(ui,center-vec2(r.width()/4.,0.),"add-input",if audio{tr("Add audio input","Добавить аудиовход")}else{tr("Add video input","Добавить видеовход")});
            actions.aircast=add_button(ui,center+vec2(r.width()/4.,0.),"add-aircast",tr("Add AirCast receiver","Добавить приёмник AirCast"));
        }else{
            draft.input_index=draft.input_index.min(slots.len()-1);
            let mut remove=false;
            egui::Frame::new().stroke(Stroke::new(1.,Color32::from_gray(90))).inner_margin(1).show(ui,|ui|{
                egui::ScrollArea::vertical().id_salt(("input-list",audio)).max_height(70.).auto_shrink([false,false]).show(ui,|ui|{
                    for (i,slot) in slots.iter().enumerate(){
                        let (rect,response)=ui.allocate_exact_size(vec2(ui.available_width(),20.),Sense::click());
                        if response.clicked(){draft.input_index=i;}
                        if draft.input_index==i || response.hovered(){
                            ui.painter().rect_filled(rect,2.,if draft.input_index==i{Color32::from_rgb(13,94,177)}else{Color32::from_gray(66)});
                        }
                        let title=if slot.name.is_empty(){format!("{} {}",tr("Input","Вход"),i+1)}else{slot.name.clone()};
                        (if audio{Icon::Audio}else{Icon::Video}).paint(ui,rect.left_center()+vec2(12.,0.),15.,Color32::WHITE);
                        ui.painter().text(rect.left_center()+vec2(26.,0.),Align2::LEFT_CENTER,title,egui::FontId::proportional(12.),Color32::WHITE);
                    }
                });
                ui.horizontal(|ui|{
                    add=Icon::Plus.button(ui,tr("Add input","Добавить вход")).clicked();
                    remove=ui.button("−").on_hover_text(tr("Remove input","Удалить вход")).clicked();
                    if ui.button("AirCast").clicked(){actions.aircast=true;}
                });
            });
            if remove{slots.remove(draft.input_index);draft.input_index=draft.input_index.saturating_sub(1);}
            ui.add_space(14.);
            if let Some(selected)=slots.get_mut(draft.input_index){
                if !audio{
                    let w=ui.available_width();
                    let (preview,_)=ui.allocate_exact_size(vec2(w,w*9./16.),Sense::hover());
                    ui.painter().rect_filled(preview,0.,Color32::BLACK);
                    if selected.device.as_deref()==Some("test:bars"){
                        for (i,rgb) in [[225,225,225],[236,224,0],[32,199,194],[35,193,12],[221,0,182],[218,12,14],[0,14,236]].into_iter().enumerate(){
                            ui.painter().rect_filled(BoxRect::from_min_size(preview.min+vec2(i as f32*w/7.,0.),vec2(w/7.,preview.height())),0.,Color32::from_rgb(rgb[0],rgb[1],rgb[2]));
                        }
                    }else{
                        ui.painter().text(preview.center(),Align2::CENTER_CENTER,if selected.device.is_none(){tr("No video source","Нет источников видеосигнала")}else{tr("Preview off","Предпросмотр отключён")},egui::FontId::proportional(20.),Color32::from_gray(222));
                    }
                    ui.add_space(5.);
                }
                setting(ui,tr("Name","Название"),|ui|ui.add_sized([243.,23.],egui::TextEdit::singleline(&mut selected.name).hint_text(tr("Input name","Название входа")).char_limit(88)));
                let input=|ui:&mut Ui,key:&str,choice:&mut Option<String>,audio:bool|{
                    let fallback=if audio{tr("No audio source","Нет источника звука")}else{tr("No video source","Нет источника видеосигнала")};
                    let selected=choice.as_deref().map_or(fallback,|s|if s=="test:bars"{tr("Color bars","Цветные полосы")}else{s});
                    egui::ComboBox::from_id_salt(key).width(245.).selected_text(selected).show_ui(ui,|ui|{
                        ui.selectable_value(choice,None,fallback);
                        if !audio{ui.selectable_value(choice,Some("test:bars".into()),tr("Color bars","Цветные полосы"));}
                        for (_,name) in draft.devices.iter().filter(|(kind,_)|kind==if audio{"input"}else{"video"}){
                            ui.selectable_value(choice,Some(name.clone()),name);
                        }
                        ui.separator();
                        if ui.button(tr("Add AirCast receiver","Добавить приёмник AirCast")).clicked(){actions.aircast=true;ui.close();}
                    });
                };
                let mut input=input;
                setting(ui,tr("Device","Устройство"),|ui|input(ui,"source",&mut selected.device,audio));
                if !audio {setting(ui,tr("Format","Формат"),|ui|ui.weak("SDR"));}
                if audio{
                    ui.horizontal(|ui|{
                        ui.label(tr("Mode","Режим"));
                        for (i,label) in [tr("Off","Выкл."),tr("On","Вкл."),tr("Auto off","Автовыкл."),tr("Auto on","Автовкл.")].into_iter().enumerate(){
                            if ui.selectable_label(selected.mode==i as u8,label).clicked(){selected.mode=i as u8;}
                        }
                    });
                }else{
                    setting(ui,tr("Audio source","Источник аудио"),|ui|input(ui,"source-audio",&mut selected.audio,true));
                }
                ui.separator();
                volume(ui,&mut selected.mix,true,ru);
                setting(ui,tr("Channels","Каналы"),|ui|routing(ui,&mut selected.mix,ru));
                if selected.device.is_some(){
                    for (i,muted) in selected.mix.mute.iter_mut().enumerate(){
                        let mut enabled= !*muted;
                        ui.horizontal(|ui|{
                            if ui.checkbox(&mut enabled,format!("{} {}",tr("Channel","Канал"),i+1)).changed(){*muted= !enabled;}
                            ui.weak("−∞ dB");
                        });
                    }
                }
                muted(ui,tr("Preview is manual. Selecting a source never starts capture.","Выбор устройства не запускает захват. Предпросмотр включается вручную."));
            }
        }
        if add&&slots.len()<32{
            slots.push(InputSlot::default());
            draft.input_index=slots.len()-1;
        }
    });
    ui.add_space(14.);
    row(ui, 46., |ui| {
        setting(
            ui,
            tr(
                "Audio input transition",
                "Продолжительность перехода для аудиовхода",
            ),
            |ui| {
                ui.spacing_mut().slider_width = 165.;
                ui.add(
                    egui::Slider::new(&mut draft.options.input_fade, 0.0..=10.)
                        .fixed_decimals(1)
                        .suffix(tr(" s", " с")),
                );
            },
        );
    });
    ui.add_space(14.);
    if link_row(
        ui,
        Icon::Monitor,
        tr("NDI Input Discovery", "Обнаружение NDI-ввода"),
        tr(
            "Groups and additional addresses",
            "Группы и дополнительные адреса",
        ),
    ) {
        draft.detail = Some(tr("NDI Input Discovery", "Обнаружение NDI-ввода").into());
    }
}
fn volume(ui: &mut Ui, mix: &mut AudioMix, delay: bool, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    row(ui, 40., |ui| {
        setting(ui, tr("Level", "Уровень"), |ui| {
            ui.spacing_mut().slider_width = 195.;
            ui.add(
                egui::Slider::new(&mut mix.gain_db, -80.0..=12.)
                    .fixed_decimals(1)
                    .suffix(" dB"),
            );
        });
    });
    if delay {
        row(ui, 40., |ui| {
            setting(ui, tr("Delay", "Задержка"), |ui| {
                ui.add(
                    egui::DragValue::new(&mut mix.delay_ms)
                        .range(0..=10000)
                        .suffix(tr(" ms", " мс")),
                );
            });
        });
    }
}
fn routing(ui: &mut Ui, mix: &mut AudioMix, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let button = ui.add_sized(
        [126., 22.],
        egui::Button::new(tr("Routing…", "Маршрутизация…")),
    );
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .layout(egui::Layout::top_down(Align::Min))
        .show(|ui| {
            ui.set_min_width(247.);
            ui.horizontal(|ui| {
                ui.menu_button(tr("Assignments…", "Назначения…"), |ui| {
                    for (automatic, text) in
                        [(true, tr("Auto", "Авто")), (false, tr("Clear", "Убрать"))]
                    {
                        if ui.button(text).clicked() {
                            for i in 0..mix.channels {
                                for j in 0..mix.channels {
                                    mix.matrix[i][j] = automatic && i == j;
                                }
                            }
                            ui.close();
                        }
                    }
                });
                ui.label(tr("Device channels", "Канал устройства"));
            });
            let size = if mix.channels > 4 { 23. } else { 35. };
            ui.spacing_mut().item_spacing = vec2(1., 1.);
            ui.horizontal(|ui| {
                ui.add_space(129.);
                for out in 0..mix.channels {
                    ui.add_sized([size, 20.], egui::Label::new((out + 1).to_string()));
                }
            });
            for input in 0..mix.channels {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [72., 22.],
                        egui::Label::new(format!("{} {}", tr("Channel", "Канал"), input + 1)),
                    );
                    ui.toggle_value(&mut mix.mute[input], tr("M", "З"))
                        .on_hover_text(tr("Mute", "Отключить звук"));
                    ui.toggle_value(&mut mix.solo[input], tr("S", "С"))
                        .on_hover_text(tr("Solo", "Соло"));
                    for output in 0..mix.channels {
                        let on = &mut mix.matrix[input][output];
                        let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
                        if r.clicked() {
                            *on = !*on;
                        }
                        ui.painter().rect_filled(
                            rect,
                            0.,
                            if *on {
                                Color32::from_rgb(135, 207, 247)
                            } else {
                                Color32::from_gray(63)
                            },
                        );
                        if r.hovered() {
                            ui.painter().rect_stroke(
                                rect,
                                0.,
                                Stroke::new(1., Color32::WHITE),
                                StrokeKind::Inside,
                            );
                        }
                    }
                });
            }
        });
}
pub(super) fn audio(
    ui: &mut Ui,
    draft: &mut GeneralDraft,
    ru: bool,
    _actions: &mut SettingsActions,
) {
    let tr = |en, rus| if ru { rus } else { en };
    row(ui, 37., |ui| {
        setting(
            ui,
            tr("Channel count", "Счётчик канала"),
            |ui| {
                let mut channels = draft.options.main_audio.channels;
                if ui
                    .add(egui::DragValue::new(&mut channels).range(1..=8))
                    .changed()
                {
                    draft.options.main_audio.resize(channels);
                    draft.options.inspector_audio.resize(channels);
                }
            },
        );
    });
    for (i, (title, mix)) in [
        (
            tr("Inspector", "Инспектор"),
            &mut draft.options.inspector_audio,
        ),
        (tr("Main", "Основные"), &mut draft.options.main_audio),
    ]
    .into_iter()
    .enumerate()
    {
        ui.push_id(("audio-bus", i), |ui| {
            section(ui, title);
            row(ui, 67., |ui| {
                setting(ui, tr("Device", "Устройство"), |ui| {
                    let fallback = if i == 0 {
                        tr("Listen on main", "Слушать на основном")
                    } else {
                        tr("System settings", "Системные настройки")
                    };
                    egui::ComboBox::from_id_salt(("audio-device", i))
                        .selected_text(mix.device.as_deref().unwrap_or(fallback))
                        .width(193.)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut mix.device, None, fallback);
                            for (_, name) in
                                draft.devices.iter().filter(|(kind, _)| kind == "output")
                            {
                                ui.selectable_value(&mut mix.device, Some(name.clone()), name);
                            }
                        });
                });
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(i == 1 || mix.device.is_some(), |ui| routing(ui, mix, ru));
                });
            });
            ui.add_enabled_ui(i == 1 || mix.device.is_some(), |ui| {
                volume(ui, mix, i == 1, ru)
            });
        });
    }
    section(ui, tr("SDI & NDI", "SDI и NDI"));
    ui.add_enabled_ui(false, |ui| {
        let mut mix = AudioMix::default();
        row(ui, 68., |ui| {
            setting(ui, tr("Enable", "Включить"), |ui| {
                switch(ui, &mut false, "SDI/NDI")
            });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                routing(ui, &mut mix, ru)
            });
        });
        volume(ui, &mut mix, true, ru);
    })
    .response
    .on_disabled_hover_text(tr(
        "An SDI or NDI adapter is required.",
        "Требуется адаптер SDI или NDI.",
    ));
}

pub(super) fn discover() -> Vec<(String, String)> {
    let mut result = vec![];
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/video4linux") {
            for entry in entries.flatten() {
                let device = entry.file_name().to_string_lossy().into_owned();
                if !device
                    .strip_prefix("video")
                    .is_some_and(|suffix| suffix.parse::<u32>().is_ok())
                {
                    continue;
                }
                let device_name =
                    std::fs::read_to_string(entry.path().join("name")).unwrap_or_default();
                result.push((
                    "video".into(),
                    format!("{} (/dev/{device})", device_name.trim()),
                ));
            }
        }
        for (kind, source) in [("input", "sources"), ("output", "sinks")] {
            if let Ok(output) = std::process::Command::new("pactl")
                .args(["list", "short", source])
                .output()
            {
                for line in String::from_utf8_lossy(&output.stdout).lines() {
                    if let Some(name) = line
                        .split_whitespace()
                        .nth(1)
                        .filter(|s| s.len() < 512 && !s.ends_with(".monitor"))
                    {
                        result.push((kind.into(), name.into()));
                    }
                }
            }
        }
    }
    result.extend(crate::midi::ports());
    result.sort();
    result
}

pub(super) fn network(ui: &mut Ui, draft: &mut GeneralDraft, ru: bool, port: u16, connected: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    ui.add_enabled_ui(false, |ui| {
        option(ui, tr("Enable network", "Включить сеть"), "", &mut false);
    })
    .response
    .on_disabled_hover_text(tr(
        "Remote access is unavailable. The show runs locally.",
        "Сетевой пульт недоступен. Показ работает локально.",
    ));
    row(ui, 42., |ui| {
        setting(ui, tr("Network name", "Название сети"), |ui| {
            ui.add_sized(
                [125., 22.],
                egui::TextEdit::singleline(&mut draft.options.remote_name).char_limit(80),
            )
        });
    });
    row(ui, 39., |ui| {
        setting(ui, tr("IP address", "IP-адрес"), |ui| {
            if connected {
                ui.weak("127.0.0.1")
                    .on_hover_text(format!("Local API · {port}"));
            }
        });
    });
    ui.add_enabled_ui(false, |ui| {
        row(ui, 42., |ui| {
            setting(ui, tr("Port", "Порт"), |ui| {
                ui.add_sized(
                    [75., 22.],
                    egui::DragValue::new(&mut draft.options.remote_port).range(1..=65535),
                )
            });
        });
        option(
            ui,
            tr(
                "Select a new port on failure",
                "Автоматический выбор нового порта в случае сбоя",
            ),
            "",
            &mut draft.options.fallback_port,
        );
    });
    ui.add_space(14.);
    ui.add_enabled_ui(false, |ui| {
        link_row(
            ui,
            Icon::Timeline,
            tr("Network Link", "Привязка сети"),
            tr("Off", "Выключено"),
        )
    });
    for (i, title) in [
        tr("Ekkya Remote", "Пульт Ekkya"),
        tr("Stage App", "Приложение сцены"),
        "TCP/IP",
    ]
    .into_iter()
    .enumerate()
    {
        section(ui, title);
        row(ui, 39., |ui| {
            setting(ui, tr("Enable", "Включить"), |ui| {
                ui.add_enabled_ui(false, |ui| {
                    switch(ui, &mut false, title);
                    let hint = match i {
                        0 => tr("required", "требуемый"),
                        1 => tr("optional", "необязательно"),
                        _ => "0",
                    };
                    let w = if i == 2 { 75. } else { 150. };
                    let (r, _) = ui.allocate_exact_size(vec2(w, 22.), Sense::hover());
                    ui.painter().rect_stroke(
                        r,
                        0.,
                        Stroke::new(1., Color32::from_gray(66)),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        r.left_center() + vec2(4., 0.),
                        Align2::LEFT_CENTER,
                        hint,
                        egui::FontId::proportional(12.),
                        MUTED,
                    );
                    ui.label(if i == 2 {
                        tr("Port:", "Порт:")
                    } else {
                        tr("Password:", "Пароль:")
                    });
                })
                .response
                .on_disabled_hover_text(tr(
                    "Remote control adapter unavailable",
                    "Адаптер удалённого управления не подключён",
                ));
            });
        });
    }
}
pub(super) fn copyright_report(ui: &mut Ui, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    set_widths(ui);
    ui.add_enabled_ui(false, |ui| {
        option(
            ui,
            tr(
                "Automatically report song usage to CCLI",
                "Автоматически сообщать об использовании песни в CCLI",
            ),
            "",
            &mut false,
        )
    })
    .response
    .on_disabled_hover_text(tr("CCLI is not connected", "Сервис CCLI не подключён"));
    section(ui, tr("CCLI usage report", "Отчет об использовании CCLI"));
    let available = ui.available_height();
    egui::ScrollArea::horizontal()
        .max_height((available - 43.).clamp(178., 740.))
        .show(ui, |ui| {
            let w = 685.;
            let h = (available - 46.).clamp(178., 729.);
            let rect = ui.allocate_exact_size(vec2(w, h), Sense::hover()).0;
            ui.painter().rect_filled(rect, 0., Color32::from_gray(35));
            let mut x = rect.left();
            for (label, width) in [
                (tr("Reported", "Сообщено"), 86.),
                (tr("Date used", "Дата использования"), 130.),
                ("№ CCLI", 83.),
                (tr("Title", "Название"), 116.),
                (tr("Author", "Автор"), 88.),
                (tr("Publisher", "Издатель"), 112.),
                (tr("Year", "Год"), 70.),
            ] {
                let r = BoxRect::from_min_size(egui::pos2(x, rect.top()), vec2(width, 24.));
                ui.painter().rect_filled(r, 0., Color32::from_gray(109));
                ui.painter()
                    .vline(x, r.y_range(), Stroke::new(1., Color32::from_gray(141)));
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(12.),
                    Color32::WHITE,
                );
                x += width;
            }
        });
    ui.add_space(10.);
    ui.add_enabled_ui(false, |ui| {
        ui.horizontal(|ui| {
            let _ = ui.button(tr("Clear usage report", "Очистить отчет об использовании"));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let _ = ui.button(tr("Export…", "Экспорт…"));
            });
        });
    });
}
pub(super) fn provider_detail(ui: &mut Ui, name: &str, ru: bool) -> Option<&'static str> {
    let tr = |en, rus| if ru { rus } else { en };
    let (title, description, url) = match name {
        "Planning Center" => (
            "Planning Center",
            tr(
                "Service plans and associated slides, team schedules and media files.",
                "Планы служений, порядок презентаций, расписание команды и медиафайлы.",
            ),
            "https://www.planningcenteronline.com/",
        ),
        "MultiTracks" => (
            "MultiTracks.com",
            tr(
                "Songs, lyrics and synchronized playback.",
                "Песни, тексты и синхронизация с воспроизведением.",
            ),
            "https://www.multitracks.com/",
        ),
        "Resi" => (
            "Resi",
            tr(
                "Live streaming through a Resi account. You can use RTMP or record directly to disk in the capture settings.",
                "Трансляции через учётную запись Resi. В настройках захвата доступны RTMP и запись на диск.",
            ),
            "https://resi.io/",
        ),
        "Amazing" | "Потрясающе" => (
            "Amazing",
            tr(
                "Lesson plans and playlists for children's and youth ministries.",
                "Планы занятий и плейлисты для детских и молодёжных служений.",
            ),
            "https://joinamazing.com/",
        ),
        _ => (
            "SongSelect",
            tr(
                "Song lyrics and licensing information from CCLI.",
                "Тексты песен и сведения об авторских правах CCLI.",
            ),
            "https://songselect.ccli.com/",
        ),
    };
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(9.);
        ui.label(
            RichText::new(title)
                .font(brand::font(39., true))
                .color(if name == "Resi" {
                    Color32::from_rgb(255, 98, 97)
                } else {
                    Color32::WHITE
                }),
        );
        ui.add_space(24.);
        ui.label(description);
        ui.add_space(11.);
        muted(
            ui,
            tr(
                "No account connected. Sign-in opens the provider website.",
                "Сервис не подключён. Вход откроет сайт сервиса.",
            ),
        );
        ui.add_space(19.);
        clicked = ui
            .add_sized(
                [100., 22.],
                egui::Button::new(if name == "Resi" {
                    tr("Learn more…", "Подробнее…")
                } else {
                    tr("Sign in ↗", "Войти ↗")
                }),
            )
            .clicked();
    });
    clicked.then_some(url)
}
