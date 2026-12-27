//! Inspector and on-air marker controls. The inspector only seeks its own
//! private decoder, action execution belongs to the show supervisor.
use super::*;
use crate::ui::{
    toolbar::{menu, popovers},
    views::DropAction,
};
use egui::{pos2, vec2};
use presenter_media::transport::{TransportAction, TransportStatus};

#[derive(Default)]
pub(super) struct Edit {
    selected: Option<String>,
    clipboard: Option<PlaybackMarker>,
}
const TAGS: [[u8; 4]; 8] = [
    [44, 156, 243, 255],
    [248, 154, 46, 255],
    [168, 102, 234, 255],
    [51, 198, 122, 255],
    [245, 76, 82, 255],
    [246, 208, 68, 255],
    [25, 196, 207, 255],
    [223, 223, 223, 255],
];
fn colour(value: Color) -> Color32 {
    let [r, g, b, a] = value;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub(in crate::ui) fn glyph(ui: &Ui, c: egui::Pos2, color: Color32) {
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            c + vec2(-5., -6.),
            c + vec2(5., -6.),
            c + vec2(5., 1.),
            c + vec2(0., 6.),
            c + vec2(-5., 1.),
        ],
        color,
        Stroke::NONE,
    ));
    for offset in [-3., -1.] {
        ui.painter().line_segment(
            [c + vec2(-3., offset), c + vec2(3., offset)],
            Stroke::new(0.8, Color32::from_gray(42)),
        );
    }
}
fn caption(marker: &PlaybackMarker, p: MediaPresentation) -> String {
    let label = inspector::timecode((p.elapsed_seconds(marker.source_ms) * 1000.).round() as u32);
    if marker.name.is_empty() {
        label
    } else {
        format!("{label}   {}", marker.name)
    }
}
fn valid_position(p: MediaPresentation, source: u32, seconds: f64) -> bool {
    p.contains_time(source) && (seconds <= 0. || p.elapsed_seconds(source) < seconds)
}
pub(in crate::ui) fn ticks(ui: &Ui, r: egui::Rect, asset: &MediaAsset, duration: f64) {
    if duration <= 0. || !duration.is_finite() {
        return;
    }
    for marker in &asset.markers {
        if valid_position(asset.presentation, marker.source_ms, duration) {
            let t = (asset.presentation.elapsed_seconds(marker.source_ms) / duration) as f32;
            let x = r.left() + t * r.width();
            let color = colour(marker.color);
            ui.painter().line_segment(
                [pos2(x, r.top()), pos2(x, r.center().y + 3.)],
                Stroke::new(1.5, color),
            );
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    pos2(x - 3.5, r.top()),
                    pos2(x + 3.5, r.top()),
                    pos2(x, r.top() + 4.),
                ],
                color,
                Stroke::NONE,
            ));
        }
    }
}
pub(in crate::ui) fn jump_menu(
    ui: &mut Ui,
    asset: &MediaAsset,
    duration: f64,
    ru: bool,
) -> Option<f64> {
    let (r, button) = ui.allocate_exact_size(vec2(24., 29.), Sense::click());
    glyph(ui, r.center(), if button.hovered() { TEXT } else { MUTED });
    let button = button.on_hover_text(inspector::text(
        ru,
        "Playback markers",
        "Маркеры воспроизведения",
    ));
    let mut seek = None;
    popovers::dropdown(&button, 281.).show(|ui| {
        menu::desktop_menu_style(ui);
        ui.set_width(270.);
        if asset.markers.is_empty() {
            ui.weak(inspector::text(ru, "No markers", "Нет маркеров"));
        }
        egui::ScrollArea::vertical().max_height(220.).show_rows(
            ui,
            21.,
            asset.markers.len(),
            |ui, range| {
                for marker in &asset.markers[range] {
                    let valid = valid_position(asset.presentation, marker.source_ms, duration);
                    let hit =
                        popovers::row(ui, &caption(marker, asset.presentation), "", false, valid);
                    glyph(
                        ui,
                        hit.rect.left_center() + vec2(13., 0.),
                        colour(marker.color),
                    );
                    if hit.clicked() {
                        seek = Some(asset.presentation.elapsed_seconds(marker.source_ms));
                        ui.close();
                    }
                }
            },
        );
    });
    seek
}
fn add(edit: &mut Edit, asset: &mut MediaAsset, source_ms: u32, copy: Option<PlaybackMarker>) {
    if asset.markers.len() >= 1024 {
        return;
    }
    let mut marker = copy.unwrap_or_else(|| PlaybackMarker {
        id: String::new(),
        name: String::new(),
        source_ms,
        color: TAGS[asset.markers.len() % TAGS.len()],
        actions: Vec::new(),
    });
    marker.id = new_id();
    marker.source_ms = source_ms;
    edit.selected = Some(marker.id.clone());
    asset.markers.push(marker);
    asset.markers.sort_by_key(|m| m.source_ms);
}
fn append(marker: &mut PlaybackMarker, action: SlideAction) {
    if marker.actions.len() < 32 && action.valid() && !marker.actions.contains(&action) {
        marker.actions.push(action);
    }
}
fn action_name(a: &SlideAction, ws: &Workspace, snapshot: &client::Connection, ru: bool) -> String {
    let tr = |a, b| inspector::text(ru, a, b);
    let missing = tr("Unavailable", "Недоступно");
    match a {
        SlideAction::Clear { layer: None } => tr("Clear all", "Очистить всё").into(),
        SlideAction::Clear { layer: Some(layer) } => format!(
            "{} · {}",
            tr("Clear", "Очистить"),
            crate::ui::layer_name(*layer, ru)
        ),
        SlideAction::ClearAudio => tr("Clear audio", "Убрать аудио").into(),
        SlideAction::Group { .. } => tr("Clear group", "Очистить группу").into(),
        SlideAction::Message { text } => format!("{} · {text}", tr("Message", "Сообщение")),
        SlideAction::Media { id } => ws
            .media
            .iter()
            .find(|m| m.id == *id)
            .map_or(missing, |m| commands::title(m))
            .into(),
        SlideAction::Look { id } => ws
            .settings
            .looks
            .iter()
            .find(|m| m.id == *id)
            .map_or(missing, |m| &m.name)
            .into(),
        SlideAction::Stage { layout } => ws
            .stage_layouts
            .iter()
            .find(|m| m.id == *layout)
            .map_or(missing, |m| &m.name)
            .into(),
        SlideAction::Timer { id } => snapshot
            .state
            .timers
            .iter()
            .find(|m| m.id == *id)
            .map_or(missing, |m| &m.name)
            .into(),
        SlideAction::Macro { id } => snapshot.automation["macros"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|m| m["id"].as_str() == Some(id))
            .and_then(|m| m["name"].as_str())
            .unwrap_or(missing)
            .into(),
        SlideAction::Overlay { id } => ws
            .look_slide(id, "Props")
            .map_or(missing, |s| &s.name)
            .into(),
    }
}
fn action_menu(
    ui: &mut Ui,
    app: &App,
    source: &str,
    marker: &mut PlaybackMarker,
    snap: &client::Connection,
    ru: bool,
) {
    let tr = |a, b| inspector::text(ru, a, b);
    let ws = &app.workspace;
    macro_rules! entry {
        ($here:expr,$name:expr,$item:expr) => {
            if $here.button($name).clicked() {
                append(marker, $item);
                $here.close();
            }
        };
    }
    ui.menu_button(tr("Clear", "Убрать"), |ui| {
        entry!(
            ui,
            tr("Clear all", "Очистить всё"),
            SlideAction::Clear { layer: None }
        );
        entry!(ui, tr("Audio", "Аудио"), SlideAction::ClearAudio);
        for layer in [
            Layer::Slide,
            Layer::Media,
            Layer::Messages,
            Layer::Props,
            Layer::Announcements,
        ] {
            entry!(
                ui,
                crate::ui::layer_name(layer, ru),
                SlideAction::Clear { layer: Some(layer) }
            );
        }
    });
    type Actions = Vec<(String, SlideAction)>;
    let choices: [(&str, Actions); 5] = [
        (
            tr("Timer", "Таймер"),
            snap.state
                .timers
                .iter()
                .map(|t| (t.name.clone(), SlideAction::Timer { id: t.id.clone() }))
                .collect(),
        ),
        (
            tr("Stage layout", "Схема сцены"),
            ws.stage_layouts
                .iter()
                .map(|t| {
                    (
                        t.name.clone(),
                        SlideAction::Stage {
                            layout: t.id.clone(),
                        },
                    )
                })
                .collect(),
        ),
        (
            tr("Audience look", "Вид зала"),
            ws.settings
                .looks
                .iter()
                .map(|t| (t.name.clone(), SlideAction::Look { id: t.id.clone() }))
                .collect(),
        ),
        (
            tr("Overlay", "Оверлей"),
            ws.presentations
                .iter()
                .filter(|p| p.category == "Props")
                .flat_map(|p| p.slides.iter())
                .map(|s| (s.name.clone(), SlideAction::Overlay { id: s.id.clone() }))
                .collect(),
        ),
        (
            tr("Macro", "Макрос"),
            snap.automation["macros"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| {
                    Some((
                        m["name"].as_str()?.to_owned(),
                        SlideAction::Macro {
                            id: m["id"].as_str()?.to_owned(),
                        },
                    ))
                })
                .collect(),
        ),
    ];
    for (title, options) in choices {
        if options.is_empty() {
            continue;
        }
        ui.menu_button(title, |ui| {
            egui::ScrollArea::vertical()
                .max_height(230.)
                .show(ui, |ui| {
                    for (name, action) in options {
                        entry!(ui, name, action);
                    }
                });
        });
    }
    if ws.media.iter().any(|m| m.id != source) {
        ui.menu_button(tr("Media", "Мультимедиа"), |ui| {
            ui.set_width(215.);
            egui::ScrollArea::vertical().max_height(220.).show_rows(
                ui,
                22.,
                ws.media.len(),
                |ui, range| {
                    for m in &ws.media[range] {
                        if m.id != source
                            && ui
                                .add_sized(
                                    [215., 22.],
                                    egui::Button::new(commands::title(m)).truncate(),
                                )
                                .clicked()
                        {
                            append(marker, SlideAction::Media { id: m.id.clone() });
                            ui.close();
                        }
                    }
                },
            );
        });
    }
    ui.menu_button(tr("Message", "Сообщение"), |ui| {
        let id = ui.id().with("message");
        let mut t = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        ui.add(
            egui::TextEdit::singleline(&mut t)
                .char_limit(512)
                .hint_text(tr("Message", "Сообщение")),
        );
        if ui
            .add_enabled(
                !t.trim().is_empty(),
                egui::Button::new(tr("Add", "Добавить")),
            )
            .clicked()
        {
            append(
                marker,
                SlideAction::Message {
                    text: t.trim().to_owned(),
                },
            );
            t.clear();
            ui.close();
        }
        ui.data_mut(|d| d.insert_temp(id, t));
    });
}
fn pin(p: MediaPresentation, elapsed: f64, duration: f64) -> u32 {
    let end = p.source_ms(duration).saturating_sub(1).max(p.in_ms);
    p.source_ms(elapsed).min(end)
}

pub(super) fn timeline(
    ui: &mut Ui,
    r: &egui::Response,
    asset: &mut MediaAsset,
    edit: &mut Edit,
    status: &TransportStatus,
    ru: bool,
) -> bool {
    let duration = status.duration_seconds.unwrap_or_default();
    ticks(ui, r.rect, asset, duration);
    if duration <= 0. || !status.available {
        return false;
    }
    let id = r.id.with("marker-time");
    if r.secondary_clicked()
        && let Some(pos) = r.interact_pointer_pos()
    {
        let f = ((pos.x - r.rect.left()) / r.rect.width()).clamp(0., 1.);
        ui.data_mut(|d| d.insert_temp(id, f64::from(f) * duration));
    }
    let mut added = false;
    r.context_menu(|ui| {
        if ui
            .button(inspector::text(ru, "Add marker", "Добавить маркер"))
            .clicked()
        {
            let position = ui
                .data_mut(|d| d.remove_temp::<f64>(id))
                .unwrap_or(status.position_seconds);
            add(
                edit,
                asset,
                pin(asset.presentation, position, duration),
                None,
            );
            added = true;
            ui.close();
        }
    });
    added
}
pub(super) fn panel(
    ui: &mut Ui,
    app: &App,
    asset: &mut MediaAsset,
    edit: &mut Edit,
    monitor: &mut media_monitor::MediaMonitor,
    ru: bool,
) {
    let tr = |a, b| inspector::text(ru, a, b);
    let p = asset.presentation;
    let status = monitor.status();
    let duration = status.duration_seconds.unwrap_or_default();
    let ready = status.available && duration > 0.;
    let now = pin(p, status.position_seconds, duration);
    let snapshot = app.client.snapshot();
    let mut remove = None;
    let mut duplicate = None;
    let mut seek = None;
    let width = ui.available_width();
    let title = tr("Playback markers", "Маркеры воспроизведения");
    ui.horizontal(|ui| {
        ui.strong(title);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(
                    ready && asset.markers.len() < 1024,
                    egui::Button::new("+").min_size(vec2(26., 20.)),
                )
                .on_hover_text(tr("Add marker", "Добавить маркер"))
                .clicked()
            {
                add(edit, asset, now, None);
            }
        });
    });
    ui.separator();
    if asset.markers.is_empty() {
        let (well, hit) = ui.allocate_exact_size(vec2(width, 209.), Sense::click());
        ui.painter().rect_stroke(
            well,
            2.,
            Stroke::new(1., Color32::from_gray(70)),
            egui::StrokeKind::Inside,
        );
        let ink = if ready && hit.hovered() {
            Color32::WHITE
        } else {
            MUTED
        };
        Icon::Plus.paint(ui, well.center() - vec2(0., 10.), 27., ink);
        ui.painter().text(
            well.center() + vec2(0., 16.),
            Align2::CENTER_CENTER,
            tr("Add marker", "Добавить маркер"),
            FontId::proportional(12.),
            ink,
        );
        if ready && hit.clicked() {
            add(edit, asset, now, None);
        }
    }
    let mut changed = false;
    for marker in &mut asset.markers {
        ui.push_id(marker.id.clone(), |ui| {
            let valid = valid_position(p, marker.source_ms, duration);
            let (r, hit) = ui.allocate_exact_size(vec2(width, 28.), Sense::click());
            if edit.selected.as_ref() == Some(&marker.id) || hit.hovered() {
                ui.painter().rect_filled(
                    r,
                    2.,
                    if hit.hovered() {
                        Color32::from_gray(65)
                    } else {
                        Color32::from_rgb(36, 80, 130)
                    },
                );
            }
            glyph(ui, r.left_center() + vec2(11., 0.), colour(marker.color));
            let title = if valid {
                caption(marker, p)
            } else {
                format!(
                    "{} · {}",
                    inspector::timecode(marker.source_ms),
                    tr("Outside clip", "Вне фрагмента")
                )
            };
            ui.painter()
                .with_clip_rect(r.intersect(ui.clip_rect()))
                .text(
                    r.left_center() + vec2(24., 0.),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(11.5),
                    if valid { TEXT } else { MUTED },
                );
            if hit.clicked() || hit.secondary_clicked() {
                edit.selected = Some(marker.id.clone());
            }
            if hit.clicked() && valid && ready {
                seek = Some(p.elapsed_seconds(marker.source_ms));
            }
            if let Some(payload) = hit.dnd_release_payload::<DropAction>()
                && let DropAction::Direct(action) = &*payload
            {
                append(marker, action.clone());
            }
            if let Some(media) = hit.dnd_release_payload::<MediaDrag>()
                && media.asset != asset.id
            {
                append(
                    marker,
                    SlideAction::Media {
                        id: media.asset.clone(),
                    },
                );
            }
            hit.context_menu(|ui| {
                if ui.button(tr("Rename", "Переименовать")).clicked() {
                    edit.selected = Some(marker.id.clone());
                    ui.ctx().memory_mut(|m| {
                        m.request_focus(egui::Id::new(("marker-name", &marker.id)))
                    });
                    ui.close();
                }
                if ui
                    .add_enabled(
                        ready,
                        egui::Button::new(tr("Move to playhead", "Переместить к курсору")),
                    )
                    .clicked()
                {
                    marker.source_ms = now;
                    changed = true;
                    ui.close();
                }
                if ui.button(tr("Copy", "Копировать")).clicked() {
                    edit.clipboard = Some(marker.clone());
                    ui.close();
                }
                if ready
                    && let Some(copy) = edit.clipboard.as_ref()
                    && ui.button(tr("Paste", "Вставить")).clicked()
                {
                    duplicate = Some((copy.clone(), now));
                    ui.close();
                }
                if ui.button(tr("Duplicate", "Дублировать")).clicked() {
                    duplicate = Some((marker.clone(), marker.source_ms));
                    ui.close();
                }
                if ui.button(tr("Cut", "Вырезать")).clicked() {
                    edit.clipboard = Some(marker.clone());
                    remove = Some(marker.id.clone());
                    ui.close();
                }
                if ui.button(tr("Delete", "Удалить")).clicked() {
                    remove = Some(marker.id.clone());
                    ui.close();
                }
            });
            if edit.selected.as_ref() != Some(&marker.id) {
                return;
            }
            ui.add_sized(
                [width, 22.],
                egui::TextEdit::singleline(&mut marker.name)
                    .id(egui::Id::new(("marker-name", &marker.id)))
                    .char_limit(240)
                    .hint_text(tr("Name", "Название")),
            );
            ui.horizontal(|ui| {
                for color in TAGS {
                    let (r, hit) = ui.allocate_exact_size(vec2(17., 17.), Sense::click());
                    ui.painter().circle_filled(r.center(), 6., colour(color));
                    if color == marker.color {
                        ui.painter()
                            .circle_stroke(r.center(), 7.5, Stroke::new(1., TEXT));
                    }
                    if hit.clicked() {
                        marker.color = color;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("−")
                        .on_hover_text(tr("Delete marker", "Удалить маркер"))
                        .clicked()
                    {
                        remove = Some(marker.id.clone());
                    }
                    if ui
                        .add_enabled(ready, egui::Button::new(tr("At playhead", "К курсору")))
                        .clicked()
                    {
                        marker.source_ms = now;
                        changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(tr("Time", "Время"));
                let mut value = marker.source_ms;
                if ui
                    .add(
                        egui::DragValue::new(&mut value)
                            .speed(33.)
                            .range(0..=86_400_000)
                            .custom_formatter(|n, _| inspector::timecode(n as u32))
                            .custom_parser(inspector::parse_timecode),
                    )
                    .changed()
                {
                    marker.source_ms = value;
                    changed = true;
                }
                ui.add_enabled_ui(marker.actions.len() < 32, |ui| {
                    ui.menu_button(tr("Add action", "Добавить действие"), |ui| {
                        action_menu(ui, app, &asset.id, marker, &snapshot, ru)
                    });
                });
            });
            let mut remove_action = None;
            for (i, action) in marker.actions.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        if let SlideAction::Message { text } = action {
                            ui.add_sized(
                                [width - 34., 22.],
                                egui::TextEdit::singleline(text).char_limit(1024),
                            );
                        } else {
                            ui.add_sized(
                                [width - 34., 22.],
                                egui::Label::new(action_name(
                                    action,
                                    &app.workspace,
                                    &snapshot,
                                    ru,
                                ))
                                .truncate(),
                            );
                        }
                        if ui
                            .button("×")
                            .on_hover_text(tr("Remove action", "Убрать действие"))
                            .clicked()
                        {
                            remove_action = Some(i);
                        }
                    })
                });
            }
            if let Some(index) = remove_action {
                marker.actions.remove(index);
            }
            ui.separator();
        });
    }
    if let Some(id) = remove {
        asset.markers.retain(|marker| marker.id != id);
        edit.selected = None;
    }
    if let Some((copy, position)) = duplicate {
        add(edit, asset, position, Some(copy));
    }
    if changed {
        asset.markers.sort_by_key(|m| m.source_ms);
    }
    if let Some(seconds) = seek {
        monitor.command(TransportAction::Seek { seconds });
    }
}

const TEXT: Color32 = Color32::from_gray(232);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn markers_keep_source_positions_and_owned_actions_when_duplicated() {
        let mut asset = MediaAsset {
            markers: Vec::new(),
            id: new_id(),
            name: "Clip".into(),
            path: "source.mp4".into(),
            kind: MediaKind::Video,
            looping: false,
            muted: false,
            presentation: MediaPresentation {
                in_ms: 1000,
                out_ms: Some(6000),
                rate_percent: 200,
                ..Default::default()
            },
        };
        let mut edit = Edit::default();
        add(&mut edit, &mut asset, 5000, None);
        let m = &mut asset.markers[0];
        append(
            m,
            SlideAction::Message {
                text: "Next".into(),
            },
        );
        let copy = m.clone();
        add(&mut edit, &mut asset, 2000, Some(copy.clone()));
        assert_ne!(asset.markers[0].id, copy.id);
        assert_eq!(asset.markers[0].actions, copy.actions);
        assert_eq!(asset.presentation.elapsed_seconds(copy.source_ms), 2.);
        assert_eq!(asset.presentation.source_ms(1.), 3000);
        assert_eq!(pin(asset.presentation, 3., 2.5), 5999);
        asset.presentation.in_ms = 3000;
        assert!(!valid_position(asset.presentation, 2000, 1.5));
        assert!(valid_position(asset.presentation, 5000, 1.5));
        assert_eq!(asset.markers.len(), 2);
        assert!(asset.validate_playback().is_ok());
    }
}
