#[path = "desktop_stage.rs"]
pub(crate) mod desktop;
use super::*;
use chrono::Timelike;

#[derive(Clone, PartialEq)]
struct StageDocument {
    layouts: Vec<StageLayout>,
    assignments: std::collections::BTreeMap<String, String>,
}
#[derive(Clone)]
struct StageSnapshot {
    document: StageDocument,
    selected: Option<String>,
    object: Option<String>,
}

#[derive(Clone)]
struct StageDrag {
    id: String,
    original: presenter_core::Rect,
    origin: egui::Pos2,
    handle: Option<crate::editor::inspector::HandleDrag>,
    shift_resize: bool,
}

#[derive(Clone)]
struct StageDraft {
    document: StageDocument,
    baseline: StageDocument,
    selected: Option<String>,
    object: Option<String>,
    undo: Vec<StageSnapshot>,
    redo: Vec<StageSnapshot>,
    error: Option<String>,
    drag_before: Option<StageSnapshot>,
    drag: Option<StageDrag>,
    save_requested: bool,
    clipboard: Option<StageClipboard>,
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
            drag: None,
            save_requested: false,
            clipboard: None,
        }
    }
    fn snapshot(&self) -> StageSnapshot {
        StageSnapshot {
            document: self.document.clone(),
            selected: self.selected.clone(),
            object: self.object.clone(),
        }
    }
    fn restore(&mut self, snapshot: StageSnapshot) -> StageSnapshot {
        self.error = None;
        self.drag_before = None;
        self.drag = None;
        StageSnapshot {
            document: std::mem::replace(&mut self.document, snapshot.document),
            selected: std::mem::replace(&mut self.selected, snapshot.selected),
            object: std::mem::replace(&mut self.object, snapshot.object),
        }
    }
    fn finish_edit(&mut self, ctx: &egui::Context, before: StageSnapshot) {
        // Group all pointer updates, including numeric inspector drags, in one undo step.
        if ctx.input(|i| i.pointer.primary_down()) {
            if self.drag_before.is_none() && self.document != before.document {
                self.drag_before = Some(before);
            }
        } else {
            self.drag = None;
            let start = self.drag_before.take().unwrap_or(before);
            self.record(start);
        }
    }
    fn record(&mut self, before: StageSnapshot) {
        if before.document != self.document {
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
            let current = self.restore(previous);
            self.redo.push(current);
        }
    }
    fn redo_once(&mut self) {
        if let Some(next) = self.redo.pop() {
            let current = self.restore(next);
            self.undo.push(current);
        }
    }
    fn remove_layout(&mut self, id: &str) {
        let Some(index) = self.document.layouts.iter().position(|l| l.id == id) else {
            return;
        };
        self.document.layouts.remove(index);
        self.document.assignments.retain(|_, layout| layout != id);
        if self.selected.as_deref() == Some(id) {
            self.selected = self
                .document
                .layouts
                .get(index)
                .or_else(|| self.document.layouts.last())
                .map(|l| l.id.clone());
            self.object = None;
        }
    }
}
fn duplicate_layout(source: &StageLayout, suffix: &str) -> StageLayout {
    let mut layout = source.clone();
    layout.id = new_id();
    layout.slide.id = new_id();
    layout.name = format!("{} {}", layout.name, suffix);
    for object in &mut layout.slide.objects {
        let old = object.id.clone();
        object.renew_id();
        for binding in &mut layout.bindings {
            if binding.object_id == old {
                binding.object_id = object.id.clone();
            }
        }
    }
    layout
}
impl App {
    pub(crate) fn stage_menu_action_enabled(
        &self,
        ctx: &egui::Context,
        action: ui::toolbar::menu::Action,
    ) -> Option<bool> {
        use ui::toolbar::menu::Action::*;
        if !self.show_stage_editor
            || !matches!(
                action,
                Save | Undo
                    | Redo
                    | Cut
                    | Copy
                    | Paste
                    | Duplicate
                    | Delete
                    | Deselect
                    | CopyStyle
                    | PasteStyle
                    | MatchStyle
                    | SelectAll
            )
        {
            return None;
        }
        let key =
            egui::util::id_type_map::RawKey::new::<StageDraft>(egui::Id::new("stage-editor-draft"));
        Some(ctx.data(|d| {
            let Some(draft) = d
                .get_temp_raw(key)
                .and_then(|v| v.downcast_ref::<StageDraft>())
            else {
                return false;
            };
            if self.features.profile_pending || draft.drag.is_some() {
                return false;
            }
            match action {
                Save => self.storage_error.is_none() && self.store.is_some(),
                Undo => !draft.undo.is_empty(),
                Redo => !draft.redo.is_empty(),
                Duplicate | Copy | Deselect => draft.object.is_some(),
                Cut | Delete => draft
                    .document
                    .layouts
                    .iter()
                    .find(|l| Some(&l.id) == draft.selected.as_ref())
                    .is_some_and(|l| {
                        l.slide
                            .objects
                            .iter()
                            .any(|o| Some(&o.id) == draft.object.as_ref() && !o.appearance.locked)
                    }),
                Paste => draft.clipboard.is_some() && draft.selected.is_some(),
                // These commands target the slide editor's selection and style clipboard.
                _ => false,
            }
        }))
    }

    pub(crate) fn stage_editor_action(
        &self,
        ctx: &egui::Context,
        action: ui::toolbar::menu::Action,
    ) {
        use ui::toolbar::menu::Action;
        let key = egui::Id::new("stage-editor-draft");
        let Some(mut draft) = ctx.data(|d| d.get_temp::<StageDraft>(key)) else {
            return;
        };
        match action {
            Action::Save => draft.save_requested = true,
            Action::Undo => draft.undo_once(),
            Action::Redo => draft.redo_once(),
            Action::Deselect => draft.object = None,
            Action::Duplicate | Action::Delete | Action::Cut | Action::Copy | Action::Paste => {
                let before = draft.snapshot();
                if let Some(layout) = draft
                    .document
                    .layouts
                    .iter_mut()
                    .find(|l| Some(&l.id) == draft.selected.as_ref())
                {
                    if action == Action::Paste
                        && let Some(clip) = &draft.clipboard
                    {
                        clip.insert(layout, &mut draft.object, layout.slide.objects.len());
                    } else if let Some(index) = layout
                        .slide
                        .objects
                        .iter()
                        .position(|o| Some(&o.id) == draft.object.as_ref())
                    {
                        if matches!(action, Action::Copy | Action::Cut) {
                            draft.clipboard = Some(StageClipboard::from_layout(layout, index));
                        }
                        if action == Action::Duplicate {
                            duplicate_object(layout, &mut draft.object, index);
                        } else if matches!(action, Action::Delete | Action::Cut) {
                            delete_object(layout, &mut draft.object, index);
                        }
                    }
                }
                draft.record(before);
            }
            _ => return,
        }
        ctx.data_mut(|d| d.insert_temp(key, draft));
    }

    pub(crate) fn stage_nudge(&self, ctx: &egui::Context) -> bool {
        use egui::{Key, Modifiers, vec2};
        let delta = ctx.input_mut(|input| {
            if input.modifiers != Modifiers::NONE && input.modifiers != Modifiers::SHIFT {
                return None;
            }
            let step = if input.modifiers.shift { 10. } else { 1. };
            [
                (Key::ArrowLeft, vec2(-step, 0.)),
                (Key::ArrowRight, vec2(step, 0.)),
                (Key::ArrowUp, vec2(0., -step)),
                (Key::ArrowDown, vec2(0., step)),
            ]
            .into_iter()
            .find_map(|(key, delta)| input.consume_key(input.modifiers, key).then_some(delta))
        });
        let Some(delta) = delta else {
            return false;
        };
        let key = egui::Id::new("stage-editor-draft");
        let Some(mut draft) = ctx.data(|d| d.get_temp::<StageDraft>(key)) else {
            return false;
        };
        let before = draft.snapshot();
        if draft.drag.is_none()
            && let Some(layout) = draft
                .document
                .layouts
                .iter_mut()
                .find(|l| Some(&l.id) == draft.selected.as_ref())
            && let Some(object) = layout
                .slide
                .objects
                .iter_mut()
                .find(|o| Some(&o.id) == draft.object.as_ref())
            && !object.appearance.locked
            && object.visible
        {
            object.rect.x += delta.x;
            object.rect.y += delta.y;
            draft.record(before);
            ctx.data_mut(|d| d.insert_temp(key, draft));
        }
        true
    }

    pub(crate) fn stage_editor_dialog(&mut self, ctx: &egui::Context) {
        let draft_id = egui::Id::new("stage-editor-draft");
        if !self.show_stage_editor {
            ctx.data_mut(|data| data.remove::<StageDraft>(draft_id));
            return;
        }
        if self.features.profile_pending {
            let mut open = true;
            egui::Window::new(self.tr("Stage Editor", "Редактор сцены"))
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
        let before = draft.snapshot();
        let ru = self.workspace.language == "ru";
        let tr = |en: &'static str, ru_text: &'static str| if ru { ru_text } else { en };
        let mut open = true;
        let mut save = std::mem::take(&mut draft.save_requested);
        let mut apply = false;
        let mut cancel = false;
        let mut history_action = false;
        let mut connection = self.client.snapshot();
        screen_inputs(&mut connection, &self.workspace);
        let connected = connection.connected;
        let mut live = connection.state.clone();
        if !connected {
            live.video_position = None;
            live.audio_position = None;
            live.audio_remaining_seconds = None;
            live.capture_status = tr("Disconnected", "Нет связи").into();
        }
        egui::Window::new(tr("Stage Editor", "Редактор сцены"))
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
                    egui::ComboBox::from_id_salt("stage-layout-selector").width(240.0).truncate()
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
                    stage_canvas(&mut columns[0], &mut self.renderer, layout, &mut draft.object,
                        &mut draft.drag, StageCanvas { response, region: rect.shrink(8.), live: &live, clock, ru, desktop: false, screens: Some(StageScreens {workspace: &self.workspace, connection: &connection, planes: &mut self.stage_preview_planes}) });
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
                        stage_object_inspector(ui, layout, draft.object.as_deref(), &live, ru);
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
            draft.finish_edit(ctx, before);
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

/// Feed Stage objects from the actual operator snapshot, never the example
/// slides used by the layout editor. The two media planes have a single
/// transport per channel, regardless of how many screen objects are visible.
pub(crate) struct StageScreens<'a> {
    pub workspace: &'a Workspace,
    pub connection: &'a client::Connection,
    pub planes: &'a mut [media_surface::LiveSurface; 2],
}

impl StageScreens<'_> {
    pub(crate) fn paint(
        &mut self,
        renderer: &mut Renderer,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        layout: &StageLayout,
        live: &LiveState,
        clock: StageClock,
    ) {
        renderer.paint_stage_with_screens(ui, rect, layout, live, clock, |renderer, ui, id| {
            let actual = &self.connection.state;
            if !self.connection.connected {
                return;
            }
            let Some(output) = stage_preview_output(&actual.outputs, id) else {
                return;
            };
            let mut state = actual.clone();
            self.workspace.compose_look(&mut state, output);
            if let Some(color) = output.calibration.background {
                state.screen_color = color;
            } else if output.calibration.alpha != AlphaMode::None {
                state.layers.insert(Layer::ScreenColor, false);
            }
            for (layer, visible) in &output.layers {
                if !visible {
                    state.layers.insert(*layer, false);
                }
            }
            let [w, h] = output.logical_size();
            let canvas = presenter_render::fit_rect(ui.max_rect(), w as f32, h as f32);
            ui.set_clip_rect(ui.clip_rect().intersect(canvas));
            App::paint_output_preview(renderer, self.planes, ui, canvas, self.connection, &state);
            if state.test.matches(output) && (state.test.shown || state.test.identify) {
                renderer.test_card(ui, canvas, &state.test, output, ui.input(|i| i.time as f32));
            }
        });
    }
}

fn screen_inputs(connection: &mut client::Connection, workspace: &Workspace) {
    // Disconnected editing may still bind to a configured logical screen.
    // Drawing always requires a verified runtime connection.
    if !connection.connected {
        connection.state.outputs.clone_from(&workspace.outputs);
        for output in &mut connection.state.outputs {
            output.enabled = false;
        }
    }
}

struct StageCanvas<'a> {
    response: egui::Response,
    region: egui::Rect,
    live: &'a LiveState,
    clock: StageClock,
    ru: bool,
    desktop: bool,
    screens: Option<StageScreens<'a>>,
}

fn stage_handles(object: &SlideObject, canvas: egui::Rect, scale: f32) -> [egui::Pos2; 8] {
    let corners = crate::editor::inspector::rotated_corners(object.rect, object.rotation)
        .map(|p| canvas.min + p.to_vec2() * scale);
    std::array::from_fn(|i| {
        if i < 4 {
            corners[i]
        } else {
            let i = i - 4;
            corners[i].lerp(corners[(i + 1) % 4], 0.5)
        }
    })
}

// The default message placeholder covers the next slide. When no message is
// visible, select the underlying slide just like the preview shows.
fn stage_visible(
    layout: &StageLayout,
    object: &SlideObject,
    live: &LiveState,
    selected: bool,
) -> bool {
    object.visible
        && (selected
            || !live.stage_message.is_empty()
            || !layout.bindings.iter().any(|binding| {
                binding.object_id == object.id
                    && matches!(binding.source, StageSource::StageMessage)
            }))
}

fn stage_canvas(
    ui: &mut egui::Ui,
    renderer: &mut Renderer,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    drag: &mut Option<StageDrag>,
    view: StageCanvas<'_>,
) -> egui::Rect {
    let StageCanvas {
        response,
        region,
        live,
        clock,
        ru,
        desktop,
        screens,
    } = view;
    let canvas = presenter_render::fit_rect(region, layout.slide.width, layout.slide.height);
    let scale = canvas.width() / layout.slide.width;
    if !canvas.is_positive() || !canvas.is_finite() || !scale.is_finite() || scale <= 0. {
        return egui::Rect::NOTHING;
    }
    let drawing = crate::editor::shapes::active(ui.ctx());
    if !drawing {
        use crate::editor::inspector::{HandleDrag, copy_modifier, rotate_modifier};
        let modifiers = ui.input(|i| i.modifiers);
        let selected_object = layout
            .slide
            .objects
            .iter()
            .find(|o| o.visible && Some(&o.id) == selected.as_ref());
        let handles = selected_object
            .filter(|o| !o.appearance.locked)
            .map(|o| stage_handles(o, canvas, scale));
        let rotatable = !layout.bindings.iter().any(|b| {
            Some(&b.object_id) == selected.as_ref()
                && matches!(
                    b.source,
                    StageSource::SlideImage { .. } | StageSource::ScreenPreview { .. }
                )
        });
        let handle_at = |pos: egui::Pos2| {
            handles.as_ref().and_then(|handles| {
                handles
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.distance(pos) <= 6.5)
                    .min_by(|(_, a), (_, b)| a.distance_sq(pos).total_cmp(&b.distance_sq(pos)))
                    .map(|(index, _)| index)
            })
        };
        let hit_at = |pos| {
            layout.slide.objects.iter().rev().find(|o| {
                canvas.contains(pos)
                    && object_contains(o, canvas, scale, pos)
                    && stage_visible(layout, o, live, Some(&o.id) == selected.as_ref())
            })
        };
        if let Some(pos) = response.hover_pos() {
            if let Some(index) = handle_at(pos) {
                ui.ctx().set_cursor_icon(match index {
                    _ if rotatable && rotate_modifier(modifiers) => egui::CursorIcon::Crosshair,
                    0 | 2 => egui::CursorIcon::ResizeNwSe,
                    1 | 3 => egui::CursorIcon::ResizeNeSw,
                    4 | 6 => egui::CursorIcon::ResizeVertical,
                    _ => egui::CursorIcon::ResizeHorizontal,
                });
            } else if hit_at(pos).is_some_and(|o| !o.appearance.locked) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }

        let start = response.drag_started_by(egui::PointerButton::Primary);
        let pos = if start {
            ui.input(|i| i.pointer.press_origin())
        } else {
            response.interact_pointer_pos()
        };
        let shift = modifiers.shift;
        if (start || response.clicked() || response.secondary_clicked())
            && let Some(pos) = pos
        {
            let handle = handle_at(pos);
            let hit = if handle.is_some() {
                selected_object
            } else {
                hit_at(pos)
            };
            *selected = hit.map(|o| o.id.clone());
            if start && let Some(object) = hit.filter(|o| !o.appearance.locked) {
                let mut movement = StageDrag {
                    id: object.id.clone(),
                    original: object.rect,
                    origin: pos,
                    // Keep Shift-drag inside an object as the compact resize shortcut.
                    handle: handle.or_else(|| shift.then_some(2)).map(|h| {
                        HandleDrag::new(object, h, modifiers, rotatable && handle.is_some())
                    }),
                    shift_resize: handle.is_none(),
                };
                if movement.handle.is_none()
                    && copy_modifier(modifiers)
                    && let Some(index) = layout
                        .slide
                        .objects
                        .iter()
                        .position(|o| o.id == movement.id)
                {
                    duplicate_object(layout, selected, index);
                    movement.id = layout.slide.objects[index + 1].id.clone();
                }
                *drag = Some(movement);
            }
        }
        if let Some(start) = drag
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(object) = layout.slide.objects.iter_mut().find(|o| o.id == start.id)
        {
            let delta = (pos - start.origin) / scale;
            if let Some(handle) = start.handle {
                handle.apply(object, delta, shift && !start.shift_resize);
            } else {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                object.rect = presenter_core::Rect {
                    x: start.original.x + delta.x,
                    y: start.original.y + delta.y,
                    ..start.original
                };
            }
        }
    } else {
        *drag = None;
    }
    // Limit overflowing slide previews and selection outlines to this viewport.
    let clip = ui.clip_rect().intersect(response.rect);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(region));
    inner.set_clip_rect(clip.intersect(canvas));
    // A sample message belongs only to the field being edited. Populating
    // LiveState would show every other message placeholder on the same layout.
    let mut preview;
    let rendered = if live.stage_message.is_empty()
        && layout.bindings.iter().any(|b| {
            Some(&b.object_id) == selected.as_ref() && matches!(b.source, StageSource::StageMessage)
        }) {
        preview = layout.clone();
        preview
            .bindings
            .retain(|binding| Some(&binding.object_id) != selected.as_ref());
        if let Some(message) = preview
            .slide
            .objects
            .iter_mut()
            .find(|o| Some(&o.id) == selected.as_ref())
            && let ObjectContent::Text { text } = &mut message.content
        {
            text.text = stage_source_label(&StageSource::StageMessage, ru).into();
            text.spans.clear();
        }
        &preview
    } else {
        &*layout
    };
    if let Some(mut screens) = screens {
        screens.paint(renderer, &mut inner, region, rendered, live, clock);
    } else {
        renderer.paint_stage(&mut inner, region, rendered, live, clock);
    }
    if drawing {
        let pen = crate::editor::shapes::canvas(ui, &layout.slide, canvas, &response, true, ru);
        if let crate::editor::shapes::Pen::Finished(object) = pen {
            *selected = Some(object.id.clone());
            layout.slide.objects.push(*object);
        }
        return canvas;
    }
    let painter = ui.painter().with_clip_rect(clip);
    // Never draw another object's editor guide across a live screen image.
    let screens: Vec<_> = layout
        .bindings
        .iter()
        .filter(|b| matches!(b.source, StageSource::ScreenPreview { .. }))
        .filter_map(|b| {
            layout
                .slide
                .objects
                .iter()
                .find(|o| o.id == b.object_id && o.visible)
        })
        .map(|o| {
            (
                &o.id,
                egui::Rect::from_points(&stage_handles(o, canvas, scale)[..4]),
            )
        })
        .collect();
    for object in &layout.slide.objects {
        let active = Some(&object.id) == selected.as_ref();
        if !stage_visible(layout, object, live, active) || !active && !desktop {
            continue;
        }
        let points = stage_handles(object, canvas, scale);
        if !active
            && screens.iter().any(|(id, bounds)| {
                *id != &object.id && bounds.intersects(egui::Rect::from_points(&points[..4]))
            })
        {
            continue;
        }
        let pen = if active {
            egui::Stroke::new(1.6, ui::BLUE)
        } else {
            egui::Stroke::new(1., egui::Color32::from_rgb(130, 134, 55))
        };
        painter.add(egui::Shape::closed_line(points[..4].to_vec(), pen));
        if active && !object.appearance.locked {
            for point in points {
                let rect = egui::Rect::from_center_size(point, egui::Vec2::splat(7.));
                painter.rect_filled(rect, 0., egui::Color32::WHITE);
                painter.rect_stroke(
                    rect,
                    0.,
                    egui::Stroke::new(1., ui::BLUE),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
    response.context_menu(|ui| stage_object_commands(ui, layout, selected, ru));
    canvas
}

fn insert_text(
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    label: &str,
    source: Option<StageSource>,
) {
    let mut object = Slide::text("", if source.is_some() { "" } else { label }, "")
        .objects
        .remove(0);
    object.name = label.into();
    // Work in the layout's coordinate space, including portrait and small displays.
    let (w, h) = match source {
        Some(StageSource::SlideImage { .. } | StageSource::ScreenPreview { .. }) => (0.45, 0.45),
        Some(
            StageSource::Clock { .. }
            | StageSource::Timer { .. }
            | StageSource::FirstTimer
            | StageSource::VideoRemaining
            | StageSource::AudioRemaining
            | StageSource::PlaybackMarker { .. }
            | StageSource::CaptureStatus,
        ) => (0.28, 0.15),
        _ => (0.65, 0.22),
    };
    object.rect = centered_rect(layout, w, h);
    if matches!(source, Some(StageSource::StageMessage)) {
        object.fill = Some(ObjectFill::Solid {
            color: [128, 28, 27, 255],
        });
    }
    if let ObjectContent::Text { text } = &mut object.content {
        text.fit = TextFit::Down;
    }
    if let Some(source) = source {
        layout.bindings.push(StageBinding {
            object_id: object.id.clone(),
            source,
        });
    }
    *selected = Some(object.id.clone());
    layout.slide.objects.push(object);
}

fn centered_rect(layout: &StageLayout, w: f32, h: f32) -> presenter_core::Rect {
    let width = (layout.slide.width * w).max(1.);
    let height = (layout.slide.height * h).max(1.);
    let mut rect = presenter_core::Rect {
        x: (layout.slide.width - width) * 0.5,
        y: (layout.slide.height - height) * 0.5,
        width,
        height,
    };
    // Repeated inserts should not put several text baselines on top of one another.
    for offset in [0., 1., -1., 2., -2.] {
        let y = (layout.slide.height - height) * 0.5 + offset * height;
        if y >= 0.
            && y + height <= layout.slide.height
            && !layout.slide.objects.iter().any(|o| {
                o.visible
                    && (o.rect.y + o.rect.height * 0.5 - y - height * 0.5).abs() < height * 0.20
                    && (o.rect.x + o.rect.width * 0.5 - layout.slide.width * 0.5).abs()
                        < width * 0.5
            })
        {
            rect.y = y;
            break;
        }
    }
    rect
}

fn stage_sources_menu(
    ui: &mut egui::Ui,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    live: &LiveState,
    ru: bool,
) {
    ui.set_width(if ru { 265. } else { 230. });
    egui::ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() * 0.65).max(80.))
        .show(ui, |ui| {
            for (label, source) in binding_choices(live, ru) {
                if ui
                    .add(egui::Button::new(&label).truncate())
                    .on_hover_text(&label)
                    .clicked()
                {
                    let name = marker_layer_name(&source, ru).unwrap_or(&label);
                    insert_text(layout, selected, name, Some(source));
                    ui.close();
                }
            }
        });
}

fn stage_shapes_menu(
    ui: &mut egui::Ui,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    ru: bool,
) {
    use crate::editor::shapes::{self, Insert};
    match shapes::picker(ui, ru) {
        Some(Insert::Shape(shape)) => {
            shapes::cancel(ui.ctx());
            let mut object = Slide::text("", "", "").objects.remove(0);
            object.name = shapes::name(&shape, ru).into();
            object.rect = centered_rect(layout, 0.26, 0.23);
            object.content = ObjectContent::Shape {
                stroke_width: if shape.closed() { 0.0 } else { 4.0 },
                shape,
                fill: [30, 144, 255, 255],
                stroke: [255; 4],
            };
            *selected = Some(object.id.clone());
            layout.slide.objects.push(object);
        }
        Some(Insert::Draw) => shapes::start(ui.ctx(), &layout.slide, true),
        None => {}
    }
}

fn screen_choices(live: &LiveState, ru: bool) -> impl Iterator<Item = (String, StageSource)> + '_ {
    live.outputs
        .iter()
        .filter(|o| o.role == ScreenRole::Audience && o.projection.is_none())
        .map(move |o| {
            let mut label = o.name.clone();
            if !o.enabled || o.routing.disabled {
                label.push_str(if ru { " (отключён)" } else { " (off)" });
            }
            (
                label,
                StageSource::ScreenPreview {
                    output_id: o.id.clone(),
                },
            )
        })
}

fn stage_screen_menu(
    ui: &mut egui::Ui,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    live: &LiveState,
    ru: bool,
) {
    let mut choices = screen_choices(live, ru).peekable();
    if choices.peek().is_none() {
        ui.label(if ru {
            "Нет экранов зрительного зала"
        } else {
            "No Audience screens"
        });
        return;
    }
    ui.set_width(240.);
    egui::ScrollArea::vertical()
        .max_height(320.)
        .show(ui, |ui| {
            for (label, source) in choices {
                if ui
                    .add(egui::Button::new(&label).truncate())
                    .on_hover_text(&label)
                    .clicked()
                {
                    let StageSource::ScreenPreview { output_id } = &source else {
                        continue;
                    };
                    let name = live
                        .outputs
                        .iter()
                        .find(|o| &o.id == output_id)
                        .map_or(label.as_str(), |o| o.name.as_str());
                    insert_text(layout, selected, name, Some(source));
                    ui.close();
                }
            }
        });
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
        insert_text(layout, selected, tr("New text", "Новый текст"), None);
        ui.close();
    }
    ui.menu_button(
        tr("Screen preview", "Предпросмотр экрана"),
        |ui| stage_screen_menu(ui, layout, selected, live, ru),
    );
    ui.menu_button(
        tr("Dynamic content", "Динамический контент"),
        |ui| stage_sources_menu(ui, layout, selected, live, ru),
    );
    ui.menu_button(tr("Shape", "Фигура"), |ui| {
        stage_shapes_menu(ui, layout, selected, ru)
    });
}

#[derive(Clone)]
struct StageClipboard {
    object: SlideObject,
    source: Option<StageSource>,
}

impl StageClipboard {
    fn from_layout(layout: &StageLayout, index: usize) -> Self {
        let object = layout.slide.objects[index].clone();
        let source = layout
            .bindings
            .iter()
            .find(|b| b.object_id == object.id)
            .map(|b| b.source.clone());
        Self { object, source }
    }
    fn insert(&self, layout: &mut StageLayout, selected: &mut Option<String>, index: usize) {
        let mut object = self.object.clone();
        object.renew_id();
        object.rect.x =
            (object.rect.x + 20.).clamp(0., (layout.slide.width - object.rect.width).max(0.));
        object.rect.y =
            (object.rect.y + 20.).clamp(0., (layout.slide.height - object.rect.height).max(0.));
        if let Some(source) = &self.source {
            layout.bindings.push(StageBinding {
                object_id: object.id.clone(),
                source: source.clone(),
            });
        }
        *selected = Some(object.id.clone());
        layout.slide.objects.insert(index, object);
    }
}

fn duplicate_object(layout: &mut StageLayout, selected: &mut Option<String>, index: usize) {
    StageClipboard::from_layout(layout, index).insert(layout, selected, index + 1);
}

fn delete_object(layout: &mut StageLayout, selected: &mut Option<String>, index: usize) {
    let object = layout.slide.objects.remove(index);
    layout
        .bindings
        .retain(|binding| binding.object_id != object.id);
    *selected = None;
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
        duplicate_object(layout, selected, index);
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
    if ui
        .add_enabled(
            !layout.slide.objects[index].appearance.locked,
            egui::Button::new(tr("Delete object", "Удалить объект")),
        )
        .clicked()
    {
        delete_object(layout, selected, index);
        ui.close();
    }
}
fn stage_object_inspector(
    ui: &mut egui::Ui,
    layout: &mut StageLayout,
    selected: Option<&str>,
    live: &LiveState,
    ru: bool,
) {
    let Some(object) = layout
        .slide
        .objects
        .iter_mut()
        .find(|o| Some(o.id.as_str()) == selected)
    else {
        return;
    };
    let tr = |en, ru_text| if ru { ru_text } else { en };
    ui.push_id((&layout.id, object.id.clone()), |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Name", "Название"));
            ui.text_edit_singleline(&mut object.name);
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut object.visible, tr("Visible", "Видимый"));
            ui.checkbox(&mut object.appearance.locked, tr("Locked", "Закрепить"));
        });
        ui.separator();
        stage_binding_editor(ui, object, &mut layout.bindings, live, ru);
        let source = layout
            .bindings
            .iter()
            .find(|binding| binding.object_id == object.id)
            .map(|binding| &binding.source);
        let image = matches!(
            source,
            Some(StageSource::SlideImage { .. } | StageSource::ScreenPreview { .. })
        );
        ui.separator();
        ui.add_enabled_ui(!object.appearance.locked, |ui| {
            crate::editor::inspector::geometry_with_rotation(
                ui,
                object,
                layout.slide.width,
                layout.slide.height,
                ru,
                !image,
            );
        });
        if matches!(source, Some(StageSource::ScreenPreview { .. })) {
            return;
        }
        if !image && let ObjectContent::Text { text } = &mut object.content {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr("Font", "Шрифт"));
                ui.text_edit_singleline(&mut text.font_family);
            });
            if source.is_none() {
                presenter_render::edit_rich_text_with_language(
                    ui,
                    egui::Id::new(("stage-text", &layout.id, &object.id)),
                    text,
                    if ru { "ru" } else { "en" },
                );
            } else {
                // resolve_stage replaces the text and discards template ranges.
                // Format the object itself, preserving its static fallback intact.
                ui.horizontal_wrapped(|ui| {
                    ui.toggle_value(&mut text.bold, egui::RichText::new("B").strong())
                        .on_hover_text(tr("Bold", "Полужирный"));
                    ui.toggle_value(&mut text.italic, egui::RichText::new("I").italics())
                        .on_hover_text(tr("Italic", "Курсив"));
                    if ui
                        .selectable_label(text.capitalization == TextCapitalization::AllCaps, "AA")
                        .on_hover_text(tr("All caps", "Все прописные"))
                        .clicked()
                    {
                        text.capitalization = if text.capitalization == TextCapitalization::AllCaps
                        {
                            TextCapitalization::None
                        } else {
                            TextCapitalization::AllCaps
                        };
                    }
                    ui.add(
                        egui::DragValue::new(&mut text.font_size)
                            .range(0.1..=4096.)
                            .speed(0.25)
                            .suffix(" pt")
                            .clamp_existing_to_range(false),
                    );
                    ui.color_edit_button_srgba_unmultiplied(&mut text.color);
                });
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut text.align, TextAlign::Left, tr("Left", "Слева"));
                    ui.selectable_value(
                        &mut text.align,
                        TextAlign::Center,
                        tr("Center", "По центру"),
                    );
                    ui.selectable_value(&mut text.align, TextAlign::Right, tr("Right", "Справа"));
                });
                let fits = [
                    (TextFit::None, tr("Actual size", "Исходный размер")),
                    (TextFit::Down, tr("Shrink to fit", "Уменьшать до рамки")),
                    (TextFit::Up, tr("Grow to fit", "Увеличивать до рамки")),
                    (TextFit::UpDown, tr("Fit to box", "Подгонять под рамку")),
                ];
                egui::ComboBox::from_id_salt("fit")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(
                        fits.iter()
                            .find(|(fit, _)| text.fit == *fit)
                            .map_or("", |(_, label)| *label),
                    )
                    .show_ui(ui, |ui| {
                        for (fit, label) in fits {
                            ui.selectable_value(&mut text.fit, fit, label);
                        }
                    });
                ui.horizontal_wrapped(|ui| {
                    for (align, label) in [
                        (TextVerticalAlign::Top, tr("Top", "Сверху")),
                        (TextVerticalAlign::Middle, tr("Middle", "Посередине")),
                        (TextVerticalAlign::Bottom, tr("Bottom", "Снизу")),
                    ] {
                        ui.selectable_value(&mut text.vertical_align, align, label);
                    }
                });
                ui.menu_button(tr("Insets", "Отступы"), |ui| {
                    for (label, value) in [
                        (tr("Top", "Сверху"), &mut text.insets.top),
                        (tr("Right", "Справа"), &mut text.insets.right),
                        (tr("Bottom", "Снизу"), &mut text.insets.bottom),
                        (tr("Left", "Слева"), &mut text.insets.left),
                    ] {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(value)
                                    .range(0.0..=32768.)
                                    .speed(0.5)
                                    .suffix(" pt"),
                            );
                            ui.label(label);
                        });
                    }
                    if ui.button(tr("Reset", "Сбросить")).clicked() {
                        text.insets = Default::default();
                    }
                });
            }
        }
        ui.separator();
        crate::editor::inspector::appearance(ui, object, ru);
    });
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
        .truncate()
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.selectable_value(
                &mut replacement,
                None,
                tr("Static content", "Статический контент"),
            );
            for (mut label, mut value) in choices {
                // Switching from First to Next must retain the user's channel
                // and name/time choice, including the label in the dropdown.
                if let (
                    Some(StageSource::PlaybackMarker {
                        channel, display, ..
                    }),
                    StageSource::PlaybackMarker {
                        channel: option_channel,
                        display: option_display,
                        ..
                    },
                ) = (&source, &mut value)
                {
                    *option_channel = *channel;
                    *option_display = *display;
                    label = stage_source_label(&value, ru).into();
                }
                let compatible = if matches!(
                    value,
                    StageSource::SlideImage { .. } | StageSource::ScreenPreview { .. }
                ) {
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
        Some(StageSource::ScreenPreview { output_id }) => {
            let current = live
                .outputs
                .iter()
                .find(|o| o.id == *output_id && o.role == ScreenRole::Audience);
            egui::ComboBox::from_id_salt(("stage-screen", &object.id))
                .width(ui.available_width())
                .truncate()
                .selected_text(
                    current.map_or(tr("Missing screen", "Экран не найден"), |o| {
                        o.name.as_str()
                    }),
                )
                .show_ui(ui, |ui| {
                    for (name, source) in screen_choices(live, ru) {
                        if let StageSource::ScreenPreview { output_id: id } = source {
                            ui.selectable_value(output_id, id, name);
                        }
                    }
                });
            if stage_preview_output(&live.outputs, output_id).is_none() {
                ui.small(tr(
                    "No signal. Check the Audience screen and show connection.",
                    "Нет сигнала. Проверьте экран зала и связь с показом.",
                ));
            }
        }
        Some(StageSource::PlaybackMarker {
            channel, display, ..
        }) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Track", "Канал"));
                ui.selectable_value(channel, StageMarkerChannel::Auto, tr("Auto", "Авто"))
                    .on_hover_text(tr(
                        "Video with markers takes priority over audio.",
                        "Если у видео есть маркеры, выбирается видео. Иначе используется аудио.",
                    ));
                ui.selectable_value(channel, StageMarkerChannel::Video, tr("Video", "Видео"));
                ui.selectable_value(channel, StageMarkerChannel::Audio, tr("Audio", "Аудио"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Show", "Показать"));
                ui.selectable_value(display, StageMarkerDisplay::Time, tr("Time", "Время"))
                    .on_hover_text(tr(
                        "Elapsed time after the marker has a minus sign.",
                        "После маркера прошедшее время показывается со знаком минус.",
                    ));
                ui.selectable_value(display, StageMarkerDisplay::Name, tr("Name", "Имя"));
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
                .width(ui.available_width())
                .truncate()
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
        if let Some(previous) = source.as_ref().and_then(|s| marker_layer_name(s, ru))
            && object.name == previous
            && let Some(name) = replacement.as_ref().and_then(|s| marker_layer_name(s, ru))
        {
            object.name = name.into();
        }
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
// Keep generated layer names short and independent of the name/time display.
fn marker_layer_name(source: &StageSource, ru: bool) -> Option<&'static str> {
    let StageSource::PlaybackMarker { target, .. } = source else {
        return None;
    };
    let (en, local) = match target {
        StageMarkerTarget::First => ("First marker", "Первый маркер"),
        StageMarkerTarget::Previous => ("Previous marker", "Предыдущий маркер"),
        StageMarkerTarget::Next => ("Next marker", "Следующий маркер"),
        StageMarkerTarget::Last => ("Last marker", "Последний маркер"),
    };
    Some(if ru { local } else { en })
}

fn marker_choices(ru: bool) -> impl Iterator<Item = (&'static str, StageSource)> {
    use StageMarkerTarget::*;
    [First, Previous, Next, Last]
        .into_iter()
        .map(move |target| {
            let source = StageSource::PlaybackMarker {
                target,
                channel: StageMarkerChannel::Auto,
                display: StageMarkerDisplay::Time,
            };
            (stage_source_label(&source, ru), source)
        })
}

fn stage_source_label(source: &StageSource, ru: bool) -> &'static str {
    let tr = |en, ru_text| if ru { ru_text } else { en };
    match source {
        StageSource::SlideText { .. } => tr("Slide text", "Текст слайда"),
        StageSource::SlideImage { .. } => tr("Slide image", "Изображение слайда"),
        StageSource::ScreenPreview { .. } => tr("Screen preview", "Предпросмотр экрана"),
        StageSource::Clock { .. } => tr("Clock", "Часы"),
        StageSource::Timer { .. } => tr("Timer", "Таймер"),
        StageSource::VideoRemaining => tr("Video Countdown", "Оставшееся время видео"),
        StageSource::AudioRemaining => tr("Audio countdown", "Оставшееся время аудио"),
        StageSource::CaptureStatus => tr("Capture status", "Статус захвата"),
        StageSource::PlaybackMarker {
            target, display, ..
        } => {
            use StageMarkerDisplay::*;
            use StageMarkerTarget::*;
            match (target, display) {
                (First, Time) => tr("Time to first marker", "Время до первого маркера"),
                (Previous, Time) => tr("Time to previous marker", "Время до предыдущего маркера"),
                (Next, Time) => tr("Time to next marker", "Время до следующего маркера"),
                (Last, Time) => tr("Time to last marker", "Время до последнего маркера"),
                (First, Name) => tr("First marker name", "Имя первого маркера"),
                (Previous, Name) => tr("Previous marker name", "Имя предыдущего маркера"),
                (Next, Name) => tr("Next marker name", "Имя следующего маркера"),
                (Last, Name) => tr("Last marker name", "Имя последнего маркера"),
            }
        }
        StageSource::FirstTimer => tr("First timer", "Первый таймер"),
        StageSource::StageMessage => tr("Stage message", "Сообщение для сцены"),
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
        (
            StageSource::ScreenPreview { output_id: a },
            StageSource::ScreenPreview { output_id: b },
        ) => a == b,
        (
            StageSource::PlaybackMarker { target: a, .. },
            StageSource::PlaybackMarker { target: b, .. },
        ) => a == b,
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
            tr("Video Countdown", "Оставшееся время видео"),
            StageSource::VideoRemaining,
        ),
        (
            tr("Audio countdown", "Оставшееся время аудио"),
            StageSource::AudioRemaining,
        ),
        (
            tr("Capture status", "Статус захвата"),
            StageSource::CaptureStatus,
        ),
        (tr("First Timer", "Первый таймер"), StageSource::FirstTimer),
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
    result.extend(screen_choices(live, ru).map(|(name, source)| {
        (
            format!("{} · {name}", stage_source_label(&source, ru)),
            source,
        )
    }));
    result.extend(marker_choices(ru).map(|(label, source)| (label.to_owned(), source)));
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
        let original = draft.snapshot();
        let duplicate = duplicate_layout(&layout, "copy");
        duplicate.validate().unwrap();
        assert_ne!(duplicate.id, layout.id);
        assert_ne!(duplicate.slide.id, layout.slide.id);
        for (before, after) in layout.slide.objects.iter().zip(&duplicate.slide.objects) {
            assert_ne!(before.id, after.id);
        }
        let duplicate_id = duplicate.id.clone();
        draft.selected = Some(duplicate_id.clone());
        draft.document.layouts.push(duplicate);
        draft.record(original.clone());
        draft.undo_once();
        assert!(draft.document == original.document);
        assert_eq!(draft.selected, original.selected);
        draft.redo_once();
        assert_eq!(draft.selected.as_ref(), Some(&duplicate_id));
        assert_eq!(draft.document.layouts.len(), 2);
        let before_remove = draft.snapshot();
        draft.remove_layout(&layout.id);
        draft.record(before_remove);
        assert!(draft.document.assignments.is_empty());
        validate_stage_layouts(&draft.document.layouts, &draft.document.assignments).unwrap();
        draft.undo_once();
        assert_eq!(draft.document.assignments["stage"], layout.id);
    }
    #[test]
    fn desktop_shortcuts_edit_only_the_stage_draft_and_save_it_explicitly() {
        use egui::{Key, Modifiers};
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = open_app(&context, directory.path());
        app.ui_state.desktop_layout = true;
        app.workspace.stage_assignments.clear();
        let original = app.workspace.stage_layouts.clone();
        let key = egui::Id::new("stage-editor-draft");
        let mut draft = StageDraft::new(&app.workspace, None);
        draft.object = Some(original[0].slide.objects[0].id.clone());
        context.data_mut(|d| d.insert_temp(key, draft));
        let read = || context.data(|d| d.get_temp::<StageDraft>(key)).unwrap();
        let press = |app: &mut App, key, modifiers| {
            let mut out = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1152., 650.),
                    )),
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    app.top(ui);
                    if app.show_stage_editor {
                        app.desktop_stage_editor(ui);
                    }
                },
            );
            out.textures_delta.clear();
        };
        press(&mut app, Key::D, Modifiers::COMMAND);
        let copy = read();
        assert_eq!(copy.document.layouts[0].slide.objects.len(), 3);
        assert_eq!(copy.document.layouts[0].bindings.len(), 3);
        copy.document.layouts[0].validate().unwrap();
        use ui::toolbar::menu::Action;
        assert!(app.menu_action_enabled(&context, Action::Cut));
        app.execute_menu_action(&context, Action::Cut);
        assert_eq!(read().document.layouts[0].bindings.len(), 2);
        assert!(app.menu_action_enabled(&context, Action::Paste));
        app.execute_menu_action(&context, Action::Paste);
        let pasted = read();
        assert_ne!(pasted.object, copy.object);
        pasted.document.layouts[0].validate().unwrap();
        app.execute_menu_action(&context, Action::Undo);
        app.execute_menu_action(&context, Action::Undo);
        assert_eq!(read().object, copy.object);
        let x = copy.document.layouts[0].slide.objects[1].rect.x;
        press(&mut app, Key::ArrowRight, Modifiers::SHIFT);
        assert_eq!(read().document.layouts[0].slide.objects[1].rect.x, x + 10.);
        app.show_settings = true;
        press(&mut app, Key::Delete, Modifiers::NONE);
        assert_eq!(read().document.layouts[0].slide.objects.len(), 3);
        app.show_settings = false;
        press(&mut app, Key::Delete, Modifiers::NONE);
        assert_eq!(read().document.layouts[0].bindings.len(), 2);
        press(&mut app, Key::Z, Modifiers::COMMAND);
        assert_eq!(read().object, copy.object);
        press(&mut app, Key::Y, Modifiers::COMMAND);
        assert_eq!(read().document.layouts[0].bindings.len(), 2);
        press(&mut app, Key::Z, Modifiers::COMMAND);
        assert_eq!(app.workspace.stage_layouts, original);
        assert!(app.undo.is_empty());
        press(&mut app, Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
        assert!(!app.show_stage_editor);
        assert_eq!(app.workspace.stage_layouts[0].bindings.len(), 3);
        assert_eq!(app.undo.len(), 1);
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
    fn stage_screen_preview_composes_active_media_and_announcements_without_using_editor_samples() {
        use egui::{Color32, Shape};
        use std::sync::Arc;
        let mut hall = OutputConfig::placeholder("Hall", ScreenRole::Audience);
        hall.enabled = true;
        hall.width = 640;
        hall.height = 480;
        hall.layers.insert(Layer::Slide, false);
        let mut stage = OutputConfig::placeholder("Stage", ScreenRole::Stage);
        stage.enabled = true;
        let media = |id: &str| MediaAsset {
            id: id.into(),
            name: id.into(),
            kind: MediaKind::Video,
            presentation: Default::default(),
            path: String::new(),
            looping: false,
            muted: true,
            markers: vec![],
        };
        let frame = |color| client::PreviewFrame {
            image: Arc::new(image::RgbaImage::from_pixel(8, 4, image::Rgba(color))),
            presentation: Default::default(),
            stream: 1,
            owner: 23,
        };
        let mut connection = client::Connection {
            connected: true,
            pid: Some(23),
            preview: Some(frame([250, 30, 10, 255])),
            announcement_preview: Some(frame([12, 40, 250, 255])),
            ..Default::default()
        };
        let mut current = Slide::text("", "", "");
        current.objects.clear();
        current.background = [255, 0, 0, 255];
        let mut announcement = current.clone();
        announcement.background = [0, 255, 0, 255];
        connection.state.current = Some(current);
        connection.state.outputs = vec![hall.clone(), stage.clone()];
        connection.state.media = Some(media("video"));
        connection.state.announcement_media = Some(media("ann"));
        connection
            .state
            .overlays
            .insert(Layer::Announcements, vec![announcement]);
        let mut layout = default_stage_layout("Screen");
        layout.slide.objects.truncate(1);
        layout.bindings = vec![StageBinding {
            object_id: layout.slide.objects[0].id.clone(),
            source: StageSource::ScreenPreview {
                output_id: hall.id.clone(),
            },
        }];
        let context = egui::Context::default();
        let mut renderer = Renderer::default();
        let mut planes = Default::default();
        let workspace = Workspace::default();
        let editor_sample = desktop::preview(false);
        let mut draw = |connection: &client::Connection, layout: &StageLayout| {
            let mut out = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(640., 360.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    StageScreens {
                        workspace: &workspace,
                        connection,
                        planes: &mut planes,
                    }
                    .paint(
                        &mut renderer,
                        ui,
                        ui.max_rect(),
                        layout,
                        &editor_sample,
                        StageClock::default(),
                    );
                },
            );
            out.textures_delta.clear();
            let mut colors = Vec::new();
            let mut textures = Vec::new();
            for shape in &out.shapes {
                match &shape.shape {
                    Shape::Mesh(mesh) => textures.push(mesh.texture_id),
                    Shape::Rect(rect)
                        if rect.fill == Color32::RED || rect.fill == Color32::GREEN =>
                    {
                        colors.push(rect.fill)
                    }
                    _ => {}
                }
            }
            (colors, textures)
        };
        let (colors, planes) = draw(&connection, &layout);
        assert_eq!(colors, [Color32::GREEN]);
        assert_eq!(planes.len(), 2);
        assert_ne!(planes[0], planes[1]);
        connection.state.outputs[0]
            .layers
            .insert(Layer::Announcements, false);
        connection.state.outputs[0]
            .layers
            .insert(Layer::Slide, true);
        assert_eq!(
            draw(&connection, &layout),
            (vec![Color32::RED], vec![planes[0]])
        );
        connection.state.outputs[0]
            .layers
            .insert(Layer::Media, false);
        connection.state.outputs[0]
            .layers
            .insert(Layer::Announcements, true);
        connection.state.stage_only = true;
        assert_eq!(
            draw(&connection, &layout),
            (vec![Color32::GREEN], vec![planes[1]])
        );
        connection.connected = false;
        assert_eq!(draw(&connection, &layout), (vec![], vec![]));
        connection.connected = true;
        connection.state.outputs[0].enabled = false;
        assert_eq!(draw(&connection, &layout), (vec![], vec![]));
        connection.state.outputs[0].enabled = true;
        layout.bindings[0].source = StageSource::ScreenPreview {
            output_id: stage.id,
        };
        assert_eq!(draw(&connection, &layout), (vec![], vec![]));
    }

    #[test]
    fn dynamic_menus_stay_clickable_with_many_timers_at_minimum_window_size() {
        use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
        let screen = Rect::from_min_max(Pos2::ZERO, pos2(1152., 650.));
        let center = Rect::from_min_max(pos2(163., 88.), pos2(866., 650.));
        for ru in [true, false] {
            let ctx = egui::Context::default();
            ui::configure_style(&ctx);
            let mut state = desktop::preview(ru);
            let mut hall = OutputConfig::placeholder("Front", ScreenRole::Audience);
            hall.enabled = true;
            let preview = StageSource::ScreenPreview {
                output_id: hall.id.clone(),
            };
            state.outputs = vec![OutputConfig::placeholder("Stage", ScreenRole::Stage), hall];
            assert_eq!(screen_choices(&state, ru).count(), 1);
            let timer = state.timers[0].clone();
            for index in 0..100 {
                state.timers.push(ShowTimer {
                    id: index.to_string(),
                    name: format!("Long timer name {index} {}", "X".repeat(90)),
                    ..timer.clone()
                });
            }
            let mut layout = current_next_layout();
            let mut selected = None;
            let mut frame = |layout: &mut StageLayout, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| desktop::stage_toolbar(ui, center, layout, &mut selected, &state, ru),
                );
                output.textures_delta.clear();
                output.shapes
            };
            let mut click = |layout: &mut StageLayout, pos: Pos2| {
                frame(layout, vec![Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    frame(
                        layout,
                        vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                    );
                }
                frame(layout, vec![]);
                frame(layout, vec![])
            };
            for (x, source) in [
                (352., preview),
                (417., StageSource::AudioRemaining),
                (806., StageSource::CaptureStatus),
            ]
            .into_iter()
            .chain(marker_choices(ru).map(|(_, source)| (482., source)))
            {
                let shapes = click(&mut layout, pos2(x, 135.));
                let label = if matches!(source, StageSource::ScreenPreview { .. }) {
                    "Front"
                } else {
                    stage_source_label(&source, ru)
                };
                let point = text_center(&shapes, label);
                assert!(screen.contains(point));
                click(&mut layout, point);
                assert_eq!(layout.bindings.last().unwrap().source, source);
            }
        }
    }

    #[test]
    fn stage_marker_inspector_switches_channel_and_name_in_both_languages() {
        for ru in [false, true] {
            let context = egui::Context::default();
            ui::configure_style(&context);
            let mut layout = default_stage_layout("Markers");
            layout.bindings[0].source = StageSource::PlaybackMarker {
                target: StageMarkerTarget::Next,
                channel: StageMarkerChannel::Auto,
                display: StageMarkerDisplay::Time,
            };
            let mut sample = desktop::preview(ru);
            assert!(desktop::marker_preview(&mut sample, None, ru));
            let frame = |layout: &mut StageLayout, events| {
                let mut output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(270., 300.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        stage_binding_editor(
                            ui,
                            &mut layout.slide.objects[0],
                            &mut layout.bindings,
                            &sample,
                            ru,
                        );
                    },
                );
                output.textures_delta.clear();
                output.shapes
            };
            let first = |layout: &StageLayout| {
                resolve_stage(layout, &sample, StageClock::default())
                    .slide
                    .plain_text()
                    .lines()
                    .next()
                    .unwrap()
                    .to_owned()
            };
            assert_eq!(first(&layout), "00:15");
            for (label, result) in [
                (if ru { "Аудио" } else { "Audio" }, "00:22"),
                (
                    if ru { "Имя" } else { "Name" },
                    if ru { "Припев" } else { "Chorus" },
                ),
                (if ru { "Время" } else { "Time" }, "00:22"),
            ] {
                let pos = text_center(&frame(&mut layout, vec![]), label);
                assert!(pos.x < 270. && pos.y < 300.);
                for pressed in [true, false] {
                    frame(
                        &mut layout,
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
                assert_eq!(first(&layout), result);
            }
            let mut live = sample.clone();
            live.audio_position.as_mut().unwrap().source_ms = 50000;
            assert!(!desktop::marker_preview(&mut sample, Some(&live), ru));
            let slide = resolve_stage(&layout, &sample, StageClock::default()).slide;
            assert!(slide.plain_text().starts_with("00:10"));
        }
    }

    #[test]
    fn stage_marker_raster_updates_at_a_boundary_and_clears_after_the_last_marker() {
        let mut layout = default_stage_layout("Marker");
        layout.slide.objects.truncate(1);
        layout.bindings.truncate(1);
        layout.bindings[0].source = StageSource::PlaybackMarker {
            target: StageMarkerTarget::Next,
            channel: StageMarkerChannel::Video,
            display: StageMarkerDisplay::Time,
        };
        let mut live = LiveState::default();
        desktop::marker_preview(&mut live, None, false);
        let mut renderer = Renderer::default();
        let mut render = |live: &LiveState| {
            renderer
                .export_stage(&layout, live, StageClock::default(), 640, 360)
                .unwrap()
        };
        let before = render(&live);
        live.video_position.as_mut().unwrap().source_ms = 60000;
        let at = render(&live);
        assert!(before != at);
        live.video_position.as_mut().unwrap().source_ms = 120000;
        let cleared = render(&live);
        assert!(cleared != at && cleared == render(&LiveState::default()));
    }

    #[test]
    fn audio_and_capture_insertion_fits_small_screens_and_preserves_bindings_in_both_languages() {
        for ru in [true, false] {
            let mut layout = default_stage_layout("Test");
            layout.slide.width = 320.;
            layout.slide.height = 180.;
            layout.slide.objects.clear();
            layout.bindings.clear();
            let mut selected = None;
            for source in [StageSource::AudioRemaining, StageSource::CaptureStatus] {
                let label = stage_source_label(&source, ru);
                insert_text(&mut layout, &mut selected, label, Some(source.clone()));
                let object = layout.slide.objects.last().unwrap();
                assert!(object.rect.x >= 0. && object.rect.x + object.rect.width <= 320.);
                assert!(object.rect.y >= 0. && object.rect.y + object.rect.height <= 180.);
                assert_eq!(layout.bindings.last().unwrap().source, source);
                assert_eq!(selected.as_ref(), Some(&object.id));
            }
            layout.validate().unwrap();
            let sample = desktop::preview(ru);
            let resolved = resolve_stage(&layout, &sample, StageClock::default());
            assert!(resolved.slide.plain_text().contains("04:34"));
            assert!(resolved.slide.plain_text().contains(if ru {
                "пример"
            } else {
                "sample"
            }));
            let live = LiveState {
                audio_remaining_seconds: Some(42),
                capture_status: "LIVE".into(),
                ..Default::default()
            };
            assert_eq!(
                resolve_stage(&layout, &live, StageClock::default())
                    .slide
                    .plain_text(),
                "00:42\nLIVE"
            );
        }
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
            StageSource::AudioRemaining,
            StageSource::CaptureStatus,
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
mod canvas_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, pos2, vec2};

    fn pointer(pos: Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    fn draw(ctx: &egui::Context, draft: &mut StageDraft, events: Vec<Event>) {
        let region = egui::Rect::from_min_size(pos2(10., 10.), vec2(960., 540.));
        let mut renderer = Renderer::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(region.expand(10.)),
                events,
                ..Default::default()
            },
            |ui| {
                let before = draft.snapshot();
                let response = ui.interact(
                    region.expand(8.),
                    ui.id().with("canvas"),
                    egui::Sense::click_and_drag(),
                );
                stage_canvas(
                    ui,
                    &mut renderer,
                    &mut draft.document.layouts[0],
                    &mut draft.object,
                    &mut draft.drag,
                    StageCanvas {
                        response,
                        region,
                        live: &desktop::preview(false),
                        clock: StageClock::default(),
                        ru: false,
                        desktop: true,
                        screens: None,
                    },
                );
                draft.finish_edit(ctx, before);
            },
        );
        out.textures_delta.clear();
    }

    fn draft() -> StageDraft {
        let mut workspace = Workspace::default();
        workspace.stage_layouts.push(current_next_layout());
        StageDraft::new(&workspace, None)
    }

    #[test]
    fn drawing_on_stage_commits_only_on_close_and_undo_keeps_other_bindings() {
        let ctx = egui::Context::default();
        let mut draft = draft();
        let original = draft.document.clone();
        draw(&ctx, &mut draft, vec![]);
        crate::editor::shapes::start(&ctx, &original.layouts[0].slide, true);
        let a = pos2(210., 100.);
        for p in [a, pos2(421., 110.), pos2(218., 310.)] {
            draw(&ctx, &mut draft, pointer(p, true));
            draw(&ctx, &mut draft, pointer(p, false));
            assert!(draft.document == original);
        }
        draw(&ctx, &mut draft, pointer(a, true));
        draw(&ctx, &mut draft, pointer(a, false));
        let l = &draft.document.layouts[0];
        assert_eq!(l.bindings, original.layouts[0].bindings);
        let last = l.slide.objects.last().unwrap();
        assert_eq!(draft.object.as_ref(), Some(&last.id));
        assert!(
            matches!(&last.content,ObjectContent::Shape{shape:ShapeKind::Custom {closed:true,points},..} if points.len()==3)
        );
        assert_eq!(draft.undo.len(), 1);
        draft.undo_once();
        assert!(draft.document == original);
    }
    #[test]
    fn fast_drag_tracks_press_origin_across_layers_and_undo_is_one_step() {
        let ctx = egui::Context::default();
        let mut draft = draft();
        let original = draft.document.clone();
        let next = &original.layouts[0].slide.objects[1];
        draw(&ctx, &mut draft, vec![]);
        draw(&ctx, &mut draft, pointer(pos2(300., 292.), true));
        draw(
            &ctx,
            &mut draft,
            vec![Event::PointerMoved(pos2(333., 231.))],
        );
        draw(
            &ctx,
            &mut draft,
            vec![Event::PointerMoved(pos2(342., 221.))],
        );
        draw(&ctx, &mut draft, pointer(pos2(342., 221.), false));
        assert_eq!(draft.object.as_ref(), Some(&next.id));
        let moved = &draft.document.layouts[0].slide.objects[1];
        assert_eq!(moved.rect.x, next.rect.x + 84.);
        assert_eq!(moved.rect.y, next.rect.y - 142.);
        assert_eq!(draft.undo.len(), 1);
        draft.undo_once();
        assert!(draft.document == original);
        draft.redo_once();
        assert_eq!(draft.object.as_ref(), Some(&next.id));
    }

    #[test]
    fn edge_resize_keeps_opposite_anchor_and_locked_objects_do_not_move() {
        let ctx = egui::Context::default();
        let mut draft = draft();
        let object = &draft.document.layouts[0].slide.objects[0];
        let start = object.rect;
        draft.object = Some(object.id.clone());
        draw(&ctx, &mut draft, vec![]);
        let p = pos2(11., 139.);
        draw(&ctx, &mut draft, pointer(p, true));
        let end = p + vec2(31., 12.);
        draw(&ctx, &mut draft, vec![Event::PointerMoved(end)]);
        draw(&ctx, &mut draft, pointer(end, false));
        let object = &mut draft.document.layouts[0].slide.objects[0];
        let resized = object.rect;
        assert_eq!(resized.width, start.width - 62.);
        assert_eq!(resized.x + resized.width, start.x + start.width);
        assert_eq!(resized.height, start.height);
        object.appearance.locked = true;
        draw(&ctx, &mut draft, pointer(pos2(160., 150.), true));
        draw(
            &ctx,
            &mut draft,
            vec![Event::PointerMoved(pos2(210., 225.))],
        );
        draw(&ctx, &mut draft, pointer(pos2(210., 225.), false));
        assert_eq!(draft.document.layouts[0].slide.objects[0].rect, resized);
        assert_eq!(draft.undo.len(), 1);
    }

    #[test]
    fn adding_a_message_does_not_cover_a_new_text_field_or_modify_other_bindings() {
        let mut layout = current_next_layout();
        let bindings = layout.bindings.clone();
        let mut selected = None;
        insert_text(&mut layout, &mut selected, "New text", None);
        let text_rect = layout.slide.objects.last().unwrap().rect;
        insert_text(
            &mut layout,
            &mut selected,
            "Message",
            Some(StageSource::StageMessage),
        );
        let message = layout.slide.objects.last().unwrap();
        assert_ne!(text_rect.y, message.rect.y);
        assert_eq!(layout.bindings[..bindings.len()], bindings);
        assert_eq!(layout.bindings.last().unwrap().object_id, message.id);
        layout.validate().unwrap();
    }

    #[test]
    fn inserted_fields_fit_small_portrait_layouts() {
        let mut layout = current_next_layout();
        layout.slide.width = 270.;
        layout.slide.height = 480.;
        for (label, source) in binding_choices(&LiveState::default(), true) {
            let mut selected = None;
            insert_text(&mut layout, &mut selected, &label, Some(source));
            let object = layout.slide.objects.last().unwrap();
            assert_eq!(selected.as_ref(), Some(&object.id));
            assert!(object.rect.x >= 0. && object.rect.y >= 0.);
            assert!(object.rect.x + object.rect.width <= layout.slide.width);
            assert!(object.rect.y + object.rect.height <= layout.slide.height);
        }
        layout.validate().unwrap();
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
