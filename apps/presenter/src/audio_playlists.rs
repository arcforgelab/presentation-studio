use super::*;
use crate::ui::{
    control_bin::{Edit, Rename, inline, last_press, shortcuts},
    show_panel::SELECTED,
    toolbar::menu,
};
use egui::{Rect as Area, vec2};

// The first motion event may already be on the next row by the time egui
// runs its hit test. Use the position stored in the actual button event and
// keep only the stable id across frames, independent of selection or sorting.
pub(super) struct PlaylistDrag {
    source: String,
    origin: egui::Pos2,
    frame: u64,
}

struct PlaylistRow<'a> {
    id: &'a str,
    hit: Area,
    label: Area,
}

fn playlist_gesture(
    ui: &Ui,
    rows: &[PlaylistRow<'_>],
    state: &mut MediaUiState,
) -> Option<(String, String)> {
    use egui::{Event, PointerButton::Primary};
    let ctx = ui.ctx();
    let frame = ctx.cumulative_frame_nr();
    let mut pending = state.audio_drag.take().filter(|drag| {
        frame <= drag.frame.saturating_add(1) && rows.iter().any(|row| row.id == drag.source)
    });
    if !ui.is_enabled()
        || egui::Popup::is_any_open(ctx)
        || ui.input(|i| {
            !i.focused
                || i.key_pressed(egui::Key::Escape)
                || i.events
                    .iter()
                    .any(|e| matches!(e, Event::PointerGone | Event::WindowFocused(false)))
        })
    {
        return None;
    }
    let (press, release, hover, down) = ui.input(|i| {
        let mut press = None;
        let mut release = None;
        for event in &i.events {
            if let Event::PointerButton {
                pos,
                button: Primary,
                pressed,
                ..
            } = event
            {
                if *pressed {
                    press = Some(*pos);
                    release = None;
                } else {
                    release = Some(*pos);
                }
            }
        }
        (
            press,
            release,
            i.pointer.interact_pos(),
            i.pointer.primary_down(),
        )
    });
    let visible = |pos: egui::Pos2| {
        ui.clip_rect().contains(pos) && ctx.layer_id_at(pos) == Some(ui.layer_id())
    };
    if let Some(pos) = press {
        pending = rows
            .iter()
            .find(|row| {
                row.label.contains(pos)
                    && visible(pos)
                    && state
                        .audio_edit
                        .as_ref()
                        .is_none_or(|edit| edit.id != row.id)
            })
            .map(|row| PlaylistDrag {
                source: row.id.to_owned(),
                origin: pos,
                frame,
            });
    }
    let mut drag = pending?;
    let target = release.or(hover).and_then(|pos| {
        (visible(pos)
            && pos.distance(drag.origin) > ctx.options(|o| o.input_options.max_click_dist))
        .then(|| {
            rows.iter()
                .find(|row| row.hit.contains(pos) && row.id != drag.source)
        })
        .flatten()
    });
    if release.is_some() {
        return target.map(|row| (drag.source, row.id.to_owned()));
    }
    if down {
        if let Some(row) = target {
            ui.painter().hline(
                row.label.x_range(),
                row.label.top() + 1.,
                Stroke::new(2., BLUE),
            );
        }
        drag.frame = frame;
        state.audio_drag = Some(drag);
    }
    None
}

fn in_branch<'a>(items: &'a [MediaCollection], root: &str) -> Vec<&'a MediaCollection> {
    let mut out = vec![];
    if let Some(parent) = items.iter().find(|c| c.id == root) {
        out.push(parent);
    }
    let mut i = 0;
    while i < out.len() && i < items.len() {
        let node = out[i];
        out.extend(
            items
                .iter()
                .filter(|v| v.parent_id.as_ref() == Some(&node.id)),
        );
        i += 1;
    }
    out
}
fn draw_icon(ui: &Ui, center: egui::Pos2, folder: bool) {
    let d = Area::from_center_size(center, vec2(16., 16.));
    ui.painter()
        .rect_filled(d, 3., Color32::from_rgb(48, 156, 214));
    ui.painter().rect_filled(
        Area::from_min_size(d.min, vec2(6., 16.)),
        2.,
        Color32::from_rgb(91, 195, 239),
    );
    if folder {
        Icon::Folder.paint(ui, center, 13., Color32::WHITE);
    } else {
        for y in [-4., -1., 2.] {
            ui.painter().hline(
                center.x - 5.0..=center.x - 1.,
                center.y + y,
                Stroke::new(0.9, Color32::WHITE),
            );
        }
        Icon::Audio.paint(ui, center + vec2(2., 2.), 10., Color32::WHITE);
    }
}
impl App {
    pub(in crate::ui) fn audio_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        if self.media_ui.audio_edit.is_none()
            && self.media_ui.audio_focus
            && self.media_ui.audio_collection.is_some()
            && let Some(edit @ (Edit::Delete | Edit::Duplicate | Edit::Name)) = shortcuts(ctx)
        {
            self.media_ui.audio_cmd = Some(edit);
            true
        } else {
            false
        }
    }
    pub(super) fn audio_new_menu(&mut self, hit: &egui::Response, state: &mut MediaUiState) {
        egui::Popup::menu(hit)
            .frame(menu::menu_frame_for(true))
            .show(|ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(202.);
                for folder in [false, true] {
                    let label = if folder {
                        self.tr("New playlist folder", "Новая папка с плейлистами")
                    } else {
                        self.tr("New playlist", "Новый плейлист")
                    };
                    let (r, b) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::click());
                    if b.hovered() {
                        ui.painter()
                            .rect_filled(r, 0., Color32::from_rgb(83, 111, 141));
                    }
                    draw_icon(ui, r.left_center() + vec2(12., 0.), folder);
                    ui.painter().text(
                        r.left_center() + vec2(29., 0.),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(12.),
                        Color32::WHITE,
                    );
                    if b.clicked() {
                        let base = if folder {
                            self.tr("Untitled folder", "Папка без названия")
                        } else {
                            self.tr("Playlist", "Плейлист")
                        };
                        let mut index = 1;
                        let mut value = if folder {
                            base.to_owned()
                        } else {
                            format!("{base} 1")
                        };
                        while self
                            .workspace
                            .media_collections
                            .iter()
                            .any(|c| c.name == value)
                        {
                            index += 1;
                            value = format!("{base} {index}");
                        }
                        let id = new_id();
                        self.checkpoint();
                        self.workspace.media_collections.push(MediaCollection {
                            folder,
                            id: id.clone(),
                            name: value.clone(),
                            parent_id: None,
                            asset_ids: vec![],
                            kind: MediaCollectionKind::Audio,
                        });
                        state.audio_edit = Some(Rename::new(&id, &value));
                        state.audio_collection = Some(id);
                        state.audio_focus = true;
                        state.audio_initialized = true;
                        state.audio_collapsed = false;
                        ui.close();
                    }
                }
            });
    }
    pub(super) fn audio_compact(
        &mut self,
        ui: &mut Ui,
        r: Area,
        items: &[MediaCollection],
        unassigned: bool,
        state: &mut MediaUiState,
    ) {
        let all = self.tr("All Audio", "Все аудио");
        let selected = items
            .iter()
            .find(|c| state.audio_collection.as_ref() == Some(&c.id));
        let caption = selected.map_or(all, |c| &c.name);
        draw_icon(
            ui,
            r.left_center() + vec2(22., 0.),
            selected.is_some_and(|s| s.folder),
        );
        let text = ui
            .painter()
            .with_clip_rect(r.intersect(ui.clip_rect()))
            .text(
                r.left_center() + vec2(34., 0.),
                Align2::LEFT_CENTER,
                caption,
                FontId::proportional(12.),
                MUTED,
            );
        Icon::ChevronDown.paint(
            ui,
            egui::pos2((text.right() + 13.).min(r.right() - 15.), r.center().y),
            14.,
            MUTED,
        );
        let hit = ui.interact(r, ui.id().with("audio-compact"), Sense::click());
        egui::Popup::menu(&hit)
            .frame(menu::menu_frame_for(true))
            .show(|ui| {
                menu::desktop_menu_style(ui);
                if (items.is_empty() || unassigned) && ui.button(all).clicked() {
                    state.audio_collection = None;
                    ui.close();
                }
                for c in items {
                    if ui
                        .selectable_label(state.audio_collection.as_ref() == Some(&c.id), &c.name)
                        .clicked()
                    {
                        state.audio_collection = Some(c.id.clone());
                        ui.close();
                    }
                }
            });
    }

    pub(super) fn audio_playlist_rows(
        &mut self,
        ui: &mut Ui,
        rect: Area,
        items: &[MediaCollection],
        unassigned: bool,
        state: &mut MediaUiState,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        if let Some(pos) = last_press(ui.ctx()) {
            state.audio_focus = rect.contains(pos);
        }
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("audio-sources")
                .max_rect(rect)
                .layout(egui::Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        let mut order = vec![];
        collection_order(
            items,
            MediaCollectionKind::Audio,
            None,
            0,
            &state.expanded_collections,
            &mut order,
        );
        let mut do_action = state.audio_collection.clone().zip(state.audio_cmd.take());
        let mut reparent = None;
        egui::ScrollArea::vertical()
            .id_salt("audio-playlists")
            .max_height(rect.height())
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                if (items.is_empty() || unassigned || state.audio_collection.is_none())
                    && row(
                        ui,
                        Icon::Audio,
                        tr("All Audio", "Все аудио"),
                        state.audio_collection.is_none(),
                        MUTED,
                        1,
                    )
                    .clicked()
                {
                    state.audio_collection = None;
                }
                let mut rows = Vec::with_capacity(order.len());
                for (c, depth) in order {
                    let (r, hit) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 22.),
                        Sense::click_and_drag(),
                    );
                    let p = r.left_center() + vec2((depth.min(9) + 1) as f32 * 15., 0.);
                    let label = Area::from_min_max(egui::pos2(p.x, r.top()), r.max);
                    let chosen = state.audio_collection.as_ref() == Some(&c.id);
                    let is_open = state.expanded_collections.contains(&c.id);
                    let has_child = items.iter().any(|v| v.parent_id.as_ref() == Some(&c.id));
                    if chosen || hit.hovered() {
                        ui.painter().rect(
                            label,
                            1.,
                            if chosen && state.audio_focus {
                                SELECTED
                            } else {
                                Color32::from_gray(if chosen { 88 } else { 78 })
                            },
                            Stroke::new(
                                1.,
                                if chosen && state.audio_focus {
                                    BLUE
                                } else {
                                    Color32::from_gray(108)
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if has_child {
                        let center = p - vec2(7., 0.);
                        let disclosure = ui.interact(
                            Area::from_center_size(center, vec2(14., 21.)),
                            ui.id().with(("children", &c.id)),
                            Sense::click(),
                        );
                        if is_open {
                            Icon::ChevronDown.paint(ui, center, 11., MUTED);
                        } else {
                            Icon::ChevronRight.paint(ui, center, 11., MUTED);
                        }
                        if disclosure.clicked() {
                            if is_open {
                                state.expanded_collections.remove(&c.id);
                            } else {
                                state.expanded_collections.insert(c.id.clone());
                            }
                        }
                    }
                    draw_icon(ui, p + vec2(10., 0.), c.folder);
                    if state.audio_edit.as_ref().is_some_and(|n| n.id == c.id) {
                        let field =
                            Area::from_min_max(label.min + vec2(23., 1.), label.max - vec2(2., 1.));
                        if let Some(name) = inline(ui, field, &mut state.audio_edit)
                            && name != c.name
                            && let Some(i) = self
                                .workspace
                                .media_collections
                                .iter()
                                .position(|a| a.id == c.id)
                        {
                            self.checkpoint();
                            self.workspace.media_collections[i].name = name;
                        }
                    } else {
                        ui.painter()
                            .with_clip_rect(label.intersect(ui.clip_rect()))
                            .text(
                                p + vec2(24., 0.),
                                Align2::LEFT_CENTER,
                                &c.name,
                                FontId::proportional(12.),
                                Color32::from_gray(234),
                            );
                    }
                    if hit.clicked() || hit.secondary_clicked() {
                        state.audio_collection = Some(c.id.clone());
                    }
                    if hit.double_clicked() {
                        do_action = Some((c.id.clone(), Edit::Name));
                    }
                    egui::Popup::context_menu(&hit)
                        .frame(menu::menu_frame_for(true))
                        .show(|ui| {
                            menu::desktop_menu_style(ui);
                            ui.set_width(190.);
                            for (edit, label, shortcut) in [
                                (Edit::Duplicate, tr("Duplicate", "Дублировать"), "Ctrl+D"),
                                (Edit::Delete, tr("Delete", "Удалить"), "Delete"),
                                (Edit::Name, tr("Rename", "Переименовать"), ""),
                            ] {
                                if ui
                                    .add(
                                        egui::Button::new(label)
                                            .shortcut_text(shortcut)
                                            .frame(false),
                                    )
                                    .clicked()
                                {
                                    do_action = Some((c.id.clone(), edit));
                                    ui.close();
                                }
                            }
                        });
                    rows.push(PlaylistRow {
                        id: &c.id,
                        hit: r,
                        label,
                    });
                    if !c.folder {
                        state.collection_regions.push((r, c.id.clone(), true));
                        self.asset_drop(&hit, &c.id, None);
                    }
                }
                reparent = playlist_gesture(ui, &rows, state);
            });
        if let Some((from, to)) = reparent
            && let Some(target) = items.iter().find(|c| c.id == to)
            && !in_branch(items, &from).iter().any(|c| c.id == to)
        {
            let mut ws = self.workspace.clone();
            if let Some(index) = ws.media_collections.iter().position(|c| c.id == from) {
                let mut moved = ws.media_collections.remove(index);
                moved.parent_id = if target.folder {
                    Some(to.clone())
                } else {
                    target.parent_id.clone()
                };
                let i = ws
                    .media_collections
                    .iter()
                    .position(|c| c.id == to)
                    .unwrap_or_default();
                ws.media_collections
                    .insert(i + usize::from(target.folder), moved);
                if ws.validate().is_ok() {
                    self.checkpoint();
                    self.workspace = ws;
                    state.audio_collection = Some(from);
                    if target.folder {
                        state.expanded_collections.insert(to);
                    }
                }
            }
        }
        if let Some((id, cmd)) = do_action
            && let Some(c) = items.iter().find(|c| c.id == id)
        {
            match cmd {
                Edit::Name => state.audio_edit = Some(Rename::new(&id, &c.name)),
                Edit::Duplicate => {
                    let children = in_branch(items, &id);
                    let ids = children
                        .iter()
                        .map(|v| (v.id.clone(), new_id()))
                        .collect::<std::collections::HashMap<_, _>>();
                    self.checkpoint();
                    for child in children {
                        let mut v = child.clone();
                        v.id = ids[&v.id].clone();
                        if child.id == id {
                            v.name.push_str(tr(" copy", " — копия"));
                        } else {
                            v.parent_id = v.parent_id.and_then(|k| ids.get(&k).cloned());
                        }
                        self.workspace.media_collections.push(v);
                    }
                    state.audio_collection = Some(ids[&id].clone());
                }
                Edit::Delete => {
                    self.checkpoint();
                    for v in &mut self.workspace.media_collections {
                        if v.parent_id.as_ref() == Some(&id) {
                            v.parent_id.clone_from(&c.parent_id);
                        }
                    }
                    self.workspace.media_collections.retain(|v| v.id != id);
                    state.audio_collection = items
                        .iter()
                        .find(|v| v.id != id && !v.folder)
                        .map(|v| v.id.clone());
                    state.expanded_collections.remove(&id);
                }
                _ => {}
            }
        }
    }
}
