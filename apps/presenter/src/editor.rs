use super::*;
use egui::{Color32, Sense, Stroke, Vec2};
#[path = "editor_builds.rs"]
mod builds;
#[path = "editor_commands.rs"]
pub(crate) mod commands;
#[path = "editor_desktop.rs"]
pub(crate) mod desktop;
#[path = "editor_inspector.rs"]
pub(crate) mod inspector;
#[path = "editor_shapes.rs"]
pub(crate) mod shapes;
impl App {
    pub(crate) fn editor(&mut self, ui: &mut egui::Ui) {
        if self.selected().is_none() {
            ui.label(self.tr("Select a presentation", "Выберите презентацию"));
            return;
        }
        if !shapes::active(ui.ctx()) {
            self.editor_keyboard(ui.ctx());
        }
        let desktop = self.ui_state.desktop_layout;
        egui::Panel::left("editor_navigator")
            .default_size(if desktop { 158. } else { 175. })
            .min_size(140.0)
            .max_size(300.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(if desktop { 34 } else { 47 }))
                    .inner_margin(if desktop { 0 } else { 6 }),
            )
            .show(ui, |ui| {
                if desktop {
                    self.desktop_navigator(ui)
                } else {
                    self.editor_navigator(ui)
                }
            });
        egui::Panel::right("editor_inspector")
            .default_size(if desktop { 286. } else { 290. })
            .min_size(250.0)
            .max_size(450.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(if desktop { 34 } else { 47 }))
                    .inner_margin(if desktop { 2 } else { 8 }),
            )
            .show(ui, |ui| {
                if desktop {
                    self.desktop_inspector(ui)
                } else {
                    self.editor_inspector(ui)
                }
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(if desktop {
                        Color32::from_rgb(100, 115, 128)
                    } else {
                        Color32::from_gray(35)
                    })
                    .inner_margin(if desktop { 0 } else { 8 }),
            )
            .show(ui, |ui| {
                if !desktop {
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
                }
                self.editor_canvas(ui);
            });
    }
    fn editor_navigator(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.strong(match p.category.as_str() {
                "Mask" => self.tr("Masks", "Маски"),
                "Props" => self.tr("Overlays", "Оверлеи"),
                "Theme" => self.tr("Themes", "Темы"),
                _ => self.tr("SLIDES", "СЛАЙДЫ"),
            });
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
                    if self.ui_state.desktop_layout {
                        ui::checkerboard(ui, thumb);
                    } else {
                        ui.painter().rect_filled(thumb, 0.0, Color32::BLACK);
                    }
                    if self.ui_state.desktop_layout && index == self.selected_slide {
                        ui.painter().rect_stroke(
                            thumb,
                            0.,
                            Stroke::new(2., Color32::YELLOW),
                            egui::StrokeKind::Outside,
                        );
                    }
                    ui::paint_media_thumbnail(
                        &mut self.renderer,
                        &mut self.posters,
                        ui,
                        thumb,
                        slide,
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
        slide.behavior.hot_key = None;
        for object in &mut slide.objects {
            object.renew_id();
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
        let before = self.edit_step(self.workspace.clone());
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
            if p.category == "Mask" {
                ui.add_sized(
                    [ui.available_width(), 24.],
                    egui::Button::new(tr("Mask", "Маска"))
                        .fill(Color32::from_rgb(57, 111, 164))
                        .corner_radius(0.),
                );
            } else {
                ui.strong(tr("SLIDE", "СЛАЙД"));
            }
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
                        if p.category == "Mask" {
                            let before = [s.width, s.height];
                            egui::ComboBox::from_label(tr("Size", "Размер"))
                                .selected_text(format!("{} × {}", s.width, s.height))
                                .show_ui(ui, |ui| {
                                    for (w, h) in [
                                        (1280., 720.),
                                        (1920., 1080.),
                                        (3840., 2160.),
                                        (1024., 768.),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                (s.width, s.height) == (w, h),
                                                format!("{w} × {h}"),
                                            )
                                            .clicked()
                                        {
                                            s.width = w;
                                            s.height = h;
                                        }
                                    }
                                });
                            changed |= before != [s.width, s.height];
                            return;
                        }
                        ui.menu_button(tr("Slide labels", "Ярлыки слайдов"), |ui| {
                            for swatch in &self.workspace.settings.labels {
                                if ui
                                    .selectable_label(s.name == swatch.name, &swatch.name)
                                    .clicked()
                                {
                                    s.name = swatch.name.clone();
                                    changed = true;
                                    ui.close();
                                }
                            }
                        });
                        ui.label(tr("Group", "Группа"));
                        changed |= ui.text_edit_singleline(&mut s.group).changed();
                        ui.menu_button(
                            tr("Choose group…", "Выбрать группу…"),
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(350.)
                                    .show(ui, |ui| {
                                        for swatch in &self.workspace.settings.groups {
                                            if ui
                                                .selectable_label(
                                                    s.group == swatch.name,
                                                    &swatch.name,
                                                )
                                                .clicked()
                                            {
                                                s.group = swatch.name.clone();
                                                changed = true;
                                                ui.close();
                                            }
                                        }
                                    });
                            },
                        );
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
            self.record_step(before);
        }
    }
    fn editor_canvas(&mut self, ui: &mut egui::Ui) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        let Some(slide) = p.slides.get(self.selected_slide).cloned() else {
            return;
        };
        let desktop = self.ui_state.desktop_layout;
        let backdrop = ui.max_rect();
        if desktop {
            self.desktop_tools(ui, backdrop);
        } else {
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
        }
        ui.add_space(if desktop { 68. } else { 8. });
        let Some(slide) = self.slide().cloned() else {
            return;
        };
        let _ = self.editor_selection(ui.ctx());
        let mut view = commands::ViewState::load(ui.ctx());
        // The same renderer and slide coordinate system are used in the editor and output.
        let height = (ui.available_height() - if desktop { 76. } else { 28. }).max(48.);
        let (region, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height),
            Sense::click_and_drag(),
        );
        let rect = if desktop {
            region.shrink2(Vec2::new(18., 0.))
        } else {
            region
        };
        let fit = (((rect.width() - if desktop { 100. } else { 0. }).max(10.) / slide.width)
            .min((rect.height() - if desktop { 36. } else { 0. }).max(10.) / slide.height))
        .max(0.001);
        ui.data_mut(|d| d.insert_temp(egui::Id::new("editor-fit-scale"), fit));
        let document_scale = fit * view.zoom;
        let page = egui::Rect::from_center_size(
            rect.center() + view.pan,
            Vec2::new(slide.width, slide.height) * document_scale,
        );
        let previous_clip = ui.clip_rect();
        ui.set_clip_rect(previous_clip.intersect(rect));
        if !desktop || view.transparent {
            ui::checkerboard(ui, page);
        } else {
            ui.painter().rect_filled(page, 0., Color32::from_gray(33));
        }
        if let Some(asset) = slide.media.as_ref().filter(|a| !a.presentation.foreground) {
            self.posters.paint(ui, page, asset, 0.);
        }
        if view.inline.as_ref().is_some_and(|id| {
            self.selected_object
                .and_then(|i| slide.objects.get(i))
                .is_none_or(|o| o.id != *id || !o.visible || o.appearance.locked)
        }) {
            view.inline = None;
            view.inline_focus = false;
        }
        let mut display = slide.clone();
        if desktop {
            for obj in &mut display.objects {
                if let ObjectContent::Text { text } = &mut obj.content {
                    if view.inline.as_ref() == Some(&obj.id) {
                        text.text.clear();
                        text.spans.clear();
                    } else if text.text.is_empty() {
                        text.text = self.tr("Text", "Текст").to_owned();
                        text.color = [174, 174, 174, 200];
                    }
                }
            }
        }
        let canvas = self.renderer.paint_slide(
            ui,
            page,
            &display,
            &RenderOptions {
                show_bounds: false,
                ..Default::default()
            },
        );
        if let Some(asset) = slide.media.as_ref().filter(|a| a.presentation.foreground) {
            self.posters.paint(ui, page, asset, 0.);
        }
        ui.painter().rect_stroke(
            canvas,
            0.0,
            Stroke::new(1.0, Color32::from_gray(95)),
            egui::StrokeKind::Outside,
        );
        let scale = canvas.width() / slide.width;
        if !scale.is_finite() || scale <= 0. {
            ui.set_clip_rect(previous_clip);
            return;
        }
        if desktop
            && view.theme_guides
            && let Some(obj) = slide
                .objects
                .iter()
                .find(|o| o.visible && matches!(o.content, ObjectContent::Text { .. }))
        {
            let area = egui::Rect::from_min_size(
                page.min + egui::vec2(obj.rect.x, obj.rect.y) * scale,
                egui::vec2(obj.rect.width, obj.rect.height) * scale,
            );
            if matches!(p.category.as_str(), "Theme" | "CCLI") {
                ui.painter().rect_stroke(
                    area,
                    0.,
                    Stroke::new(1., Color32::from_rgb(102, 97, 43)),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if desktop && self.paint_inline_text(ui, &slide, canvas, scale, &mut view) {
            ui.set_clip_rect(previous_clip);
            view.store(ui.ctx());
            self.editor_footer(ui, backdrop, page, scale);
            return;
        }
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
        let pen = shapes::canvas(
            ui,
            &slide,
            canvas,
            &response,
            false,
            self.workspace.language == "ru",
        );
        if !matches!(pen, shapes::Pen::Inactive) {
            view.drag_origins.clear();
            view.store(ui.ctx());
            if let shapes::Pen::Finished(object) = pen {
                self.editor_insert_object(*object);
                self.editor_select_index(ui.ctx(), self.selected_object, false);
                select_shape_inspector(ui.ctx());
            }
            ui.set_clip_rect(previous_clip);
            if desktop {
                self.editor_footer(ui, backdrop, page, scale);
            }
            return;
        }
        let hits = |pos| canvas_hits(&slide, canvas, scale, pos);
        if response.secondary_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let under_pointer = hits(pos);
            if !under_pointer
                .iter()
                .any(|&i| view.selected_ids.contains(&slide.objects[i].id))
            {
                self.editor_select_index(ui.ctx(), under_pointer.first().copied(), false);
            }
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.editor_select_index(
                ui.ctx(),
                hits(pos).first().copied(),
                ui.input(|input| {
                    input.modifiers.shift || input.modifiers.ctrl || input.modifiers.command
                }),
            );
        }
        if desktop
            && response.double_clicked()
            && let Some(index) = self.selected_object
        {
            self.begin_inline_text(ui.ctx(), index);
            view = commands::ViewState::load(ui.ctx());
        }
        view.selected_ids = commands::ViewState::load(ui.ctx()).selected_ids;
        if view.selected_ids.len() > 1 {
            for object in slide
                .objects
                .iter()
                .filter(|object| object.visible && view.selected_ids.contains(&object.id))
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
            && object.visible
        {
            let corners = inspector::rotated_corners(object.rect, object.rotation)
                .map(|point| canvas.min + point.to_vec2() * scale);
            ui.painter().add(egui::Shape::closed_line(
                corners.to_vec(),
                Stroke::new(1.5, ui::BLUE),
            ));
            let edges = (0..4).map(|i| corners[i].lerp(corners[(i + 1) % 4], 0.5));
            let handles = if object.appearance.locked {
                0
            } else if desktop {
                8
            } else {
                4
            };
            for (corner, pos) in corners.into_iter().chain(edges).take(handles).enumerate() {
                let handle = egui::Rect::from_center_size(pos, Vec2::splat(7.0));
                ui.painter().rect_filled(handle, 0.0, Color32::WHITE);
                let handle_response = ui
                    .interact(
                        handle.expand(3.0),
                        response.id.with(("resize", &object.id, corner)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(if ui.input(|i| inspector::rotate_modifier(i.modifiers)) {
                        egui::CursorIcon::Crosshair
                    } else if corner == 4 || corner == 6 {
                        egui::CursorIcon::ResizeVertical
                    } else if corner == 5 || corner == 7 {
                        egui::CursorIcon::ResizeHorizontal
                    } else if corner % 2 == 0 {
                        egui::CursorIcon::ResizeNwSe
                    } else {
                        egui::CursorIcon::ResizeNeSw
                    });
                if handle_response.drag_started_by(egui::PointerButton::Primary) {
                    let drag =
                        inspector::HandleDrag::new(object, corner, ui.input(|i| i.modifiers), true);
                    ui.data_mut(|d| d.insert_temp(handle_response.id, drag));
                    self.checkpoint();
                }
                if handle_response.dragged_by(egui::PointerButton::Primary)
                    && let Some(drag) =
                        ui.data(|d| d.get_temp::<inspector::HandleDrag>(handle_response.id))
                {
                    resizing = true;
                    let delta = handle_response.total_drag_delta().unwrap_or_default() / scale;
                    if let Some(edited) = self
                        .workspace
                        .presentations
                        .get_mut(self.selected_presentation)
                        .and_then(|p| p.slides.get_mut(self.selected_slide))
                        .and_then(|slide| slide.objects.get_mut(index))
                    {
                        drag.apply(edited, delta, ui.input(|i| i.modifiers.shift));
                        self.dirty = true;
                    }
                }
                if handle_response.drag_stopped() {
                    ui.data_mut(|d| d.remove::<inspector::HandleDrag>(handle_response.id));
                }
            }
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            view.pan += response.drag_delta();
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && !resizing
            && let Some(pos) = ui.input(|i| i.pointer.press_origin())
        {
            // A drag is recognised after the pointer may already have left a thin object.
            let under_pointer = hits(pos);
            let copy = ui.input(|i| inspector::copy_modifier(i.modifiers));
            let additive =
                !copy && ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
            let selected_hit = under_pointer
                .iter()
                .copied()
                .find(|&i| view.selected_ids.contains(&slide.objects[i].id));
            let index = selected_hit.or_else(|| under_pointer.first().copied());
            if selected_hit.is_none() {
                self.editor_select_index(ui.ctx(), index, additive);
                view.selected_ids = commands::ViewState::load(ui.ctx()).selected_ids;
            }
            view.drag_origins.clear();
            if let Some(index) = index
                && !slide.objects[index].appearance.locked
            {
                self.checkpoint();
                let target = &mut self.workspace.presentations[self.selected_presentation].slides
                    [self.selected_slide];
                if copy {
                    let mut copies = slide
                        .objects
                        .iter()
                        .filter(|o| {
                            o.visible && !o.appearance.locked && view.selected_ids.contains(&o.id)
                        })
                        .cloned()
                        .collect::<Vec<_>>();
                    view.selected_ids.clear();
                    for object in &mut copies {
                        object.renew_id();
                        view.selected_ids.push(object.id.clone());
                    }
                    target.objects.extend(copies);
                    self.selected_object = target.objects.len().checked_sub(1);
                }
                view.drag_origins = target
                    .objects
                    .iter()
                    .filter(|object| {
                        object.visible
                            && !object.appearance.locked
                            && view.selected_ids.contains(&object.id)
                    })
                    .map(|object| (object.id.clone(), object.rect))
                    .collect();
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
            if desktop && view.guides && !ui.input(|i| i.modifiers.alt) {
                let r = view.drag_origins[0].1;
                let x = r.x + r.width * 0.5 + delta.x - slide.width * 0.5;
                let y = r.y + r.height * 0.5 + delta.y - slide.height * 0.5;
                if x.abs() * scale < 4. {
                    delta.x -= x;
                    ui.painter().line_segment(
                        [canvas.center_top(), canvas.center_bottom()],
                        Stroke::new(1., ui::BLUE),
                    );
                }
                if y.abs() * scale < 4. {
                    delta.y -= y;
                    ui.painter().line_segment(
                        [canvas.left_center(), canvas.right_center()],
                        Stroke::new(1., ui::BLUE),
                    );
                }
            }
            let objects = &mut self.workspace.presentations[self.selected_presentation].slides
                [self.selected_slide]
                .objects;
            for (id, origin) in &view.drag_origins {
                if let Some(object) = objects
                    .iter_mut()
                    .find(|object| !object.appearance.locked && &object.id == id)
                {
                    object.rect.x = origin.x + delta.x;
                    object.rect.y = origin.y + delta.y;
                }
            }
            self.dirty = true;
        }
        if response.drag_stopped() {
            view.drag_origins.clear();
        }
        // Publish canvas changes before running commands. A menu command may start
        // inline editing or paste objects and must own the final state for this frame.
        view.store(ui.ctx());
        if desktop {
            let popup =
                egui::Popup::context_menu(&response).frame(ui::toolbar::menu::menu_frame_for(true));
            let id = popup.get_id();
            popup.show(|ui| {
                let indices = egui::Popup::position_of_id(ui.ctx(), id)
                    .map(hits)
                    .unwrap_or_default();
                self.desktop_object_menu_at(ui, &indices);
            });
        } else {
            response.context_menu(|ui| {
                self.editor_object_menu(ui);
                ui.separator();
                ui.menu_button(self.tr("Insert", "Вставка"), |ui| {
                    self.editor_insert_menu(ui)
                });
            });
        }
        ui.set_clip_rect(previous_clip);
        if desktop {
            self.editor_footer(ui, backdrop, page, scale);
            return;
        }
        ui.small(self.tr(
            "Drag to move · Corners resize · Shift keeps proportions · Middle button pans · Alt bypasses snap",
            "Перетаскивание — перемещение · Углы — размер · Shift — пропорции · Средняя кнопка — холст · Alt — без привязки",
        ));
    }
    pub(crate) fn reflow(&mut self, ui: &mut egui::Ui) {
        if self.ui_state.desktop_layout {
            self.reflow_workspace(ui);
            return;
        }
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
            let before = self.edit_step(self.workspace.clone());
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
                self.record_step(before);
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
                    object.renew_id();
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
    desktop::activate_tab(context, false);
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new("editor-inspector-tab"), inspector::Tab::Shape)
    });
}

fn canvas_hits(slide: &Slide, canvas: egui::Rect, scale: f32, pos: egui::Pos2) -> Vec<usize> {
    slide
        .objects
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, object)| super::stage_editor::object_contains(object, canvas, scale, pos))
        .map(|(index, _)| index)
        .collect()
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
mod canvas_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, pos2};

    fn fixture(ctx: &egui::Context, directory: &std::path::Path) -> App {
        let mut app = App::open(ctx, directory.to_owned(), 0, true, None, false, false);
        app.mode = Mode::Edit;
        app.ui_state.desktop_layout = true;
        app.workspace.language = "en".into();
        app.workspace.presentations[app.selected_presentation].slides[app.selected_slide] =
            App::empty_slide("Test", 1920., 1080., 0);
        app
    }

    fn frame(
        ctx: &egui::Context,
        app: &mut App,
        events: Vec<Event>,
        modifiers: Modifiers,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(1200., 900.),
                )),
                events: std::iter::once(Event::ModifiersChanged(modifiers))
                    .chain(events)
                    .collect(),
                ..Default::default()
            },
            |ui| {
                app.editor_keyboard(ctx);
                app.editor_canvas(ui);
            },
        );
        output.textures_delta.clear();
        output
    }

    fn gesture(
        ctx: &egui::Context,
        app: &mut App,
        button: PointerButton,
        from: Pos2,
        to: Pos2,
        modifiers: Modifiers,
    ) {
        for (pos, pressed) in [(from, true), (to, false)] {
            frame(ctx, app, vec![Event::PointerMoved(pos)], modifiers);
            frame(
                ctx,
                app,
                vec![Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                }],
                modifiers,
            );
        }
    }

    fn menu_position(ctx: &egui::Context, app: &mut App, label: &str) -> Pos2 {
        frame(ctx, app, vec![], Modifiers::NONE);
        frame(ctx, app, vec![], Modifiers::NONE)
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().trim() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing menu item {label}"))
    }

    #[test]
    fn context_edit_text_keeps_focus_and_writes_to_the_clicked_object() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx, directory.path());
        let p = pos2(600., 446.);
        gesture(
            &ctx,
            &mut app,
            PointerButton::Secondary,
            p,
            p,
            Modifiers::NONE,
        );
        let edit = menu_position(&ctx, &mut app, "Edit Text");
        gesture(
            &ctx,
            &mut app,
            PointerButton::Primary,
            edit,
            edit,
            Modifiers::NONE,
        );
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
        frame(
            &ctx,
            &mut app,
            vec![Event::Text("Текст".into())],
            Modifiers::NONE,
        );
        assert_eq!(app.slide().unwrap().plain_text(), "Текст");
        assert_eq!(app.undo.len(), 1);
    }

    #[test]
    fn t_inserts_an_empty_focused_object_and_subsequent_t_is_text() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx, directory.path());
        let key = || {
            vec![
                Event::Key {
                    key: egui::Key::T,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                Event::Text("t".into()),
            ]
        };
        frame(&ctx, &mut app, key(), Modifiers::NONE);
        assert_eq!(app.selected_object, Some(1));
        assert_eq!(app.selected_text().unwrap().text, "");
        frame(&ctx, &mut app, key(), Modifiers::NONE);
        assert_eq!(app.slide().unwrap().objects.len(), 2);
        assert_eq!(app.selected_text().unwrap().text, "t");
    }

    #[test]
    fn overlap_menu_selects_the_lower_object_and_drag_uses_the_press_origin() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx, directory.path());
        let slide =
            &mut app.workspace.presentations[app.selected_presentation].slides[app.selected_slide];
        let lower = &mut slide.objects[0];
        lower.name = "Lower".into();
        lower.rect = presenter_core::Rect {
            x: 880.,
            y: 500.,
            width: 160.,
            height: 80.,
        };
        let mut upper = lower.clone();
        upper.renew_id();
        upper.name = "Upper".into();
        slide.objects.push(upper);
        let original = slide.clone();
        let p = pos2(600., 446.);
        gesture(
            &ctx,
            &mut app,
            PointerButton::Secondary,
            p,
            p,
            Modifiers::NONE,
        );
        assert_eq!(app.selected_object, Some(1));
        let choose = menu_position(&ctx, &mut app, "Select Element");
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(choose)],
            Modifiers::NONE,
        );
        let lower = menu_position(&ctx, &mut app, "Lower");
        gesture(
            &ctx,
            &mut app,
            PointerButton::Primary,
            lower,
            lower,
            Modifiers::NONE,
        );
        assert_eq!(app.selected_object, Some(0));
        assert!(app.undo.is_empty());
        gesture(
            &ctx,
            &mut app,
            PointerButton::Primary,
            p,
            p + Vec2::new(170., 0.),
            Modifiers::NONE,
        );
        let moved = app.slide().unwrap();
        assert!(moved.objects[0].rect.x > original.objects[0].rect.x);
        assert_eq!(moved.objects[1], original.objects[1]);
        assert_eq!(app.undo.len(), 1);
        app.undo();
        assert_eq!(app.slide().unwrap(), &original);
    }

    #[test]
    fn modified_drag_copies_in_place_then_moves_only_the_copy_in_one_step() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let mut app = fixture(&ctx, directory.path());
        let original = app.slide().unwrap().clone();
        let point = pos2(600., 446.);
        frame(&ctx, &mut app, vec![], Modifiers::NONE);
        let copy = if cfg!(target_os = "macos") {
            Modifiers::ALT
        } else {
            Modifiers::CTRL
        };
        gesture(
            &ctx,
            &mut app,
            PointerButton::Primary,
            point,
            point + Vec2::new(100., 42.),
            copy,
        );
        let after = app.slide().unwrap();
        assert_eq!(after.objects.len(), 2);
        assert_eq!(after.objects[0], original.objects[0]);
        assert_ne!(after.objects[1].id, after.objects[0].id);
        assert!(after.objects[1].rect.x > after.objects[0].rect.x + 100.);
        assert!(after.objects[1].rect.y > after.objects[0].rect.y + 42.);
        assert_eq!(app.undo.len(), 1);
        app.undo();
        assert_eq!(app.slide().unwrap(), &original);
    }

    #[test]
    fn shift_drag_from_empty_space_does_not_move_the_selection() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = fixture(&ctx, directory.path());
        app.editor_select_index(&ctx, Some(0), false);
        let original = app.slide().unwrap().clone();
        gesture(
            &ctx,
            &mut app,
            PointerButton::Primary,
            pos2(200., 115.),
            pos2(600., 446.),
            Modifiers::SHIFT,
        );
        assert_eq!(app.slide().unwrap(), &original);
        assert_eq!(app.selected_object, Some(0));
        assert!(app.undo.is_empty());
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
