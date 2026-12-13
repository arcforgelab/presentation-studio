use super::*;
use egui::{Color32, Sense, Stroke, Vec2};
#[path = "editor_commands.rs"]
pub(crate) mod commands;
#[path = "editor_inspector.rs"]
pub(crate) mod inspector;
impl App {
    pub(crate) fn editor(&mut self, ui: &mut egui::Ui) {
        if self.selected().is_none() {
            ui.label(self.tr("Select a presentation", "Выберите презентацию"));
            return;
        }
        self.editor_keyboard(ui.ctx());
        egui::Panel::left("editor_navigator")
            .default_size(175.0)
            .min_size(140.0)
            .max_size(300.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(47))
                    .inner_margin(6),
            )
            .show(ui, |ui| self.editor_navigator(ui));
        egui::Panel::right("editor_inspector")
            .default_size(290.0)
            .min_size(250.0)
            .max_size(450.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(47))
                    .inner_margin(8),
            )
            .show(ui, |ui| self.editor_inspector(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(35))
                    .inner_margin(8),
            )
            .show(ui, |ui| {
                egui::Panel::bottom("editor_slide_notes")
                    .default_size(90.0)
                    .min_size(50.0)
                    .show(ui, |ui| {
                        ui.small(self.tr("SLIDE NOTES", "ЗАМЕТКИ СЛАЙДА"));
                        let notes = self.slide().map(|s| s.notes.clone()).unwrap_or_default();
                        let mut edited = notes.clone();
                        ui.add(
                            egui::TextEdit::multiline(&mut edited)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3),
                        );
                        if edited != notes {
                            self.checkpoint();
                            if let Some(slide) = self
                                .workspace
                                .presentations
                                .get_mut(self.selected_presentation)
                                .and_then(|p| p.slides.get_mut(self.selected_slide))
                            {
                                slide.notes = edited;
                            }
                        }
                    });
                self.editor_canvas(ui);
            });
    }
    fn editor_navigator(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.strong(self.tr("SLIDES", "СЛАЙДЫ"));
            if ui.small_button("+").clicked() {
                self.add_slide();
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("editor_slide_navigator")
            .max_height((ui.available_height() * 0.60).max(80.0))
            .show(ui, |ui| {
                for (index, slide) in p.slides.iter().enumerate() {
                    let width = ui.available_width();
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(width, width * 9.0 / 16.0 + 18.0),
                        Sense::click(),
                    );
                    if index == self.selected_slide {
                        ui.painter().rect_filled(rect, 2.0, ui::BLUE);
                    }
                    let thumb = egui::Rect::from_min_size(
                        rect.min + Vec2::splat(3.0),
                        Vec2::new(width - 6.0, (width - 6.0) * 9.0 / 16.0),
                    );
                    ui.painter().rect_filled(thumb, 0.0, Color32::BLACK);
                    ui::paint_thumbnail(
                        &mut self.renderer,
                        ui,
                        thumb,
                        slide,
                        &RenderOptions::default(),
                    );
                    ui.painter().text(
                        rect.left_bottom() + Vec2::new(3.0, -2.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{}  {}", index + 1, slide.name),
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    if response.clicked() {
                        self.selected_slide = index;
                        self.selected_object = None;
                    }
                    response.context_menu(|ui| {
                        if ui
                            .button(self.tr("Duplicate slide", "Дублировать слайд"))
                            .clicked()
                        {
                            self.duplicate_slide(index);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                index > 0,
                                egui::Button::new(self.tr("Move up", "Переместить выше")),
                            )
                            .clicked()
                        {
                            self.checkpoint();
                            self.workspace.presentations[self.selected_presentation]
                                .slides
                                .swap(index, index - 1);
                            self.selected_slide = index - 1;
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                index + 1 < p.slides.len(),
                                egui::Button::new(self.tr("Move down", "Переместить ниже")),
                            )
                            .clicked()
                        {
                            self.checkpoint();
                            self.workspace.presentations[self.selected_presentation]
                                .slides
                                .swap(index, index + 1);
                            self.selected_slide = index + 1;
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                p.slides.len() > 1,
                                egui::Button::new(self.tr("Delete slide", "Удалить слайд")),
                            )
                            .clicked()
                        {
                            self.checkpoint();
                            let slides = &mut self.workspace.presentations
                                [self.selected_presentation]
                                .slides;
                            slides.remove(index);
                            self.selected_slide = index.min(slides.len() - 1);
                            self.selected_object = None;
                            ui.close();
                        }
                    });
                }
            });
        ui.separator();
        ui.strong(self.tr("OBJECTS", "ОБЪЕКТЫ"));
        let Some(slide) = self.slide().cloned() else {
            return;
        };
        let selected_ids = self.editor_selection(ui.ctx());
        egui::ScrollArea::vertical()
            .id_salt("editor_object_navigator")
            .show(ui, |ui| {
                for (index, object) in slide.objects.iter().enumerate().rev() {
                    ui.horizontal(|ui| {
                        let response =
                            ui.selectable_label(selected_ids.contains(&object.id), &object.name);
                        if response.clicked() {
                            self.editor_select_index(
                                ui.ctx(),
                                Some(index),
                                ui.input(|input| {
                                    input.modifiers.shift
                                        || input.modifiers.ctrl
                                        || input.modifiers.command
                                }),
                            );
                        } else if response.secondary_clicked() && !selected_ids.contains(&object.id)
                        {
                            self.editor_select_index(ui.ctx(), Some(index), false);
                        }
                        response.context_menu(|ui| self.editor_object_menu(ui));
                        if ui
                            .add_enabled(
                                index + 1 < slide.objects.len(),
                                egui::Button::new(self.tr("Up", "Вверх")).small(),
                            )
                            .clicked()
                        {
                            if !selected_ids.contains(&object.id) {
                                self.editor_select_index(ui.ctx(), Some(index), false);
                            }
                            self.editor_selected_action(commands::ObjectAction::Forward, ui.ctx());
                        }
                        if ui
                            .add_enabled(
                                index > 0,
                                egui::Button::new(self.tr("Down", "Вниз")).small(),
                            )
                            .clicked()
                        {
                            if !selected_ids.contains(&object.id) {
                                self.editor_select_index(ui.ctx(), Some(index), false);
                            }
                            self.editor_selected_action(commands::ObjectAction::Backward, ui.ctx());
                        }
                    });
                }
            });
    }
    pub(crate) fn duplicate_slide(&mut self, index: usize) {
        let Some(mut slide) = self.selected().and_then(|p| p.slides.get(index)).cloned() else {
            return;
        };
        self.checkpoint();
        slide.id = new_id();
        for object in &mut slide.objects {
            object.id = new_id();
        }
        self.workspace.presentations[self.selected_presentation]
            .slides
            .insert(index + 1, slide);
        self.selected_slide = index + 1;
        self.selected_object = None;
        self.features.playback_selection = None;
    }
    fn editor_inspector(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        let Some(slide) = p.slides.get(self.selected_slide).cloned() else {
            return;
        };
        let selection_count = self.editor_selection(ui.ctx()).len();
        if selection_count > 1 {
            ui.strong(format!(
                "{}: {selection_count}",
                self.tr("Selected objects", "Выбрано объектов")
            ));
            ui.separator();
            ui.label(self.tr("Use Arrange to align and distribute the selection. Shift-click objects to add or remove them.", "В меню «Упорядочить» доступны выравнивание и интервалы. Shift + щелчок добавляет или убирает объект."));
            ui.menu_button(self.tr("Arrange", "Упорядочить"), |ui| {
                self.editor_arrange_menu(ui)
            });
            ui.menu_button(
                self.tr("Edit selection", "Правка выделения"),
                |ui| self.editor_object_menu(ui),
            );
            return;
        }
        let language = self.workspace.language.clone();
        let russian = language == "ru";
        let tr = |english, russian_text| if russian { russian_text } else { english };
        let before = self.workspace.clone();
        let mut changed = false;
        let mut delete = false;
        let selected = self.selected_object;
        let tab_id = egui::Id::new("editor-inspector-tab");
        let mut tab =
            ui.data_mut(|data| data.get_temp::<inspector::Tab>(tab_id).unwrap_or_default());
        let has_text = selected
            .and_then(|index| slide.objects.get(index))
            .is_some_and(|object| matches!(object.content, ObjectContent::Text { .. }));
        if !has_text {
            tab = inspector::Tab::Shape;
        }
        if selected.is_some() {
            let width = (ui.available_width() - 5.0) / 2.0;
            ui.horizontal(|ui| {
                for (value, label, enabled) in [
                    (inspector::Tab::Shape, tr("Shape", "Фигура"), true),
                    (inspector::Tab::Text, tr("Text", "Текст"), has_text),
                ] {
                    if ui
                        .add_enabled(
                            enabled,
                            egui::Button::selectable(tab == value, label)
                                .min_size(egui::vec2(width, 26.0)),
                        )
                        .clicked()
                    {
                        tab = value;
                    }
                }
            });
        } else {
            ui.strong(tr("SLIDE", "СЛАЙД"));
        }
        ui.data_mut(|data| data.insert_temp(tab_id, tab));
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("object_inspector")
            .show(ui, |ui| {
                let Some(s) = self
                    .workspace
                    .presentations
                    .get_mut(self.selected_presentation)
                    .and_then(|p| p.slides.get_mut(self.selected_slide))
                else {
                    return;
                };
                if let Some(index) = selected
                    && let Some(object) = s.objects.get_mut(index)
                {
                    ui.label(tr("Object name", "Имя объекта"));
                    changed |= ui.text_edit_singleline(&mut object.name).changed();
                    match tab {
                        inspector::Tab::Shape => {
                            changed |= inspector::geometry(ui, object, s.width, s.height, russian);
                            ui.separator();
                            changed |= inspector::appearance(ui, object, russian);
                        }
                        inspector::Tab::Text => {
                            if let ObjectContent::Text { text } = &mut object.content {
                                ui.label(tr("Font family", "Шрифт"));
                                changed |= ui.text_edit_singleline(&mut text.font_family).changed();
                                changed |= presenter_render::edit_rich_text_with_language(
                                    ui,
                                    rich_text_editor_id(&p.id, &slide.id, &object.id),
                                    text,
                                    &language,
                                );
                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    for (align, label, en, ru) in [
                                        (
                                            TextAlign::Left,
                                            "≡ ←",
                                            "Align text left",
                                            "Текст по левому краю",
                                        ),
                                        (TextAlign::Center, "≡", "Center text", "Текст по центру"),
                                        (
                                            TextAlign::Right,
                                            "→ ≡",
                                            "Align text right",
                                            "Текст по правому краю",
                                        ),
                                    ] {
                                        changed |= ui
                                            .selectable_value(&mut text.align, align, label)
                                            .on_hover_text(tr(en, ru))
                                            .changed();
                                    }
                                    changed |= ui
                                        .add(
                                            egui::DragValue::new(&mut text.line_height)
                                                .range(0.1..=10.0)
                                                .speed(0.02)
                                                .prefix("↕ "),
                                        )
                                        .on_hover_text(tr("Line spacing", "Межстрочный интервал"))
                                        .changed();
                                });
                            }
                        }
                    }
                    ui.separator();
                    changed |= ui
                        .checkbox(&mut object.visible, tr("Visible", "Видимый"))
                        .changed();
                    delete = ui.button(tr("Delete object", "Удалить объект")).clicked();
                    ui.separator();
                }
                egui::CollapsingHeader::new(tr("Slide properties", "Параметры слайда"))
                    .default_open(selected.is_none())
                    .show(ui, |ui| {
                        ui.label(tr("Name", "Название"));
                        changed |= ui.text_edit_singleline(&mut s.name).changed();
                        ui.label(tr("Group", "Группа"));
                        changed |= ui.text_edit_singleline(&mut s.group).changed();
                        ui.horizontal(|ui| {
                            ui.label(tr("Background", "Фон"));
                            changed |= ui
                                .color_edit_button_srgba_unmultiplied(&mut s.background)
                                .changed();
                        });
                    });
                if delete
                    && let Some(index) = selected
                    && index < s.objects.len()
                {
                    s.objects.remove(index);
                    self.selected_object = None;
                    changed = true;
                }
            });
        if changed {
            self.undo.push(before);
            if self.undo.len() > 80 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.dirty = true;
        }
    }
    fn editor_canvas(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        let Some(slide) = p.slides.get(self.selected_slide).cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&p.name).size(18.0).strong());
            ui.label(format!("/ {}", slide.name));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(self.tr("Take live", "В эфир")).clicked() {
                    self.take(self.selected_slide);
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(self.tr("Insert", "Вставка"), |ui| {
                self.editor_insert_menu(ui)
            });
            ui.menu_button(self.tr("Edit", "Правка"), |ui| {
                self.editor_object_menu(ui)
            });
            ui.add_enabled_ui(self.selected_object.is_some(), |ui| {
                ui.menu_button(self.tr("Arrange", "Упорядочить"), |ui| {
                    self.editor_arrange_menu(ui)
                });
            });
            ui.menu_button(self.tr("View", "Вид"), |ui| {
                let mut state = commands::ViewState::load(ui.ctx());
                if ui.button(self.tr("Fit slide", "Вписать слайд")).clicked() {
                    state.zoom = 1.0;
                    state.pan = egui::Vec2::ZERO;
                    ui.close();
                }
                ui.separator();
                for zoom in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                    if ui
                        .selectable_value(
                            &mut state.zoom,
                            zoom,
                            format!("{}%", (zoom * 100.0) as u32),
                        )
                        .clicked()
                    {
                        ui.close();
                    }
                }
                ui.separator();
                ui.checkbox(&mut state.grid, self.tr("Show grid", "Показать сетку"));
                ui.checkbox(&mut state.snap, self.tr("Snap to grid", "Привязка к сетке"));
                ui.horizontal(|ui| {
                    ui.label(self.tr("Grid spacing", "Шаг сетки"));
                    ui.add(
                        egui::DragValue::new(&mut state.grid_size)
                            .range(1.0..=500.0)
                            .suffix(" px"),
                    );
                });
                state.store(ui.ctx());
            });
            ui.separator();
            if ui.button(self.tr("+ Text", "+ Текст")).clicked() {
                self.editor_insert_text();
            }
            if ui.button(self.tr("Image…", "Изображение…")).clicked() {
                self.editor_insert_image();
            }
        });
        ui.add_space(8.0);
        let Some(slide) = self.slide().cloned() else {
            return;
        };
        let _ = self.editor_selection(ui.ctx());
        let mut view = commands::ViewState::load(ui.ctx());
        // The same renderer and slide coordinate system are used in the editor and output.
        let height = (ui.available_height() - 28.0).max(100.0);
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height),
            Sense::click_and_drag(),
        );
        let document_scale =
            (rect.width() / slide.width).min(rect.height() / slide.height) * view.zoom;
        let page = egui::Rect::from_center_size(
            rect.center() + view.pan,
            Vec2::new(slide.width, slide.height) * document_scale,
        );
        let previous_clip = ui.clip_rect();
        ui.set_clip_rect(previous_clip.intersect(rect));
        ui::checkerboard(ui, page);
        let canvas = self.renderer.paint_slide(
            ui,
            page,
            &slide,
            &RenderOptions {
                show_bounds: false,
                ..Default::default()
            },
        );
        ui.painter().rect_stroke(
            canvas,
            0.0,
            Stroke::new(1.0, Color32::from_gray(95)),
            egui::StrokeKind::Outside,
        );
        let scale = canvas.width() / slide.width;
        if view.grid {
            let painter = ui.painter().with_clip_rect(canvas.intersect(rect));
            let step = view.grid_size * scale;
            if step >= 4.0 {
                for x in 0..=((canvas.width() / step) as usize).min(2048) {
                    let x = canvas.left() + x as f32 * step;
                    painter.line_segment(
                        [egui::pos2(x, canvas.top()), egui::pos2(x, canvas.bottom())],
                        Stroke::new(0.5, Color32::from_white_alpha(40)),
                    );
                }
                for y in 0..=((canvas.height() / step) as usize).min(2048) {
                    let y = canvas.top() + y as f32 * step;
                    painter.line_segment(
                        [egui::pos2(canvas.left(), y), egui::pos2(canvas.right(), y)],
                        Stroke::new(0.5, Color32::from_white_alpha(40)),
                    );
                }
            }
        }
        if response.secondary_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let index = slide
                .objects
                .iter()
                .enumerate()
                .rev()
                .find(|(_, object)| {
                    super::stage_editor::object_contains(object, canvas, scale, pos)
                })
                .map(|(index, _)| index);
            if !index
                .and_then(|index| slide.objects.get(index))
                .is_some_and(|object| view.selected_ids.contains(&object.id))
            {
                self.editor_select_index(ui.ctx(), index, false);
            }
        }
        response.context_menu(|ui| {
            self.editor_object_menu(ui);
            ui.separator();
            ui.menu_button(self.tr("Insert", "Вставка"), |ui| {
                self.editor_insert_menu(ui)
            });
        });
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let index = slide
                .objects
                .iter()
                .enumerate()
                .rev()
                .find(|(_, object)| {
                    super::stage_editor::object_contains(object, canvas, scale, pos)
                })
                .map(|(index, _)| index);
            self.editor_select_index(
                ui.ctx(),
                index,
                ui.input(|input| {
                    input.modifiers.shift || input.modifiers.ctrl || input.modifiers.command
                }),
            );
        }
        view.selected_ids = commands::ViewState::load(ui.ctx()).selected_ids;
        if view.selected_ids.len() > 1 {
            for object in slide
                .objects
                .iter()
                .filter(|object| view.selected_ids.contains(&object.id))
            {
                let corners = inspector::rotated_corners(object.rect, object.rotation)
                    .map(|point| canvas.min + point.to_vec2() * scale);
                ui.painter().add(egui::Shape::closed_line(
                    corners.to_vec(),
                    Stroke::new(1.5, ui::BLUE),
                ));
            }
        }
        let mut resizing = false;
        if view.selected_ids.len() <= 1
            && let Some(index) = self.selected_object
            && let Some(object) = slide.objects.get(index)
        {
            let corners = inspector::rotated_corners(object.rect, object.rotation)
                .map(|point| canvas.min + point.to_vec2() * scale);
            ui.painter().add(egui::Shape::closed_line(
                corners.to_vec(),
                Stroke::new(1.5, ui::BLUE),
            ));
            for (corner, pos) in corners.into_iter().enumerate() {
                let handle = egui::Rect::from_center_size(pos, Vec2::splat(7.0));
                ui.painter().rect_filled(handle, 0.0, Color32::WHITE);
                let handle_response = ui
                    .interact(
                        handle.expand(3.0),
                        response.id.with(("resize", &object.id, corner)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(if corner % 2 == 0 {
                        egui::CursorIcon::ResizeNwSe
                    } else {
                        egui::CursorIcon::ResizeNeSw
                    });
                if handle_response.drag_started() {
                    self.checkpoint();
                }
                if handle_response.dragged() {
                    resizing = true;
                    let rect = inspector::resize_corner(
                        object.rect,
                        object.rotation,
                        corner,
                        handle_response.drag_delta() / scale,
                        ui.input(|input| input.modifiers.shift),
                    );
                    if let Some(edited) = self
                        .workspace
                        .presentations
                        .get_mut(self.selected_presentation)
                        .and_then(|p| p.slides.get_mut(self.selected_slide))
                        .and_then(|slide| slide.objects.get_mut(index))
                    {
                        edited.rect = rect;
                        self.dirty = true;
                    }
                }
            }
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            view.pan += response.drag_delta();
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && !resizing
            && let Some(pos) = response.interact_pointer_pos()
        {
            let index = slide
                .objects
                .iter()
                .enumerate()
                .rev()
                .find(|(_, object)| {
                    super::stage_editor::object_contains(object, canvas, scale, pos)
                })
                .map(|(index, _)| index);
            let toggle = ui.input(|input| {
                input.modifiers.shift || input.modifiers.ctrl || input.modifiers.command
            });
            let already_selected = index
                .and_then(|index| slide.objects.get(index))
                .is_some_and(|object| view.selected_ids.contains(&object.id));
            if toggle || !already_selected {
                self.editor_select_index(ui.ctx(), index, toggle);
            }
            view.selected_ids = commands::ViewState::load(ui.ctx()).selected_ids;
            view.drag_origins = slide
                .objects
                .iter()
                .filter(|object| view.selected_ids.contains(&object.id))
                .map(|object| (object.id.clone(), object.rect))
                .collect();
            if !view.drag_origins.is_empty() {
                self.checkpoint();
            }
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && !resizing
            && !view.drag_origins.is_empty()
        {
            let mut delta = response.total_drag_delta().unwrap_or_default() / scale;
            if view.snap && !ui.input(|input| input.modifiers.alt) {
                let origin = view.drag_origins[0].1;
                let mut target = origin;
                target.x += delta.x;
                target.y += delta.y;
                commands::snap_position(&mut target, view.grid_size);
                delta = egui::vec2(target.x - origin.x, target.y - origin.y);
            }
            let objects = &mut self.workspace.presentations[self.selected_presentation].slides
                [self.selected_slide]
                .objects;
            for (id, origin) in &view.drag_origins {
                if let Some(object) = objects.iter_mut().find(|object| &object.id == id) {
                    object.rect.x = origin.x + delta.x;
                    object.rect.y = origin.y + delta.y;
                }
            }
            self.dirty = true;
        }
        if response.drag_stopped() {
            view.drag_origins.clear();
        }
        let shared = commands::ViewState::load(ui.ctx());
        view.clipboard = shared.clipboard;
        view.selected_ids = shared.selected_ids;
        view.selection_slide = shared.selection_slide;
        view.store(ui.ctx());
        ui.set_clip_rect(previous_clip);
        ui.small(self.tr(
            "Drag to move · Corners resize · Shift keeps proportions · Middle button pans · Alt bypasses snap",
            "Перетаскивание — перемещение · Углы — размер · Shift — пропорции · Средняя кнопка — холст · Alt — без привязки",
        ));
    }
    pub(crate) fn reflow(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        ui.heading(&p.name);
        ui.label(self.tr(
            "Separate slides with a line containing ---",
            "Разделяйте слайды строкой ---",
        ));
        if p.slides.iter().any(|s| {
            s.objects
                .iter()
                .filter(|o| matches!(o.content, ObjectContent::Text { .. }))
                .count()
                > 1
        }) {
            ui.label(self.tr("Multiple text boxes: edit each object separately to retain its position and formatting.","Несколько текстовых блоков: редактируйте их отдельно, сохраняя расположение и оформление."));
            let before = self.workspace.clone();
            let language = self.workspace.language.clone();
            let mut changed = false;
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(p) = self
                    .workspace
                    .presentations
                    .get_mut(self.selected_presentation)
                {
                    for slide in &mut p.slides {
                        ui.strong(&slide.name);
                        for object in &mut slide.objects {
                            if let ObjectContent::Text { text } = &mut object.content {
                                ui.label(&object.name);
                                changed |= presenter_render::edit_rich_text_with_language(
                                    ui,
                                    egui::Id::new((&slide.id, &object.id, "reflow")),
                                    text,
                                    &language,
                                );
                            }
                        }
                        ui.separator();
                    }
                }
            });
            if changed {
                self.undo.push(before);
                if self.undo.len() > 80 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.dirty = true;
            }
            return;
        }
        let selected_id = p.id.clone();
        if self
            .reflow_draft
            .as_ref()
            .is_none_or(|(id, _)| id != &selected_id)
        {
            self.reflow_draft = Some((
                selected_id,
                p.slides
                    .iter()
                    .map(Slide::plain_text)
                    .collect::<Vec<_>>()
                    .join("\n---\n"),
            ));
        }
        if let Some((_, draft)) = &mut self.reflow_draft {
            ui.add(
                egui::TextEdit::multiline(draft)
                    .background_color(egui::Color32::from_rgb(214, 214, 214))
                    .text_color(egui::Color32::from_rgb(81, 81, 81))
                    .desired_width(f32::INFINITY)
                    .desired_rows(16),
            );
        }
        ui.horizontal_wrapped(|ui| {
            let draft = self
                .reflow_draft
                .as_ref()
                .map(|(_, text)| text.as_str())
                .unwrap_or_default();
            ui.label(format!(
                "{}: {} → {}",
                self.tr("Slides", "Слайды"),
                p.slides.len(),
                reflow_chunks(draft).len()
            ));
            if ui
                .button(self.tr("Apply text to slides", "Применить текст к слайдам"))
                .clicked()
            {
                let text = self
                    .reflow_draft
                    .as_ref()
                    .map(|(_, text)| text.clone())
                    .unwrap_or_default();
                self.apply_reflow_text(&text);
            }
            if ui
                .button(self.tr("Reset draft", "Сбросить черновик"))
                .clicked()
            {
                self.reflow_draft = None;
            }
        });
    }
    pub(crate) fn apply_reflow_text(&mut self, text: &str) {
        let Some(presentation) = self.selected().cloned() else {
            return;
        };
        if text
            == presentation
                .slides
                .iter()
                .map(Slide::plain_text)
                .collect::<Vec<_>>()
                .join("\n---\n")
        {
            return;
        }
        let slides = reflow_slides(&presentation, text, self.tr("Slide", "Слайд"));
        self.checkpoint();
        self.workspace.presentations[self.selected_presentation].slides = slides;
        self.selected_slide = self.selected_slide.min(
            self.workspace.presentations[self.selected_presentation]
                .slides
                .len()
                .saturating_sub(1),
        );
        self.selected_object = None;
        self.features.playback_selection = None;
    }
}

/// A separator is its own line, including CRLF pasted from Windows and surrounding spaces.
fn reflow_chunks(text: &str) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut chunks = vec![];
    let mut lines = vec![];
    for line in normalized.split('\n') {
        if line.trim() == "---" {
            chunks.push(lines.join("\n"));
            lines.clear();
        } else {
            lines.push(line);
        }
    }
    chunks.push(lines.join("\n"));
    chunks
}
fn reflow_slides(presentation: &Presentation, text: &str, prefix: &str) -> Vec<Slide> {
    reflow_chunks(text)
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let mut slide = presentation.slides.get(index).cloned().unwrap_or_else(|| {
                let mut slide = presentation
                    .slides
                    .last()
                    .cloned()
                    .unwrap_or_else(|| Slide::text("", "", ""));
                slide.id = new_id();
                slide.name = format!("{prefix} {}", index + 1);
                slide.notes.clear();
                slide.media = None;
                for object in &mut slide.objects {
                    object.id = new_id();
                }
                slide
            });
            if let Some(ObjectContent::Text { text }) =
                slide.objects.iter_mut().find_map(|object| {
                    matches!(object.content, ObjectContent::Text { .. })
                        .then_some(&mut object.content)
                })
            {
                presenter_render::update_rich_text(text, chunk);
            } else if !chunk.is_empty() {
                slide.objects.extend(Slide::text("", chunk, "").objects);
            }
            slide
        })
        .collect()
}

pub(crate) fn select_shape_inspector(context: &egui::Context) {
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new("editor-inspector-tab"), inspector::Tab::Shape)
    });
}

fn rich_text_editor_id(presentation_id: &str, slide_id: &str, object_id: &str) -> egui::Id {
    egui::Id::new(("rich-text-object", presentation_id, slide_id, object_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_and_text_inspectors_fit_minimum_width_without_changing_the_document() {
        for language in ["en", "ru"] {
            for shape in [true, false] {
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
                app.selected_object = Some(0);
                let before = app.workspace.clone();
                if shape {
                    select_shape_inspector(&context);
                }
                let mut output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(250.0, 900.0))),
                        ..Default::default()
                    },
                    |ui| {
                        let right = ui.available_rect_before_wrap().right();
                        app.editor_inspector(ui);
                        assert!(ui.min_rect().right() <= right + 1.0,
                            "{language} inspector (shape={shape}) exceeds minimum width: {:?} > {right}", ui.min_rect());
                    },
                );
                output.textures_delta.clear();
                assert_eq!(
                    serde_json::to_value(&app.workspace).unwrap(),
                    serde_json::to_value(&before).unwrap(),
                    "Opening an inspector must not rewrite imported properties"
                );
            }
        }
    }

    #[test]
    fn duplicate_slide_uses_fresh_ids_and_undo_restores_the_original() {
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
        let source = app.slide().unwrap().clone();
        let index = app.selected_slide;
        app.duplicate_slide(index);
        let duplicate = app.slide().unwrap();
        assert_eq!(app.selected_slide, index + 1);
        assert_ne!(duplicate.id, source.id);
        assert_eq!(duplicate.plain_text(), source.plain_text());
        for (object, copied) in source.objects.iter().zip(&duplicate.objects) {
            assert_ne!(object.id, copied.id);
            assert_eq!(object.content, copied.content);
        }
        assert!(app.features.playback_selection.is_none());
        app.undo();
        assert_eq!(
            serde_json::to_value(&app.workspace).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
    }

    fn edit_frame(
        context: &egui::Context,
        id: egui::Id,
        text: &mut presenter_core::RichText,
        input: egui::RawInput,
    ) {
        let mut output = context.run_ui(input, |ui| {
            presenter_render::edit_rich_text_with_language(ui, id, text, "en");
        });
        output.textures_delta.clear();
    }

    #[test]
    fn rich_text_undo_never_crosses_slides_or_presentations_with_reused_object_ids() {
        let context = egui::Context::default();
        let first_id = rich_text_editor_id("presentation-a", "slide-a", "template-object");
        let mut first = presenter_core::RichText {
            text: "First object".into(),
            ..Default::default()
        };
        edit_frame(&context, first_id, &mut first, egui::RawInput::default());
        presenter_render::update_rich_text(&mut first, "First object edited");
        edit_frame(&context, first_id, &mut first, egui::RawInput::default());
        for (presentation, slide) in [("presentation-b", "slide-a"), ("presentation-a", "slide-b")]
        {
            let id = rich_text_editor_id(presentation, slide, "template-object");
            let mut second = presenter_core::RichText {
                text: "Second object".into(),
                ..Default::default()
            };
            edit_frame(&context, id, &mut second, egui::RawInput::default());
            context.memory_mut(|memory| memory.request_focus(id.with("field")));
            let undo = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                }],
                ..Default::default()
            };
            edit_frame(&context, id, &mut second, undo);
            assert_eq!(
                second.text, "Second object",
                "A reused imported object id must not share another slide's undo history"
            );
        }
    }
}

#[cfg(test)]
mod reflow_tests {
    use super::*;
    #[test]
    fn reflow_accepts_windows_line_endings_and_explicit_empty_slides() {
        assert_eq!(
            reflow_chunks("Verse\r\nline\r\n --- \r\nChorus\r\n---\r\n"),
            ["Verse\nline", "Chorus", ""]
        );
        assert_eq!(reflow_chunks("a---b\nwords"), ["a---b\nwords"]);
    }
    #[test]
    fn reflow_added_slides_keep_canvas_and_text_style_with_fresh_ids() {
        let mut workspace = Workspace::demo();
        let presentation = &mut workspace.presentations[0];
        presentation.slides.truncate(1);
        presentation.slides[0].width = 1280.0;
        presentation.slides[0].height = 720.0;
        if let ObjectContent::Text { text } = &mut presentation.slides[0].objects[0].content {
            text.font_family = "Custom font".into();
            text.bold = true;
        }
        let slides = reflow_slides(presentation, "Первый\r\n---\r\nSecond", "Slide");
        assert_eq!(slides[0].id, presentation.slides[0].id);
        assert_ne!(slides[1].id, slides[0].id);
        assert_eq!((slides[1].width, slides[1].height), (1280.0, 720.0));
        assert_eq!(slides[1].plain_text(), "Second");
        assert_ne!(slides[1].objects[0].id, slides[0].objects[0].id);
        if let ObjectContent::Text { text } = &slides[1].objects[0].content {
            assert_eq!(text.font_family, "Custom font");
            assert!(text.bold);
        } else {
            panic!("Text expected");
        }
    }
}
