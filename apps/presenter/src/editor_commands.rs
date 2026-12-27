//! Local editor commands. Every document mutation passes through one undo checkpoint.
use super::*;

#[derive(Clone)]
pub(super) struct ViewState {
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub rulers: bool,
    pub guides: bool,
    pub theme_guides: bool,
    pub transparent: bool,
    pub inline: Option<String>,
    pub inline_focus: bool,
    pub notes: bool,
    pub grid: bool,
    pub snap: bool,
    pub grid_size: f32,
    pub clipboard: Vec<SlideObject>,
    pub selected_ids: Vec<String>,
    pub selection_slide: String,
    pub drag_origins: Vec<(String, presenter_core::Rect)>,
}
impl Default for ViewState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            rulers: true,
            guides: true,
            theme_guides: true,
            transparent: false,
            inline: None,
            inline_focus: false,
            notes: false,
            grid: false,
            snap: false,
            grid_size: 20.0,
            clipboard: vec![],
            selected_ids: vec![],
            selection_slide: String::new(),
            drag_origins: vec![],
        }
    }
}
impl ViewState {
    pub fn load(ctx: &egui::Context) -> Self {
        ctx.data_mut(|data| {
            data.get_temp(egui::Id::new("slide-editor-view"))
                .unwrap_or_default()
        })
    }
    pub fn store(self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("slide-editor-view"), self));
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum ObjectAction {
    Duplicate,
    Delete,
    Front,
    Back,
    Forward,
    Backward,
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    FillSlide,
    ResetRotation,
    ToggleVisible,
    ToggleLocked,
    MirrorVertical,
    MirrorHorizontal,
    Nudge(f32, f32),
    DistributeHorizontal,
    DistributeVertical,
}
pub(super) fn apply_object_action(
    slide: &mut Slide,
    index: usize,
    action: ObjectAction,
) -> Option<usize> {
    if index >= slide.objects.len() {
        return None;
    }
    if slide.objects[index].appearance.locked
        && !matches!(
            action,
            ObjectAction::ToggleLocked | ObjectAction::ToggleVisible | ObjectAction::Duplicate
        )
    {
        return Some(index);
    }
    match action {
        ObjectAction::Duplicate => {
            let mut object = slide.objects[index].clone();
            object.renew_id();
            object.rect.x += 20.0;
            object.rect.y += 20.0;
            slide.objects.insert(index + 1, object);
            Some(index + 1)
        }
        ObjectAction::Delete => {
            slide.objects.remove(index);
            None
        }
        ObjectAction::Front
        | ObjectAction::Back
        | ObjectAction::Forward
        | ObjectAction::Backward => {
            let target = match action {
                ObjectAction::Front => slide.objects.len() - 1,
                ObjectAction::Back => 0,
                ObjectAction::Forward => (index + 1).min(slide.objects.len() - 1),
                _ => index.saturating_sub(1),
            };
            let object = slide.objects.remove(index);
            slide.objects.insert(target, object);
            Some(target)
        }
        _ => {
            let object = &mut slide.objects[index];
            match action {
                ObjectAction::Left => object.rect.x = 0.0,
                ObjectAction::Center => object.rect.x = (slide.width - object.rect.width) * 0.5,
                ObjectAction::Right => object.rect.x = slide.width - object.rect.width,
                ObjectAction::Top => object.rect.y = 0.0,
                ObjectAction::Middle => object.rect.y = (slide.height - object.rect.height) * 0.5,
                ObjectAction::Bottom => object.rect.y = slide.height - object.rect.height,
                ObjectAction::FillSlide => {
                    object.rect = presenter_core::Rect {
                        x: 0.0,
                        y: 0.0,
                        width: slide.width,
                        height: slide.height,
                    };
                    object.rotation = 0.0;
                }
                ObjectAction::ResetRotation => object.rotation = 0.0,
                ObjectAction::ToggleVisible => object.visible = !object.visible,
                ObjectAction::ToggleLocked => object.appearance.locked = !object.appearance.locked,
                ObjectAction::MirrorHorizontal => {
                    object.appearance.flip_horizontal = !object.appearance.flip_horizontal
                }
                ObjectAction::MirrorVertical => {
                    object.appearance.flip_vertical = !object.appearance.flip_vertical
                }
                ObjectAction::Nudge(x, y) => {
                    object.rect.x += x;
                    object.rect.y += y;
                }
                ObjectAction::DistributeHorizontal | ObjectAction::DistributeVertical => {}
                _ => unreachable!(),
            }
            Some(index)
        }
    }
}
pub(super) fn snap_position(rect: &mut presenter_core::Rect, step: f32) {
    if step.is_finite() && step > 0.0 {
        rect.x = (rect.x / step).round() * step;
        rect.y = (rect.y / step).round() * step;
    }
}
pub(super) fn normalize_selection(
    state: &mut ViewState,
    slide: &Slide,
    scope: &str,
    primary: Option<usize>,
) {
    if state.selection_slide != scope {
        state.selected_ids.clear();
        state.inline = None;
        state.inline_focus = false;
        state.drag_origins.clear();
        state.selection_slide = scope.into();
    }
    state
        .selected_ids
        .retain(|id| slide.objects.iter().any(|object| &object.id == id));
    if let Some(object) = primary.and_then(|index| slide.objects.get(index)) {
        if !state.selected_ids.contains(&object.id) {
            state.selected_ids = vec![object.id.clone()];
        }
    } else {
        state.selected_ids.clear();
    }
}
pub(super) fn apply_selection_action(
    slide: &mut Slide,
    ids: &[String],
    action: ObjectAction,
) -> Vec<String> {
    let mut selected: Vec<_> = slide
        .objects
        .iter()
        .filter(|object| ids.contains(&object.id))
        .map(|object| object.id.clone())
        .collect();
    if selected.is_empty()
        || !matches!(
            action,
            ObjectAction::ToggleLocked | ObjectAction::ToggleVisible | ObjectAction::Duplicate
        ) && slide
            .objects
            .iter()
            .any(|o| o.appearance.locked && selected.contains(&o.id))
    {
        return selected;
    }
    match action {
        ObjectAction::Duplicate => {
            let copies: Vec<_> = slide
                .objects
                .iter()
                .filter(|object| selected.contains(&object.id))
                .cloned()
                .collect();
            selected.clear();
            for mut object in copies {
                object.renew_id();
                object.rect.x += 20.0;
                object.rect.y += 20.0;
                selected.push(object.id.clone());
                slide.objects.push(object);
            }
        }
        ObjectAction::Delete => {
            slide
                .objects
                .retain(|object| !selected.contains(&object.id));
            selected.clear();
        }
        ObjectAction::Front | ObjectAction::Back => {
            let objects = std::mem::take(&mut slide.objects);
            let (chosen, other): (Vec<_>, Vec<_>) = objects
                .into_iter()
                .partition(|object| selected.contains(&object.id));
            slide.objects = if matches!(action, ObjectAction::Front) {
                other.into_iter().chain(chosen).collect()
            } else {
                chosen.into_iter().chain(other).collect()
            };
        }
        ObjectAction::Forward => {
            for index in (0..slide.objects.len().saturating_sub(1)).rev() {
                if selected.contains(&slide.objects[index].id)
                    && !selected.contains(&slide.objects[index + 1].id)
                {
                    slide.objects.swap(index, index + 1);
                }
            }
        }
        ObjectAction::Backward => {
            for index in 1..slide.objects.len() {
                if selected.contains(&slide.objects[index].id)
                    && !selected.contains(&slide.objects[index - 1].id)
                {
                    slide.objects.swap(index, index - 1);
                }
            }
        }
        ObjectAction::DistributeHorizontal | ObjectAction::DistributeVertical => {
            if selected.len() >= 3 {
                let horizontal = matches!(action, ObjectAction::DistributeHorizontal);
                let mut indices: Vec<_> = slide
                    .objects
                    .iter()
                    .enumerate()
                    .filter(|(_, object)| selected.contains(&object.id))
                    .map(|(index, _)| index)
                    .collect();
                indices.sort_by(|a, b| {
                    let a = &slide.objects[*a].rect;
                    let b = &slide.objects[*b].rect;
                    (if horizontal { a.x } else { a.y }).total_cmp(&if horizontal {
                        b.x
                    } else {
                        b.y
                    })
                });
                let first = slide.objects[indices[0]].rect;
                let start = f64::from(if horizontal { first.x } else { first.y });
                let end = indices
                    .iter()
                    .map(|index| {
                        let rect = slide.objects[*index].rect;
                        if horizontal {
                            f64::from(rect.x) + f64::from(rect.width)
                        } else {
                            f64::from(rect.y) + f64::from(rect.height)
                        }
                    })
                    .fold(f64::NEG_INFINITY, f64::max);
                let extent: f64 = indices
                    .iter()
                    .map(|index| {
                        if horizontal {
                            f64::from(slide.objects[*index].rect.width)
                        } else {
                            f64::from(slide.objects[*index].rect.height)
                        }
                    })
                    .sum();
                let gap = (end - start - extent) / (indices.len() - 1) as f64;
                let mut position = start;
                for index in indices {
                    let rect = &mut slide.objects[index].rect;
                    if horizontal {
                        rect.x = position as f32;
                        position += f64::from(rect.width) + gap;
                    } else {
                        rect.y = position as f32;
                        position += f64::from(rect.height) + gap;
                    }
                }
            }
        }
        _ => {
            for id in &selected {
                if let Some(index) = slide.objects.iter().position(|object| &object.id == id) {
                    apply_object_action(slide, index, action);
                }
            }
        }
    }
    selected
}

impl App {
    pub(crate) fn editor_clipboard_text(ctx: &egui::Context) -> Option<String> {
        let state = ViewState::load(ctx);
        let text = state
            .clipboard
            .iter()
            .filter_map(|o| {
                if let ObjectContent::Text { text } = &o.content {
                    Some(text.text.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if text.is_empty() {
            None
        } else {
            Some(text.join("\n"))
        }
    }
    pub(crate) fn editor_has_clipboard(ctx: &egui::Context) -> bool {
        !ViewState::load(ctx).clipboard.is_empty()
    }
    pub(crate) fn editor_selection(&self, ctx: &egui::Context) -> Vec<String> {
        let mut state = ViewState::load(ctx);
        if let Some(slide) = self.slide() {
            normalize_selection(
                &mut state,
                slide,
                &format!("{}::{}", self.selected().unwrap().id, slide.id),
                self.selected_object,
            );
        } else {
            state.selected_ids.clear();
        }
        let ids = state.selected_ids.clone();
        state.store(ctx);
        ids
    }
    pub(crate) fn editor_select_all(&mut self, ctx: &egui::Context) {
        let Some(slide) = self.slide() else {
            return;
        };
        let mut state = ViewState::load(ctx);
        state.selection_slide = format!("{}::{}", self.selected().unwrap().id, slide.id);
        state.selected_ids = slide
            .objects
            .iter()
            .map(|object| object.id.clone())
            .collect();
        self.selected_object =
            (!slide.objects.is_empty()).then_some(slide.objects.len().saturating_sub(1));
        state.store(ctx);
    }
    pub(super) fn editor_select_index(
        &mut self,
        ctx: &egui::Context,
        index: Option<usize>,
        toggle: bool,
    ) {
        let Some(slide) = self.slide() else {
            return;
        };
        let mut state = ViewState::load(ctx);
        normalize_selection(
            &mut state,
            slide,
            &format!("{}::{}", self.selected().unwrap().id, slide.id),
            self.selected_object,
        );
        if let Some(object) = index.and_then(|index| slide.objects.get(index)) {
            if toggle {
                if state.selected_ids.contains(&object.id) {
                    state.selected_ids.retain(|id| id != &object.id);
                } else {
                    state.selected_ids.push(object.id.clone());
                }
            } else {
                state.selected_ids = vec![object.id.clone()];
            }
        } else if !toggle {
            state.selected_ids.clear();
        }
        self.selected_object = state
            .selected_ids
            .last()
            .and_then(|id| slide.objects.iter().position(|object| &object.id == id));
        state.store(ctx);
    }
    pub(crate) fn editor_selected_action(&mut self, action: ObjectAction, ctx: &egui::Context) {
        let ids = self.editor_selection(ctx);
        if ids.is_empty() {
            return;
        }
        let before = self.edit_step(self.workspace.clone());
        let original = self.slide().cloned();
        let slide = &mut self.workspace.presentations[self.selected_presentation].slides
            [self.selected_slide];
        let selected = apply_selection_action(slide, &ids, action);
        self.selected_object = selected
            .last()
            .and_then(|id| slide.objects.iter().position(|object| &object.id == id));
        let mut state = ViewState::load(ctx);
        state.selected_ids = selected;
        state.store(ctx);
        if self.slide() != original.as_ref() {
            self.record_step(before);
        }
    }
    pub(crate) fn editor_copy(&self, ctx: &egui::Context) {
        let ids = self.editor_selection(ctx);
        let Some(slide) = self.slide() else {
            return;
        };
        let mut state = ViewState::load(ctx);
        state.clipboard = slide
            .objects
            .iter()
            .filter(|object| ids.contains(&object.id))
            .cloned()
            .collect();
        state.store(ctx);
    }
    pub(crate) fn editor_paste(&mut self, ctx: &egui::Context) {
        let mut state = ViewState::load(ctx);
        if state.clipboard.is_empty() || self.slide().is_none() {
            return;
        }
        self.checkpoint();
        let scope = format!(
            "{}::{}",
            self.selected().unwrap().id,
            self.slide().unwrap().id
        );
        let slide = &mut self.workspace.presentations[self.selected_presentation].slides
            [self.selected_slide];
        state.selected_ids.clear();
        state.selection_slide = scope;
        for mut object in state.clipboard.clone() {
            object.renew_id();
            object.rect.x += 20.0;
            object.rect.y += 20.0;
            state.selected_ids.push(object.id.clone());
            slide.objects.push(object);
        }
        self.selected_object = Some(slide.objects.len() - 1);
        state.store(ctx);
    }
    pub(crate) fn editor_insert_text(&mut self) {
        if self.ui_state.desktop_layout
            && let Some(s) = self.slide()
        {
            let mut item = Self::empty_slide("", s.width, s.height, 0)
                .objects
                .remove(0);
            item.rect.x = s.width * 0.25;
            item.rect.width = s.width * 0.5;
            item.rect.y = s.height * 0.42;
            item.rect.height = s.height * 0.16;
            item.name = self.tr("Text", "Текст").into();
            self.editor_insert_object(item);
            return;
        }
        let object = Slide::text(
            self.tr("Text", "Текст"),
            self.tr("New text", "Новый текст"),
            "",
        )
        .objects
        .remove(0);
        self.editor_insert_object(object);
    }
    pub(super) fn editor_insert_object(&mut self, object: SlideObject) {
        if self.slide().is_none() {
            return;
        }
        self.checkpoint();
        let slide = &mut self.workspace.presentations[self.selected_presentation].slides
            [self.selected_slide];
        slide.objects.push(object);
        self.selected_object = Some(slide.objects.len() - 1);
    }
    pub(crate) fn editor_insert_shape(&mut self, kind: ShapeKind) {
        let name = shapes::name(&kind, self.workspace.language == "ru");
        let stroke_width = if kind.closed() { 0.0 } else { 4.0 };
        let rect = if self.ui_state.desktop_layout
            && let Some(s) = self.slide()
        {
            let d = (s.height / 6.).min(s.width / 2.);
            presenter_core::Rect {
                x: (s.width - d) / 2.,
                y: (s.height - d) / 2.,
                width: d,
                height: d,
            }
        } else {
            presenter_core::Rect {
                x: 400.,
                y: 250.,
                width: 600.,
                height: 300.,
            }
        };
        self.editor_insert_object(SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            fill: None,
            id: new_id(),
            name: name.into(),
            rect,
            rotation: 0.0,
            visible: true,
            content: ObjectContent::Shape {
                shape: kind,
                fill: if self.ui_state.desktop_layout {
                    [30, 144, 255, 255]
                } else {
                    [64, 127, 204, 255]
                },
                stroke: [255; 4],
                stroke_width,
            },
        });
    }
    pub(super) fn editor_draw(&mut self, ctx: &egui::Context) {
        if let Some(slide) = self.slide() {
            shapes::start(ctx, slide, false);
            let mut state = ViewState::load(ctx);
            state.inline = None;
            state.inline_focus = false;
            state.store(ctx);
        }
    }
    pub(super) fn editor_shape_menu(&mut self, ui: &mut egui::Ui) {
        match shapes::picker(ui, self.workspace.language == "ru") {
            Some(shapes::Insert::Draw) => self.editor_draw(ui.ctx()),
            Some(shapes::Insert::Shape(kind)) => {
                shapes::cancel(ui.ctx());
                self.editor_insert_shape(kind);
                self.editor_select_index(ui.ctx(), self.selected_object, false);
                select_shape_inspector(ui.ctx());
            }
            None => {}
        }
    }
    pub(crate) fn editor_insert_image(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                self.tr("Images", "Изображения"),
                &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
            )
            .pick_file()
        else {
            return;
        };
        let dimensions = image::image_dimensions(&path).ok();
        let path = match self.manage_asset(&path) {
            Ok(path) => path,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let (width, height) = dimensions
            .map(|(w, h)| {
                let scale = (1200.0 / w.max(1) as f32)
                    .min(800.0 / h.max(1) as f32)
                    .min(1.0);
                (w as f32 * scale, h as f32 * scale)
            })
            .unwrap_or((800.0, 600.0));
        self.editor_insert_object(SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            fill: None,
            id: new_id(),
            name: self.tr("Image", "Изображение").into(),
            rect: presenter_core::Rect {
                x: 100.0,
                y: 100.0,
                width,
                height,
            },
            rotation: 0.0,
            visible: true,
            content: ObjectContent::Image {
                path: path.to_string_lossy().into(),
                opacity: 1.0,
            },
        });
    }
    pub(crate) fn editor_object_menu(&mut self, ui: &mut egui::Ui) {
        if self.ui_state.desktop_layout {
            self.desktop_object_menu(ui);
            return;
        }
        let selected = self
            .selected_object
            .is_some_and(|i| self.slide().is_some_and(|s| i < s.objects.len()));
        let ctx = ui.ctx().clone();
        ui.add_enabled_ui(selected, |ui| {
            if ui.button(self.tr("Cut", "Вырезать")).clicked() {
                self.editor_copy(&ctx);
                self.editor_selected_action(ObjectAction::Delete, &ctx);
                ui.close();
            }
            if ui.button(self.tr("Copy", "Копировать")).clicked() {
                self.editor_copy(&ctx);
                ui.close();
            }
            if ui.button(self.tr("Duplicate", "Дублировать")).clicked() {
                self.editor_selected_action(ObjectAction::Duplicate, &ctx);
                ui.close();
            }
        });
        if ui
            .add_enabled(
                !ViewState::load(&ctx).clipboard.is_empty(),
                egui::Button::new(self.tr("Paste", "Вставить")),
            )
            .clicked()
        {
            self.editor_paste(&ctx);
            ui.close();
        }
        ui.separator();
        ui.add_enabled_ui(selected, |ui| {
            self.editor_arrange_menu(ui);
            ui.separator();
            let visible = self
                .selected_object
                .and_then(|i| self.slide()?.objects.get(i))
                .is_some_and(|o| o.visible);
            if ui
                .button(if visible {
                    self.tr("Hide object", "Скрыть объект")
                } else {
                    self.tr("Show object", "Показать объект")
                })
                .clicked()
            {
                self.editor_selected_action(ObjectAction::ToggleVisible, &ctx);
                ui.close();
            }
            if ui
                .button(self.tr("Delete object", "Удалить объект"))
                .clicked()
            {
                self.editor_selected_action(ObjectAction::Delete, &ctx);
                ui.close();
            }
        });
    }
    pub(crate) fn editor_arrange_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.menu_button(self.tr("Order", "Порядок"), |ui| {
            for (action, en, ru) in [
                (ObjectAction::Front, "Bring to front", "На передний план"),
                (ObjectAction::Forward, "Bring forward", "Переместить вперёд"),
                (ObjectAction::Backward, "Send backward", "Переместить назад"),
                (ObjectAction::Back, "Send to back", "На задний план"),
            ] {
                if ui.button(self.tr(en, ru)).clicked() {
                    self.editor_selected_action(action, &ctx);
                    ui.close();
                }
            }
        });
        ui.menu_button(
            self.tr("Align to slide", "Выровнять по слайду"),
            |ui| {
                for (action, en, ru) in [
                    (ObjectAction::Left, "Left", "По левому краю"),
                    (
                        ObjectAction::Center,
                        "Center horizontally",
                        "По центру горизонтально",
                    ),
                    (ObjectAction::Right, "Right", "По правому краю"),
                    (ObjectAction::Top, "Top", "По верхнему краю"),
                    (
                        ObjectAction::Middle,
                        "Center vertically",
                        "По центру вертикально",
                    ),
                    (ObjectAction::Bottom, "Bottom", "По нижнему краю"),
                ] {
                    if ui.button(self.tr(en, ru)).clicked() {
                        self.editor_selected_action(action, &ctx);
                        ui.close();
                    }
                }
            },
        );
        ui.menu_button(
            self.tr("Distribute spacing", "Распределить интервалы"),
            |ui| {
                let enabled = self.editor_selection(&ctx).len() >= 3;
                for (action, en, ru) in [
                    (
                        ObjectAction::DistributeHorizontal,
                        "Horizontally",
                        "По горизонтали",
                    ),
                    (
                        ObjectAction::DistributeVertical,
                        "Vertically",
                        "По вертикали",
                    ),
                ] {
                    if ui
                        .add_enabled(enabled, egui::Button::new(self.tr(en, ru)))
                        .clicked()
                    {
                        self.editor_selected_action(action, &ctx);
                        ui.close();
                    }
                }
            },
        );
        if ui
            .button(self.tr("Fit object to slide", "Объект во весь слайд"))
            .clicked()
        {
            self.editor_selected_action(ObjectAction::FillSlide, &ctx);
            ui.close();
        }
        if ui
            .button(self.tr("Reset rotation", "Сбросить поворот"))
            .clicked()
        {
            self.editor_selected_action(ObjectAction::ResetRotation, &ctx);
            ui.close();
        }
    }
    pub(crate) fn editor_insert_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(self.tr("Text", "Текст")).clicked() {
            self.editor_insert_text();
            ui.close();
        }
        ui.menu_button(self.tr("Shape", "Фигура"), |ui| {
            self.editor_shape_menu(ui);
        });
        if ui.button(self.tr("Image…", "Изображение…")).clicked() {
            self.editor_insert_image();
            ui.close();
        }
    }
    pub(crate) fn editor_keyboard(&mut self, ctx: &egui::Context) {
        if self.operator_dialog_open()
            || self.operator_menu_dialog_open(ctx)
            || ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        if self.ui_state.desktop_layout && self.desktop_edit_keys(ctx) {
            return;
        }
        let action = ctx.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                return Some((4, None));
            }
            for (key, x, y) in [
                (egui::Key::ArrowLeft, -1.0, 0.0),
                (egui::Key::ArrowRight, 1.0, 0.0),
                (egui::Key::ArrowUp, 0.0, -1.0),
                (egui::Key::ArrowDown, 0.0, 1.0),
            ] {
                for (modifiers, step) in
                    [(egui::Modifiers::SHIFT, 10.0), (egui::Modifiers::NONE, 1.0)]
                {
                    if input.consume_key(modifiers, key) {
                        return Some((3, Some(ObjectAction::Nudge(x * step, y * step))));
                    }
                }
            }
            None
        });
        match action {
            Some((3, Some(action))) => self.editor_selected_action(action, ctx),
            Some((4, _)) => self.selected_object = None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_order_delete_keep_object_identity_and_selection() {
        let mut slide = Slide::text("Slide", "Text", "");
        let original = slide.objects[0].clone();
        let index = apply_object_action(&mut slide, 0, ObjectAction::Duplicate).unwrap();
        assert_eq!(index, 1);
        assert_ne!(slide.objects[1].id, original.id);
        assert_eq!(slide.objects[1].content, original.content);
        let duplicate_id = slide.objects[1].id.clone();
        assert_eq!(
            apply_object_action(&mut slide, 1, ObjectAction::Back),
            Some(0)
        );
        assert_eq!(slide.objects[0].id, duplicate_id);
        assert_eq!(
            apply_object_action(&mut slide, 0, ObjectAction::Front),
            Some(1)
        );
        assert_eq!(
            apply_object_action(&mut slide, 1, ObjectAction::Delete),
            None
        );
        assert_eq!(slide.objects, vec![original]);
    }
    #[test]
    fn align_and_snap_use_slide_coordinates_without_changing_content() {
        let mut slide = Slide::text("Slide", "Текст", "");
        let content = slide.objects[0].content.clone();
        apply_object_action(&mut slide, 0, ObjectAction::Right);
        assert_eq!(
            slide.objects[0].rect.x,
            slide.width - slide.objects[0].rect.width
        );
        apply_object_action(&mut slide, 0, ObjectAction::Nudge(7.0, -13.0));
        snap_position(&mut slide.objects[0].rect, 20.0);
        assert_eq!(slide.objects[0].rect.x % 20.0, 0.0);
        assert_eq!(slide.objects[0].rect.y % 20.0, 0.0);
        assert_eq!(slide.objects[0].content, content);
    }
}

#[cfg(test)]
mod workflow_tests {
    use super::*;
    #[test]
    fn object_copy_paste_and_delete_have_independent_identity_and_reversible_checkpoints() {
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
        app.selected_object = Some(0);
        let original = app.slide().unwrap().objects.clone();
        app.editor_copy(&context);
        assert!(App::editor_has_clipboard(&context));
        assert!(app.undo.is_empty());
        app.editor_paste(&context);
        let pasted = app.slide().unwrap().objects.last().unwrap();
        assert_ne!(pasted.id, original[0].id);
        assert_eq!(pasted.content, original[0].content);
        let index = app.selected_slide;
        app.undo();
        app.selected_slide = index;
        assert_eq!(app.slide().unwrap().objects, original);
        app.selected_object = Some(0);
        app.editor_selected_action(ObjectAction::Delete, &context);
        assert_eq!(app.slide().unwrap().objects.len(), original.len() - 1);
        assert!(app.selected_object.is_none());
        app.undo();
        app.selected_slide = index;
        assert_eq!(app.slide().unwrap().objects, original);
    }
    #[test]
    fn keyboard_nudge_respects_text_focus() {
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
        app.selected_object = Some(0);
        let original = app.slide().unwrap().objects[0].rect;
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut output = context.run_ui(
            egui::RawInput {
                events: vec![key(egui::Key::ArrowRight, egui::Modifiers::SHIFT)],
                ..Default::default()
            },
            |ui| app.editor_keyboard(ui.ctx()),
        );
        output.textures_delta.clear();
        assert_eq!(app.slide().unwrap().objects[0].rect.x, original.x + 10.0);
        let before = app.slide().unwrap().objects[0].rect;
        let field_id = egui::Id::new("editor-keyboard-focused-text");
        let mut value = String::from("Text");
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            ui.add(egui::TextEdit::singleline(&mut value).id(field_id));
        });
        output.textures_delta.clear();
        context.memory_mut(|memory| memory.request_focus(field_id));
        let mut output = context.run_ui(
            egui::RawInput {
                events: vec![key(egui::Key::ArrowRight, egui::Modifiers::SHIFT)],
                ..Default::default()
            },
            |ui| {
                ui.add(egui::TextEdit::singleline(&mut value).id(field_id));
                app.editor_keyboard(ui.ctx());
            },
        );
        output.textures_delta.clear();
        assert_eq!(app.slide().unwrap().objects[0].rect, before);
    }
}

#[cfg(test)]
mod multiple_selection_tests {
    use super::*;
    fn slide() -> Slide {
        let mut slide = Slide::text("Slide", "First", "");
        for index in 1..4 {
            let mut object = slide.objects[0].clone();
            object.renew_id();
            object.name = format!("Object {index}");
            object.rect.x = index as f32 * 400.0;
            slide.objects.push(object);
        }
        slide
    }
    #[test]
    fn moving_ordering_and_deleting_a_selection_preserves_internal_order_and_unselected_objects() {
        let mut slide = slide();
        let original = slide.objects.clone();
        let ids = vec![original[1].id.clone(), original[2].id.clone()];
        apply_selection_action(&mut slide, &ids, ObjectAction::Nudge(10.0, -20.0));
        assert_eq!(slide.objects[0], original[0]);
        assert_eq!(slide.objects[3], original[3]);
        assert_eq!(slide.objects[1].rect.x, original[1].rect.x + 10.0);
        assert_eq!(slide.objects[2].rect.y, original[2].rect.y - 20.0);
        apply_selection_action(&mut slide, &ids, ObjectAction::Front);
        assert_eq!(
            slide
                .objects
                .iter()
                .map(|object| object.id.as_str())
                .collect::<Vec<_>>(),
            [
                original[0].id.as_str(),
                original[3].id.as_str(),
                original[1].id.as_str(),
                original[2].id.as_str()
            ]
        );
        apply_selection_action(&mut slide, &ids, ObjectAction::Delete);
        assert_eq!(slide.objects, [original[0].clone(), original[3].clone()]);
    }
    #[test]
    fn distribution_sets_equal_gaps_and_preserves_outer_edges_with_different_object_sizes() {
        let mut slide = slide();
        slide.objects.truncate(3);
        for (object, (x, width)) in
            slide
                .objects
                .iter_mut()
                .zip([(0.0, 100.0), (500.0, 50.0), (1000.0, 200.0)])
        {
            object.rect.x = x;
            object.rect.width = width;
        }
        let ids: Vec<_> = slide
            .objects
            .iter()
            .map(|object| object.id.clone())
            .collect();
        apply_selection_action(&mut slide, &ids, ObjectAction::DistributeHorizontal);
        assert_eq!(slide.objects[0].rect.x, 0.0);
        assert_eq!(slide.objects[1].rect.x, 525.0);
        assert_eq!(slide.objects[2].rect.x, 1000.0);
        let first_gap =
            slide.objects[1].rect.x - slide.objects[0].rect.x - slide.objects[0].rect.width;
        let second_gap =
            slide.objects[2].rect.x - slide.objects[1].rect.x - slide.objects[1].rect.width;
        assert_eq!(first_gap, second_gap);
    }
    #[test]
    fn multi_object_clipboard_uses_fresh_ids_and_one_undo_checkpoint_per_action() {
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
        app.workspace.presentations[app.selected_presentation].slides[app.selected_slide] = slide();
        app.editor_select_index(&context, Some(0), false);
        app.editor_select_index(&context, Some(2), true);
        assert_eq!(app.editor_selection(&context).len(), 2);
        app.editor_copy(&context);
        let original = app.slide().unwrap().objects.clone();
        let selected_slide = app.selected_slide;
        app.editor_paste(&context);
        assert_eq!(app.slide().unwrap().objects.len(), 6);
        assert_eq!(app.editor_selection(&context).len(), 2);
        assert_eq!(app.undo.len(), 1);
        for pasted in &app.slide().unwrap().objects[4..] {
            assert!(original.iter().all(|object| object.id != pasted.id));
        }
        app.undo();
        app.selected_slide = selected_slide;
        assert_eq!(app.slide().unwrap().objects, original);
        app.editor_select_all(&context);
        assert_eq!(app.editor_selection(&context).len(), 4);
        app.editor_selected_action(ObjectAction::Delete, &context);
        assert!(app.slide().unwrap().objects.is_empty());
        assert!(app.selected_object.is_none());
        app.undo();
        app.selected_slide = selected_slide;
        assert_eq!(app.slide().unwrap().objects, original);
    }
    #[test]
    fn selection_does_not_cross_presentations_with_reused_native_slide_and_object_ids() {
        let slide = slide();
        let mut state = ViewState {
            selection_slide: "first::slide".into(),
            inline: Some(slide.objects[0].id.clone()),
            inline_focus: true,
            drag_origins: vec![(slide.objects[0].id.clone(), slide.objects[0].rect)],
            selected_ids: slide
                .objects
                .iter()
                .map(|object| object.id.clone())
                .collect(),
            ..Default::default()
        };
        normalize_selection(&mut state, &slide, "second::slide", Some(0));
        assert_eq!(state.selected_ids, [slide.objects[0].id.clone()]);
        assert!(state.inline.is_none());
        assert!(!state.inline_focus);
        assert!(state.drag_origins.is_empty());
        normalize_selection(&mut state, &slide, "second::slide", None);
        assert!(state.selected_ids.is_empty());
    }
}
