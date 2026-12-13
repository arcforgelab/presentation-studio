use super::*;
use chrono::Timelike;

#[derive(Clone, PartialEq)]
struct StageDocument {
    layouts: Vec<StageLayout>,
    assignments: std::collections::BTreeMap<String, String>,
}
#[derive(Clone)]
struct StageDraft {
    document: StageDocument,
    baseline: StageDocument,
    selected: Option<String>,
    object: Option<String>,
    undo: Vec<StageDocument>,
    redo: Vec<StageDocument>,
    error: Option<String>,
    drag_before: Option<StageDocument>,
}
impl StageDraft {
    fn new(workspace: &Workspace, selected: Option<String>) -> Self {
        let selected = selected
            .filter(|id| workspace.stage_layouts.iter().any(|l| &l.id == id))
            .or_else(|| workspace.stage_layouts.first().map(|l| l.id.clone()));
        Self {
            document: StageDocument {
                layouts: workspace.stage_layouts.clone(),
                assignments: workspace.stage_assignments.clone(),
            },
            baseline: StageDocument {
                layouts: workspace.stage_layouts.clone(),
                assignments: workspace.stage_assignments.clone(),
            },
            selected,
            object: None,
            undo: vec![],
            redo: vec![],
            error: None,
            drag_before: None,
        }
    }
    fn record(&mut self, before: StageDocument) {
        if before != self.document {
            self.undo.push(before);
            if self.undo.len() > 80 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.error = None;
        }
    }
    fn undo_once(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.document, previous));
            self.object = None;
        }
    }
    fn redo_once(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.document, next));
            self.object = None;
        }
    }
    fn remove_layout(&mut self, id: &str) {
        self.document.layouts.retain(|l| l.id != id);
        self.document.assignments.retain(|_, layout| layout != id);
        self.selected = self.document.layouts.first().map(|l| l.id.clone());
        self.object = None;
    }
}
fn duplicate_layout(source: &StageLayout, suffix: &str) -> StageLayout {
    let mut layout = source.clone();
    layout.id = new_id();
    layout.slide.id = new_id();
    layout.name = format!("{} {}", layout.name, suffix);
    for object in &mut layout.slide.objects {
        let old = object.id.clone();
        object.id = new_id();
        for binding in &mut layout.bindings {
            if binding.object_id == old {
                binding.object_id = object.id.clone();
            }
        }
    }
    layout
}
impl App {
    pub(crate) fn stage_editor_dialog(&mut self, ctx: &egui::Context) {
        let draft_id = egui::Id::new("stage-editor-draft");
        if !self.show_stage_editor {
            ctx.data_mut(|data| data.remove::<StageDraft>(draft_id));
            return;
        }
        if self.features.profile_pending {
            let mut open = true;
            egui::Window::new(self.tr("Stage Editor", "Сценический редактор"))
                .id(egui::Id::new("stage-editor-window"))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(self.tr(
                            "Waiting for the configuration import…",
                            "Ожидание импорта конфигурации…",
                        ));
                    });
                });
            self.show_stage_editor = open;
            return;
        }
        let mut draft = ctx
            .data_mut(|data| data.get_temp::<StageDraft>(draft_id))
            .unwrap_or_else(|| {
                let args: Vec<_> = std::env::args().collect();
                let requested = args
                    .iter()
                    .position(|arg| arg == "--stage-layout")
                    .and_then(|index| args.get(index + 1))
                    .and_then(|name| {
                        self.workspace
                            .stage_layouts
                            .iter()
                            .find(|layout| &layout.name == name || &layout.id == name)
                    })
                    .map(|layout| layout.id.clone());
                StageDraft::new(
                    &self.workspace,
                    requested.or_else(|| self.features.stage_selection.clone()),
                )
            });
        let current_document = StageDocument {
            layouts: self.workspace.stage_layouts.clone(),
            assignments: self.workspace.stage_assignments.clone(),
        };
        if draft.baseline != current_document && draft.document == draft.baseline {
            draft = StageDraft::new(&self.workspace, draft.selected.clone());
        }
        let before = draft.document.clone();
        let ru = self.workspace.language == "ru";
        let tr = |en: &'static str, ru_text: &'static str| if ru { ru_text } else { en };
        let mut open = true;
        let mut save = false;
        let mut apply = false;
        let mut cancel = false;
        let mut history_action = false;
        let live = self.client.snapshot().state;
        let connected = self.client.snapshot().connected;
        egui::Window::new(tr("Stage Editor", "Сценический редактор"))
            .id(egui::Id::new("stage-editor-window"))
            .open(&mut open).default_size([1080.0, 580.0]).min_size([850.0, 440.0])
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.menu_button(tr("Layout", "Макет"), |ui| {
                        if ui.button(tr("New layout", "Новый макет")).clicked() {
                            let layout = default_stage_layout(tr("New layout", "Новый макет"));
                            draft.selected = Some(layout.id.clone()); draft.object = None; draft.document.layouts.push(layout); ui.close();
                        }
                        if ui.add_enabled(draft.selected.is_some(), egui::Button::new(tr("Duplicate layout", "Дублировать макет"))).clicked()
                            && let Some(source) = draft.document.layouts.iter().find(|l| Some(&l.id) == draft.selected.as_ref()) {
                            let layout = duplicate_layout(source, tr("copy", "копия")); draft.selected = Some(layout.id.clone()); draft.object = None; draft.document.layouts.push(layout); ui.close();
                        }
                        if ui.add_enabled(draft.selected.is_some(), egui::Button::new(tr("Delete layout", "Удалить макет"))).clicked()
                            && let Some(id) = draft.selected.clone() { draft.remove_layout(&id); ui.close(); }
                    });
                    if ui.add_enabled(!draft.undo.is_empty(), egui::Button::new(tr("Undo", "Отменить"))).clicked() { draft.undo_once(); history_action = true; }
                    if ui.add_enabled(!draft.redo.is_empty(), egui::Button::new(tr("Redo", "Повторить"))).clicked() { draft.redo_once(); history_action = true; }
                    ui.separator();
                    if ui.button(tr("Save and close", "Сохранить и закрыть")).clicked() { save = true; }
                    if ui.add_enabled(connected, egui::Button::new(tr("Apply to Stage", "Применить на сцене"))).clicked() { apply = true; }
                    if ui.button(tr("Cancel", "Отмена")).clicked() { cancel = true; }
                });
                if let Some(error) = &draft.error { ui.colored_label(egui::Color32::LIGHT_RED, error); }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Layout", "Макет"));
                    egui::ComboBox::from_id_salt("stage-layout-selector").width(240.0)
                        .selected_text(draft.document.layouts.iter().find(|l| Some(&l.id) == draft.selected.as_ref()).map_or(tr("No layouts", "Нет макетов"), |l| l.name.as_str()))
                        .show_ui(ui, |ui| {
                            for layout in &draft.document.layouts { if ui.selectable_value(&mut draft.selected, Some(layout.id.clone()), &layout.name).changed() { draft.object = None; } }
                        });
                    ui.menu_button(tr("Screen assignments", "Назначения экранов"), |ui| {
                        let outputs: Vec<_> = self.workspace.outputs.iter().filter(|o| o.role == ScreenRole::Stage).collect();
                        if outputs.is_empty() { ui.label(tr("Add a Stage screen in Screens to assign a layout.", "Добавьте сценический экран в настройках экранов.")); }
                        for output in outputs {
                            ui.label(&output.name);
                            let assignment = draft.document.assignments.entry(output.id.clone()).or_default();
                            egui::ComboBox::from_id_salt(("stage-assignment", &output.id))
                                .selected_text(draft.document.layouts.iter().find(|l| l.id == *assignment).map_or(tr("Built-in", "Встроенный"), |l| l.name.as_str()))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(assignment, String::new(), tr("Built-in", "Встроенный"));
                                    for layout in &draft.document.layouts { ui.selectable_value(assignment, layout.id.clone(), &layout.name); }
                                });
                        }
                        draft.document.assignments.retain(|_, id| !id.is_empty());
                    });
                });
                ui.separator();
                let Some(layout) = draft.document.layouts.iter_mut().find(|l| Some(&l.id) == draft.selected.as_ref()) else {
                    ui.label(tr("Choose Layout → New layout to start.", "Выберите «Макет → Новый макет».")); return;
                };
                ui.horizontal(|ui| { ui.label(tr("Name", "Название")); ui.text_edit_singleline(&mut layout.name); });
                ui.columns(2, |columns| {
                    let width = columns[0].available_width();
                    let height = (columns[0].available_height() - 42.0).clamp(180.0, 440.0);
                    let (rect, response) = columns[0].allocate_exact_size(egui::vec2(width, height), egui::Sense::click_and_drag());
                    let now = chrono::Local::now();
                    let clock = StageClock { hour24: now.hour() as u8, minute: now.minute() as u8, second: now.second() as u8 };
                    let canvas = self.renderer.paint_stage(&mut columns[0], rect, layout, &live, clock);
                    let scale = canvas.width() / layout.slide.width;
                    if response.drag_started() { draft.drag_before = Some(before.clone()); }
                    if (response.clicked() || response.drag_started() || response.secondary_clicked()) && let Some(pos) = response.interact_pointer_pos() {
                        draft.object = layout.slide.objects.iter().rev().find(|object| object_contains(object, canvas, scale, pos)).map(|o| o.id.clone());
                    }
                    if let Some(object) = layout.slide.objects.iter_mut().find(|o| Some(&o.id) == draft.object.as_ref()) {
                        let corners = crate::editor::inspector::rotated_corners(object.rect, object.rotation).map(|point| canvas.min + point.to_vec2() * scale);
                        columns[0].painter().add(egui::Shape::closed_line(corners.to_vec(), egui::Stroke::new(1.5, ui::BLUE)));
                        if response.dragged() {
                            let delta = response.drag_delta() / scale;
                            if columns[0].input(|input| input.modifiers.shift) { object.rect.width = (object.rect.width + delta.x).clamp(1.0, 32768.0); object.rect.height = (object.rect.height + delta.y).clamp(1.0, 32768.0); }
                            else { object.rect.x += delta.x; object.rect.y += delta.y; }
                        }
                    }
                    response.context_menu(|ui| stage_object_commands(ui, layout, &mut draft.object, ru));
                    columns[0].small(tr("Drag to move · Shift-drag to resize · Apply sends the draft to Stage.", "Перетаскивание — перемещение · Shift — размер · «Применить» выводит макет."));
                    egui::ScrollArea::vertical().id_salt("stage-inspector").max_height(height + 20.0).show(&mut columns[1], |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.menu_button(tr("Add object", "Добавить объект"), |ui| stage_insert_menu(ui, layout, &mut draft.object, &live, ru));
                            ui.menu_button(tr("Object", "Объект"), |ui| stage_object_commands(ui, layout, &mut draft.object, ru));
                        });
                        ui.separator();
                        ui.strong(tr("Objects", "Объекты"));
                        for object in layout.slide.objects.iter().rev() {
                            if ui.selectable_label(Some(&object.id) == draft.object.as_ref(), &object.name).clicked() { draft.object = Some(object.id.clone()); }
                        }
                        if let Some(object) = layout.slide.objects.iter_mut().find(|o| Some(&o.id) == draft.object.as_ref()) {
                            ui.separator(); ui.label(tr("Object name", "Имя объекта")); ui.text_edit_singleline(&mut object.name);
                            crate::editor::inspector::geometry(ui, object, layout.slide.width, layout.slide.height, ru);
                            ui.separator();
                            stage_binding_editor(ui, object, &mut layout.bindings, &live, ru);
                            ui.separator();
                            crate::editor::inspector::appearance(ui, object, ru);
                            ui.checkbox(&mut object.visible, tr("Visible", "Видимый"));
                            if let ObjectContent::Text { text } = &mut object.content {
                                ui.separator(); ui.label(tr("Font family", "Шрифт")); ui.text_edit_singleline(&mut text.font_family);
                                presenter_render::edit_rich_text_with_language(ui, egui::Id::new(("stage-text", &layout.id, &object.id)), text, if ru { "ru" } else { "en" });
                            }
                        }
                        ui.separator(); ui.strong(tr("Slide", "Слайд"));
                        ui.horizontal(|ui| { ui.label(tr("Background", "Фон")); ui.color_edit_button_srgba_unmultiplied(&mut layout.slide.background); });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(tr("Size", "Размер"));
                            ui.add(egui::DragValue::new(&mut layout.slide.width).range(1.0..=32768.0).prefix("W ").clamp_existing_to_range(false));
                            ui.add(egui::DragValue::new(&mut layout.slide.height).range(1.0..=32768.0).prefix("H ").clamp_existing_to_range(false));
                        });
                    });
                });
            });
        // Undo/redo already manage their own stacks; ordinary draft edits form local checkpoints.
        if !history_action {
            if draft.drag_before.is_some() {
                if !ctx.input(|input| input.pointer.any_down())
                    && let Some(origin) = draft.drag_before.take()
                {
                    draft.record(origin);
                }
            } else {
                draft.record(before);
            }
        }
        if save || apply {
            let result = if draft.baseline != current_document {
                Err(self.tr("Stage configuration changed while this editor was open. Cancel and reopen it to keep the latest configuration.", "Конфигурация сцены изменилась, пока редактор был открыт. Отмените и откройте его заново, чтобы сохранить последнюю конфигурацию.").to_owned())
            } else {
                self.commit_stage_document(&draft.document, apply)
            };
            match result {
                Ok(()) => {
                    draft.error = None;
                    draft.baseline = draft.document.clone();
                    if save {
                        open = false;
                    }
                }
                Err(error) => draft.error = Some(error),
            }
        }

        self.features.stage_selection = draft.selected.clone();
        self.features.stage_object = draft.object.clone();
        self.show_stage_editor = open && !cancel;
        if self.show_stage_editor {
            ctx.data_mut(|data| data.insert_temp(draft_id, draft));
        } else {
            ctx.data_mut(|data| data.remove::<StageDraft>(draft_id));
        }
    }
    fn commit_stage_document(
        &mut self,
        document: &StageDocument,
        apply: bool,
    ) -> Result<(), String> {
        validate_stage_layouts(&document.layouts, &document.assignments)?;
        if let Some(error) = &self.storage_error {
            return Err(error.clone());
        }
        let mut candidate = self.workspace.clone();
        candidate.stage_layouts = document.layouts.clone();
        candidate.stage_assignments = document.assignments.clone();
        candidate.validate()?;
        self.store
            .as_ref()
            .ok_or_else(|| {
                self.tr("Storage unavailable", "Хранилище недоступно")
                    .to_owned()
            })?
            .save_workspace(&candidate)
            .map_err(|error| error.to_string())?;
        // Commit and publish only after the atomic local save succeeded.
        if self.workspace.stage_layouts != candidate.stage_layouts
            || self.workspace.stage_assignments != candidate.stage_assignments
        {
            self.checkpoint();
        }
        self.workspace = candidate;
        self.dirty = false;
        self.last_save = Instant::now();
        self.status = self
            .tr("Workspace saved", "Рабочее пространство сохранено")
            .into();
        self.client.workspace(&self.workspace);
        if apply {
            self.client.command(Command::SetStageLayouts {
                layouts: document.layouts.clone(),
                assignments: document.assignments.clone(),
            });
        }
        Ok(())
    }
}

fn stage_insert_menu(
    ui: &mut egui::Ui,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    live: &LiveState,
    ru: bool,
) {
    let tr = |en, ru_text| if ru { ru_text } else { en };
    if ui.button(tr("Static text", "Статический текст")).clicked() {
        let object = Slide::text("", tr("New text", "Новый текст"), "")
            .objects
            .remove(0);
        *selected = Some(object.id.clone());
        layout.slide.objects.push(object);
        ui.close();
    }
    ui.menu_button(
        tr("Dynamic content", "Динамический контент"),
        |ui| {
            for (label, source) in binding_choices(live, ru) {
                if ui.button(&label).clicked() {
                    let mut object = Slide::text("", "", "").objects.remove(0);
                    object.name = label;
                    object.rect.y = 60.0;
                    layout.bindings.push(StageBinding {
                        object_id: object.id.clone(),
                        source,
                    });
                    *selected = Some(object.id.clone());
                    layout.slide.objects.push(object);
                    ui.close();
                }
            }
        },
    );
    ui.menu_button(tr("Shape", "Фигура"), |ui| {
        for (shape, name) in [
            (ShapeKind::Rectangle, tr("Rectangle", "Прямоугольник")),
            (ShapeKind::Ellipse, tr("Ellipse", "Эллипс")),
            (ShapeKind::Line, tr("Line", "Линия")),
        ] {
            if ui.button(name).clicked() {
                let mut object = Slide::text("", "", "").objects.remove(0);
                object.name = name.into();
                object.rect = presenter_core::Rect {
                    x: 100.0,
                    y: 100.0,
                    width: 500.0,
                    height: 250.0,
                };
                object.content = ObjectContent::Shape {
                    shape,
                    fill: [40, 40, 40, 255],
                    stroke: [255; 4],
                    stroke_width: if shape == ShapeKind::Line { 4.0 } else { 0.0 },
                };
                *selected = Some(object.id.clone());
                layout.slide.objects.push(object);
                ui.close();
            }
        }
    });
}
fn stage_object_commands(
    ui: &mut egui::Ui,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    ru: bool,
) {
    let tr = |en, ru_text| if ru { ru_text } else { en };
    let Some(index) = layout
        .slide
        .objects
        .iter()
        .position(|object| Some(&object.id) == selected.as_ref())
    else {
        ui.label(tr("Select an object", "Выберите объект"));
        return;
    };
    if ui.button(tr("Duplicate", "Дублировать")).clicked() {
        let old_id = layout.slide.objects[index].id.clone();
        let mut object = layout.slide.objects[index].clone();
        object.id = new_id();
        object.rect.x += 20.0;
        object.rect.y += 20.0;
        if let Some(binding) = layout
            .bindings
            .iter()
            .find(|binding| binding.object_id == old_id)
            .cloned()
        {
            layout.bindings.push(StageBinding {
                object_id: object.id.clone(),
                source: binding.source,
            });
        }
        *selected = Some(object.id.clone());
        layout.slide.objects.insert(index + 1, object);
        ui.close();
    }
    ui.menu_button(tr("Order", "Порядок"), |ui| {
        for (front, name) in [
            (true, tr("Bring to front", "На передний план")),
            (false, tr("Send to back", "На задний план")),
        ] {
            if ui.button(name).clicked() {
                let object = layout.slide.objects.remove(index);
                if front {
                    layout.slide.objects.push(object);
                } else {
                    layout.slide.objects.insert(0, object);
                }
                ui.close();
            }
        }
    });
    if ui.button(tr("Delete object", "Удалить объект")).clicked() {
        let object = layout.slide.objects.remove(index);
        layout
            .bindings
            .retain(|binding| binding.object_id != object.id);
        *selected = None;
        ui.close();
    }
}
fn stage_binding_editor(
    ui: &mut egui::Ui,
    object: &mut SlideObject,
    bindings: &mut Vec<StageBinding>,
    live: &LiveState,
    ru: bool,
) {
    let tr = |en, ru_text| if ru { ru_text } else { en };
    let source = bindings
        .iter()
        .find(|binding| binding.object_id == object.id)
        .map(|binding| binding.source.clone());
    let mut replacement = source.clone();
    let choices = binding_choices(live, ru);
    let label = source
        .as_ref()
        .map(|source| stage_source_label(source, ru))
        .unwrap_or(tr("Static content", "Статический контент"));
    ui.label(tr("Content source", "Источник контента"));
    egui::ComboBox::from_id_salt(("stage-source", &object.id))
        .width(ui.available_width())
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.selectable_value(
                &mut replacement,
                None,
                tr("Static content", "Статический контент"),
            );
            for (label, value) in choices {
                let compatible = if matches!(value, StageSource::SlideImage { .. }) {
                    object.rotation == 0.0
                } else {
                    matches!(object.content, ObjectContent::Text { .. })
                };
                if ui
                    .add_enabled(
                        compatible,
                        egui::Button::selectable(
                            source
                                .as_ref()
                                .is_some_and(|source| same_source_kind(source, &value)),
                            label,
                        ),
                    )
                    .clicked()
                {
                    replacement = Some(value);
                    ui.close();
                }
            }
        });
    match &mut replacement {
        Some(StageSource::SlideText {
            next,
            source,
            transform,
        }) => {
            ui.checkbox(next, tr("Next slide", "Следующий слайд"));
            egui::ComboBox::from_id_salt(("stage-text-source", &object.id))
                .selected_text(match source {
                    StageTextSource::Text => tr("All text", "Весь текст"),
                    StageTextSource::Notes => tr("Slide notes", "Заметки слайда"),
                    StageTextSource::NamedObject { .. } => tr("Named object", "Именованный объект"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        source,
                        StageTextSource::Text,
                        tr("All text", "Весь текст"),
                    );
                    ui.selectable_value(
                        source,
                        StageTextSource::Notes,
                        tr("Slide notes", "Заметки слайда"),
                    );
                    if ui
                        .selectable_label(
                            matches!(source, StageTextSource::NamedObject { .. }),
                            tr("Named object", "Именованный объект"),
                        )
                        .clicked()
                        && !matches!(source, StageTextSource::NamedObject { .. })
                    {
                        *source = StageTextSource::NamedObject {
                            name: "Text".into(),
                        };
                    }
                });
            if let StageTextSource::NamedObject { name } = source {
                ui.label(tr("Source object name", "Имя исходного объекта"));
                ui.text_edit_singleline(name);
            }
            egui::ComboBox::from_id_salt(("stage-text-transform", &object.id))
                .selected_text(match transform {
                    StageTextTransform::None => tr("Keep line breaks", "Сохранять переносы"),
                    StageTextTransform::RemoveLineReturns => {
                        tr("Remove line breaks", "Убрать переносы")
                    }
                    StageTextTransform::OneWordPerLine => {
                        tr("One word per line", "Одно слово на строке")
                    }
                    StageTextTransform::OneCharacterPerLine => {
                        tr("One character per line", "Один символ на строке")
                    }
                })
                .show_ui(ui, |ui| {
                    for (value, label) in [
                        (
                            StageTextTransform::None,
                            tr("Keep line breaks", "Сохранять переносы"),
                        ),
                        (
                            StageTextTransform::RemoveLineReturns,
                            tr("Remove line breaks", "Убрать переносы"),
                        ),
                        (
                            StageTextTransform::OneWordPerLine,
                            tr("One word per line", "Одно слово на строке"),
                        ),
                        (
                            StageTextTransform::OneCharacterPerLine,
                            tr("One character per line", "Один символ на строке"),
                        ),
                    ] {
                        ui.selectable_value(transform, value, label);
                    }
                });
        }
        Some(StageSource::Clock { format }) => {
            egui::ComboBox::from_id_salt(("stage-clock-format", &object.id))
                .selected_text(clock_format_label(*format))
                .show_ui(ui, |ui| {
                    for value in [
                        StageClockFormat::HoursMinutesSeconds24,
                        StageClockFormat::HoursMinutes24,
                        StageClockFormat::HoursMinutesSeconds12,
                        StageClockFormat::HoursMinutes12,
                    ] {
                        ui.selectable_value(format, value, clock_format_label(value));
                    }
                });
        }
        Some(StageSource::Timer { timer_id, format }) => {
            egui::ComboBox::from_id_salt(("stage-timer", &object.id))
                .selected_text(
                    live.timers
                        .iter()
                        .find(|t| &t.id == timer_id)
                        .map_or(timer_id.as_str(), |t| t.name.as_str()),
                )
                .show_ui(ui, |ui| {
                    for timer in &live.timers {
                        ui.selectable_value(timer_id, timer.id.clone(), &timer.name);
                    }
                });
            ui.label(tr("Timer identifier", "Идентификатор таймера"));
            ui.text_edit_singleline(timer_id);
            egui::ComboBox::from_id_salt(("stage-timer-format", &object.id))
                .selected_text(timer_format_label(*format))
                .show_ui(ui, |ui| {
                    for value in [
                        StageTimerFormat::MinutesSeconds,
                        StageTimerFormat::HoursMinutesSeconds,
                        StageTimerFormat::Seconds,
                    ] {
                        ui.selectable_value(format, value, timer_format_label(value));
                    }
                });
        }
        Some(
            StageSource::SlideImage { next }
            | StageSource::GroupName { next }
            | StageSource::SlideLabel { next },
        ) => {
            ui.checkbox(next, tr("Next slide", "Следующий слайд"));
        }
        _ => {}
    }
    if replacement != source {
        bindings.retain(|binding| binding.object_id != object.id);
        if let Some(source) = replacement {
            bindings.push(StageBinding {
                object_id: object.id.clone(),
                source,
            });
        }
    }
}
fn clock_format_label(format: StageClockFormat) -> &'static str {
    match format {
        StageClockFormat::HoursMinutesSeconds24 => "23:59:59",
        StageClockFormat::HoursMinutes24 => "23:59",
        StageClockFormat::HoursMinutesSeconds12 => "11:59:59 PM",
        StageClockFormat::HoursMinutes12 => "11:59 PM",
    }
}
fn timer_format_label(format: StageTimerFormat) -> &'static str {
    match format {
        StageTimerFormat::MinutesSeconds => "MM:SS",
        StageTimerFormat::HoursMinutesSeconds => "HH:MM:SS",
        StageTimerFormat::Seconds => "SS",
    }
}
fn stage_source_label(source: &StageSource, ru: bool) -> &'static str {
    let tr = |en, ru_text| if ru { ru_text } else { en };
    match source {
        StageSource::SlideText { .. } => tr("Slide text", "Текст слайда"),
        StageSource::SlideImage { .. } => tr("Slide image", "Изображение слайда"),
        StageSource::Clock { .. } => tr("Clock", "Часы"),
        StageSource::Timer { .. } => tr("Timer", "Таймер"),
        StageSource::StageMessage => tr("Stage message", "Сообщение сцене"),
        StageSource::Presentation => tr("Presentation name", "Название презентации"),
        StageSource::GroupName { .. } => tr("Group name", "Название группы"),
        StageSource::SlideLabel { .. } => tr("Slide label", "Название слайда"),
    }
}
fn same_source_kind(a: &StageSource, b: &StageSource) -> bool {
    match (a, b) {
        (
            StageSource::SlideText {
                next: a,
                source: sa,
                ..
            },
            StageSource::SlideText {
                next: b,
                source: sb,
                ..
            },
        ) => a == b && sa == sb,
        (StageSource::SlideImage { next: a }, StageSource::SlideImage { next: b })
        | (StageSource::GroupName { next: a }, StageSource::GroupName { next: b })
        | (StageSource::SlideLabel { next: a }, StageSource::SlideLabel { next: b }) => a == b,
        (StageSource::Timer { timer_id: a, .. }, StageSource::Timer { timer_id: b, .. }) => a == b,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

pub(crate) fn object_contains(
    object: &SlideObject,
    canvas: egui::Rect,
    scale: f32,
    pos: egui::Pos2,
) -> bool {
    if !object.visible {
        return false;
    }
    let center = canvas.min
        + egui::vec2(
            object.rect.x + object.rect.width * 0.5,
            object.rect.y + object.rect.height * 0.5,
        ) * scale;
    let delta = egui::emath::Rot2::from_angle(-object.rotation.to_radians()) * (pos - center);
    delta.x.abs() <= object.rect.width * scale * 0.5
        && delta.y.abs() <= object.rect.height * scale * 0.5
}

fn binding_choices(live: &LiveState, ru: bool) -> Vec<(String, StageSource)> {
    let tr = |en: &str, ru_text: &str| {
        if ru {
            ru_text.to_owned()
        } else {
            en.to_owned()
        }
    };
    let mut result = vec![
        (
            tr("Current slide text", "Текст текущего слайда"),
            StageSource::SlideText {
                next: false,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            },
        ),
        (
            tr("Next slide text", "Текст следующего слайда"),
            StageSource::SlideText {
                next: true,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            },
        ),
        (
            tr("Current notes", "Заметки текущего слайда"),
            StageSource::SlideText {
                next: false,
                source: StageTextSource::Notes,
                transform: StageTextTransform::None,
            },
        ),
        (
            tr("Next notes", "Заметки следующего слайда"),
            StageSource::SlideText {
                next: true,
                source: StageTextSource::Notes,
                transform: StageTextTransform::None,
            },
        ),
        (
            tr("Clock", "Часы"),
            StageSource::Clock {
                format: StageClockFormat::HoursMinutesSeconds24,
            },
        ),
        (
            tr("Stage message", "Сообщение сцене"),
            StageSource::StageMessage,
        ),
        (
            tr("Presentation name", "Название презентации"),
            StageSource::Presentation,
        ),
        (
            tr("Current group", "Текущая группа"),
            StageSource::GroupName { next: false },
        ),
        (
            tr("Next group", "Следующая группа"),
            StageSource::GroupName { next: true },
        ),
        (
            tr("Current slide image", "Изображение текущего слайда"),
            StageSource::SlideImage { next: false },
        ),
        (
            tr("Next slide image", "Изображение следующего слайда"),
            StageSource::SlideImage { next: true },
        ),
    ];
    for (next, en, ru_text) in [
        (false, "Current slide label", "Название текущего слайда"),
        (true, "Next slide label", "Название следующего слайда"),
    ] {
        result.push((tr(en, ru_text), StageSource::SlideLabel { next }));
    }
    if live.timers.is_empty() {
        result.push((
            tr("Timer", "Таймер"),
            StageSource::Timer {
                timer_id: "timer".into(),
                format: StageTimerFormat::MinutesSeconds,
            },
        ));
    }
    for timer in &live.timers {
        result.push((
            format!("{}: {}", tr("Timer", "Таймер"), timer.name),
            StageSource::Timer {
                timer_id: timer.id.clone(),
                format: StageTimerFormat::MinutesSeconds,
            },
        ));
    }
    result
}

fn default_stage_layout(name: &str) -> StageLayout {
    let mut slide = Slide::text(name, "Current slide", "");
    slide.background = [0, 0, 0, 255];
    let mut next = slide.objects[0].clone();
    next.id = new_id();
    next.name = "Next slide".into();
    next.rect.x = 1000.0;
    slide.objects[0].name = "Current slide".into();
    slide.objects[0].rect = presenter_core::Rect {
        x: 40.0,
        y: 80.0,
        width: 880.0,
        height: 760.0,
    };
    next.rect = presenter_core::Rect {
        x: 1000.0,
        y: 80.0,
        width: 880.0,
        height: 760.0,
    };
    let bindings = vec![
        StageBinding {
            object_id: slide.objects[0].id.clone(),
            source: StageSource::SlideText {
                next: false,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            },
        },
        StageBinding {
            object_id: next.id.clone(),
            source: StageSource::SlideText {
                next: true,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            },
        },
    ];
    slide.objects.push(next);
    StageLayout {
        id: new_id(),
        name: name.into(),
        slide,
        bindings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_template_binds_independent_current_and_next() {
        let layout = default_stage_layout("Stage");
        layout.validate().unwrap();
        let current = Slide::text("one", "Текущий", "");
        let next = Slide::text("two", "Next", "");
        let state = LiveState {
            current: Some(current),
            next: Some(next),
            ..Default::default()
        };
        let resolved = resolve_stage(&layout, &state, StageClock::default());
        assert!(resolved.slide.plain_text().contains("Текущий"));
        assert!(resolved.slide.plain_text().contains("Next"));
        assert_eq!(layout.slide.plain_text(), "Current slide\nCurrent slide");
    }
    #[test]
    fn rotated_hit_testing_uses_visible_object_geometry() {
        let mut object = Slide::text("", "", "").objects.remove(0);
        object.rect = presenter_core::Rect {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
        };
        object.rotation = 90.0;
        let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 200.0));
        assert!(object_contains(
            &object,
            canvas,
            1.0,
            egui::pos2(50.0, 50.0)
        ));
        assert!(!object_contains(
            &object,
            canvas,
            1.0,
            egui::pos2(95.0, 10.0)
        ));
        object.visible = false;
        assert!(!object_contains(
            &object,
            canvas,
            1.0,
            egui::pos2(50.0, 10.0)
        ));
    }
}

#[cfg(test)]
mod workflow_tests {
    use super::*;
    fn open_app(context: &egui::Context, directory: &std::path::Path) -> App {
        let mut app = App::open(context, directory.to_owned(), 0, true, None, false, false);
        app.workspace.stage_layouts = vec![default_stage_layout("Original")];
        app.show_stage_editor = true;
        app
    }
    fn frame(context: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 720.0),
                )),
                events,
                ..Default::default()
            },
            |_ui| app.stage_editor_dialog(context),
        );
        output.textures_delta.clear();
        output
    }
    fn text_center(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::Pos2 {
        fn find(shape: &egui::epaint::Shape, text: &str) -> Option<egui::Pos2> {
            match shape {
                egui::epaint::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                egui::epaint::Shape::Vec(shapes) => {
                    shapes.iter().find_map(|shape| find(shape, text))
                }
                _ => None,
            }
        }
        shapes
            .iter()
            .find_map(|shape| find(&shape.shape, text))
            .unwrap_or_else(|| panic!("Button {text} was not drawn"))
    }
    fn click(context: &egui::Context, app: &mut App, pos: egui::Pos2) {
        for pressed in [true, false] {
            let _ = frame(
                context,
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }
    #[test]
    fn cancelling_stage_draft_preserves_workspace_and_undo_history_in_both_languages() {
        for language in ["en", "ru"] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = open_app(&context, directory.path());
            app.workspace.language = language.into();
            let original = serde_json::to_value(&app.workspace).unwrap();
            let mut draft = StageDraft::new(&app.workspace, None);
            draft.document.layouts[0].name = "Unsaved".into();
            context.data_mut(|data| data.insert_temp(egui::Id::new("stage-editor-draft"), draft));
            for _ in 0..2 {
                let _ = frame(&context, &mut app, vec![]);
            }
            let output = frame(&context, &mut app, vec![]);
            assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
            let pos = text_center(
                &output.shapes,
                if language == "ru" {
                    "Отмена"
                } else {
                    "Cancel"
                },
            );
            click(&context, &mut app, pos);
            assert!(!app.show_stage_editor);
            assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
            assert!(app.undo.is_empty());
        }
    }
    #[test]
    fn saving_stage_draft_commits_once_and_global_undo_restores_original() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = open_app(&context, directory.path());
        app.workspace.language = "en".into();
        let original = serde_json::to_value(&app.workspace).unwrap();
        let mut draft = StageDraft::new(&app.workspace, None);
        draft.document.layouts[0].name = "Saved layout".into();
        context.data_mut(|data| data.insert_temp(egui::Id::new("stage-editor-draft"), draft));
        for _ in 0..2 {
            let _ = frame(&context, &mut app, vec![]);
        }
        let output = frame(&context, &mut app, vec![]);
        let pos = text_center(&output.shapes, "Save and close");
        click(&context, &mut app, pos);
        assert_eq!(app.workspace.stage_layouts[0].name, "Saved layout");
        assert_eq!(app.undo.len(), 1);
        assert!(!app.show_stage_editor);
        app.undo();
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
    }
    #[test]
    fn draft_history_duplicate_and_delete_keep_bindings_and_assignments_valid() {
        let mut workspace = Workspace::demo();
        let layout = default_stage_layout("Source");
        workspace.stage_layouts = vec![layout.clone()];
        workspace
            .stage_assignments
            .insert("stage".into(), layout.id.clone());
        let mut draft = StageDraft::new(&workspace, None);
        let original = draft.document.clone();
        let duplicate = duplicate_layout(&layout, "copy");
        duplicate.validate().unwrap();
        assert_ne!(duplicate.id, layout.id);
        assert_ne!(duplicate.slide.id, layout.slide.id);
        for (before, after) in layout.slide.objects.iter().zip(&duplicate.slide.objects) {
            assert_ne!(before.id, after.id);
        }
        draft.document.layouts.push(duplicate);
        draft.record(original.clone());
        draft.undo_once();
        assert!(draft.document == original);
        draft.redo_once();
        assert_eq!(draft.document.layouts.len(), 2);
        let before_remove = draft.document.clone();
        draft.remove_layout(&layout.id);
        draft.record(before_remove);
        assert!(draft.document.assignments.is_empty());
        validate_stage_layouts(&draft.document.layouts, &draft.document.assignments).unwrap();
        draft.undo_once();
        assert_eq!(draft.document.assignments["stage"], layout.id);
    }
    #[test]
    fn pending_configuration_does_not_capture_an_empty_stage_draft_and_pristine_drafts_rebase() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = open_app(&context, directory.path());
        app.features.profile_pending = true;
        let _ = frame(&context, &mut app, vec![]);
        assert!(
            context
                .data_mut(|data| data.get_temp::<StageDraft>(egui::Id::new("stage-editor-draft")))
                .is_none()
        );
        app.workspace.stage_layouts = vec![default_stage_layout("Imported layout")];
        app.features.profile_pending = false;
        let _ = frame(&context, &mut app, vec![]);
        let draft = context
            .data_mut(|data| data.get_temp::<StageDraft>(egui::Id::new("stage-editor-draft")))
            .unwrap();
        assert_eq!(draft.document.layouts[0].name, "Imported layout");
        app.workspace.stage_layouts[0].name = "Updated import".into();
        let _ = frame(&context, &mut app, vec![]);
        let draft = context
            .data_mut(|data| data.get_temp::<StageDraft>(egui::Id::new("stage-editor-draft")))
            .unwrap();
        assert_eq!(draft.document.layouts[0].name, "Updated import");
    }
    #[test]
    fn modified_stage_draft_cannot_overwrite_a_concurrent_configuration_change() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = open_app(&context, directory.path());
        app.workspace.language = "en".into();
        let mut draft = StageDraft::new(&app.workspace, None);
        draft.document.layouts[0].name = "Unsaved edit".into();
        context.data_mut(|data| data.insert_temp(egui::Id::new("stage-editor-draft"), draft));
        app.workspace.stage_layouts[0].name = "Changed elsewhere".into();
        for _ in 0..2 {
            let _ = frame(&context, &mut app, vec![]);
        }
        let output = frame(&context, &mut app, vec![]);
        let position = text_center(&output.shapes, "Save and close");
        click(&context, &mut app, position);
        assert_eq!(app.workspace.stage_layouts[0].name, "Changed elsewhere");
        assert!(app.show_stage_editor);
        assert!(app.undo.is_empty());
        let draft = context
            .data_mut(|data| data.get_temp::<StageDraft>(egui::Id::new("stage-editor-draft")))
            .unwrap();
        assert!(draft.error.unwrap().contains("configuration changed"));
    }
    #[test]
    fn stage_source_menu_covers_every_supported_kind_and_distinguishes_current_next() {
        let choices = binding_choices(&LiveState::default(), false);
        for required in [
            StageSource::SlideText {
                next: false,
                source: StageTextSource::Text,
                transform: StageTextTransform::None,
            },
            StageSource::SlideImage { next: true },
            StageSource::Clock {
                format: StageClockFormat::HoursMinutesSeconds24,
            },
            StageSource::Timer {
                timer_id: "timer".into(),
                format: StageTimerFormat::MinutesSeconds,
            },
            StageSource::StageMessage,
            StageSource::Presentation,
            StageSource::GroupName { next: true },
            StageSource::SlideLabel { next: false },
        ] {
            assert!(
                choices
                    .iter()
                    .any(|(_, source)| same_source_kind(source, &required)),
                "Missing {required:?}"
            );
        }
        assert!(!same_source_kind(
            &StageSource::SlideImage { next: false },
            &StageSource::SlideImage { next: true }
        ));
    }
}

#[cfg(test)]
mod persistence_tests {
    use super::*;
    #[test]
    fn failed_stage_save_retains_workspace_history_dirty_flag_and_live_snapshot() {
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
        let original = serde_json::to_value(&app.workspace).unwrap();
        let live = app.client.snapshot().state;
        let document = StageDocument {
            layouts: vec![default_stage_layout("New layout")],
            assignments: std::collections::BTreeMap::new(),
        };
        app.storage_error = Some("Simulated unavailable store".into());
        assert!(app.commit_stage_document(&document, true).is_err());
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
        assert!(app.undo.is_empty());
        assert!(!app.dirty);
        assert_eq!(app.client.snapshot().state.revision, live.revision);
        app.storage_error = None;
        let database =
            rusqlite::Connection::open(directory.path().join("library.sqlite3")).unwrap();
        database.execute_batch("CREATE TRIGGER reject_stage_save BEFORE INSERT ON workspace BEGIN SELECT RAISE(ABORT, 'Simulated write failure'); END;").unwrap();
        assert!(app.commit_stage_document(&document, true).is_err());
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
        assert!(app.undo.is_empty());
        assert!(!app.dirty);
        database
            .execute_batch("DROP TRIGGER reject_stage_save;")
            .unwrap();
        app.store = None;
        assert!(app.commit_stage_document(&document, true).is_err());
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
        assert!(app.undo.is_empty());
    }
}
