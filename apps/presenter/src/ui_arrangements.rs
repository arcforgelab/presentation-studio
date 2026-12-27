//! Arrangement editing is a cancellable draft; group references remain consistent.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct Draft {
    original: Presentation,
    edited: Presentation,
    renames: BTreeMap<String, String>,
    error: Option<String>,
}
impl Draft {
    fn new(presentation: &Presentation) -> Self {
        Self {
            original: presentation.clone(),
            edited: presentation.clone(),
            renames: BTreeMap::new(),
            error: None,
        }
    }
    fn groups(&self) -> Vec<String> {
        unique_groups(&self.edited)
    }
    fn rename_group(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        for slide in &mut self.edited.slides {
            if slide.group == old {
                slide.group = new.into();
            }
        }
        for arrangement in &mut self.edited.arrangements {
            for group in &mut arrangement.groups {
                if group == old {
                    *group = new.into();
                }
            }
        }
        self.renames.remove(old);
    }
    fn assign_slide(&mut self, slide_id: &str, group: &str) {
        let Some(slide) = self
            .edited
            .slides
            .iter_mut()
            .find(|slide| slide.id == slide_id)
        else {
            return;
        };
        let old = std::mem::replace(&mut slide.group, group.into());
        // A group is represented by its slides. Retarget references when its last member moves.
        if !self.edited.slides.iter().any(|slide| slide.group == old) {
            for arrangement in &mut self.edited.arrangements {
                for value in &mut arrangement.groups {
                    if *value == old {
                        *value = group.into();
                    }
                }
            }
        }
    }
    fn candidate(&self, current: &Presentation, ru: bool) -> Result<Presentation, String> {
        let tr = |en: &str, ru_text: &str| {
            if ru {
                ru_text.to_owned()
            } else {
                en.to_owned()
            }
        };
        if current.id != self.original.id
            || current.arrangements != self.original.arrangements
            || current.selected_arrangement != self.original.selected_arrangement
            || slide_groups(current) != slide_groups(&self.original)
        {
            return Err(tr(
                "This presentation changed while the editor was open. Cancel and reopen it to keep the latest changes.",
                "Презентация изменилась, пока редактор был открыт. Отмените и откройте его заново, чтобы сохранить последние изменения.",
            ));
        }
        let groups = self.groups();
        for arrangement in &self.edited.arrangements {
            if arrangement.name.trim().is_empty()
                || arrangement.name.len() > 1024
                || arrangement.groups.len() > 10000
            {
                return Err(tr(
                    "An arrangement needs a name and at most 10,000 entries.",
                    "Задайте имя последовательности; допустимо до 10 000 элементов.",
                ));
            }
            if let Some(missing) = arrangement
                .groups
                .iter()
                .find(|group| !groups.contains(group))
            {
                return Err(format!(
                    "{}: {}",
                    tr(
                        "An arrangement refers to a missing group; remove the entry or assign slides to that group",
                        "В последовательности указана отсутствующая группа; уберите элемент или назначьте группе слайды"
                    ),
                    missing
                ));
            }
        }
        let mut result = current.clone();
        result.arrangements = self.edited.arrangements.clone();
        result.selected_arrangement = self.edited.selected_arrangement.clone();
        for slide in &mut result.slides {
            if let Some(edited) = self
                .edited
                .slides
                .iter()
                .find(|edited| edited.id == slide.id)
            {
                slide.group = edited.group.clone();
            }
        }
        Ok(result)
    }
}
fn unique_groups(presentation: &Presentation) -> Vec<String> {
    let mut groups = vec![];
    for slide in &presentation.slides {
        if !groups.contains(&slide.group) {
            groups.push(slide.group.clone());
        }
    }
    groups
}
fn slide_groups(presentation: &Presentation) -> Vec<(&str, &str)> {
    presentation
        .slides
        .iter()
        .map(|slide| (slide.id.as_str(), slide.group.as_str()))
        .collect()
}
impl App {
    pub(super) fn arrangements_window(&mut self, ctx: &egui::Context) {
        if !self.show_arrangements {
            self.features.arrangement_editor = None;
            return;
        }
        let Some(presentation) = self.selected().cloned() else {
            self.show_arrangements = false;
            self.features.arrangement_editor = None;
            return;
        };
        if presentation.category == "Theme" {
            self.show_arrangements = false;
            self.features.arrangement_editor = None;
            self.status = self
                .tr(
                    "Themes cannot contain arrangements. Select a presentation.",
                    "Темы не содержат последовательностей групп. Выберите презентацию.",
                )
                .into();
            return;
        }
        let mut draft = self
            .features
            .arrangement_editor
            .take()
            .filter(|draft| draft.original.id == presentation.id)
            .unwrap_or_else(|| Draft::new(&presentation));
        let ru = self.workspace.language == "ru";
        let tr = |en: &'static str, ru_text: &'static str| if ru { ru_text } else { en };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(tr("Groups & Arrangements", "Группы и последовательности"))
            .id(egui::Id::new("arrangement-editor-window")).open(&mut open).default_size([790.0, 560.0]).min_size([640.0, 420.0])
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Apply", "Применить")).clicked() { apply = true; }
                    if ui.button(tr("Cancel", "Отмена")).clicked() { cancel = true; }
                    ui.separator(); ui.add(egui::Label::new(&presentation.name).truncate());
                });
                if let Some(error) = &draft.error { ui.colored_label(egui::Color32::LIGHT_RED, error); }
                ui.separator();
                egui::ScrollArea::vertical().id_salt("arrangement-editor-scroll").max_height((ui.available_height() - 8.0).max(320.0)).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Arrangement", "Последовательность"));
                        egui::ComboBox::from_id_salt("arrangement-choice").width(245.0).wrap_mode(egui::TextWrapMode::Truncate)
                            .selected_text(draft.edited.arrangements.iter().find(|arrangement| Some(&arrangement.id) == draft.edited.selected_arrangement.as_ref()).map_or(tr("Original order", "Исходный порядок"), |arrangement| arrangement.name.as_str()))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut draft.edited.selected_arrangement, None, tr("Original order", "Исходный порядок"));
                                for arrangement in &draft.edited.arrangements { ui.selectable_value(&mut draft.edited.selected_arrangement, Some(arrangement.id.clone()), &arrangement.name); }
                            });
                        ui.menu_button(tr("Arrangement", "Последовательность"), |ui| {
                            if ui.button(tr("New arrangement", "Новая последовательность")).clicked() {
                                let id = new_id(); draft.edited.arrangements.push(Arrangement { id: id.clone(), name: tr("New arrangement", "Новая последовательность").into(), groups: draft.groups() }); draft.edited.selected_arrangement = Some(id); ui.close();
                            }
                            if ui.add_enabled(draft.edited.selected_arrangement.is_some(), egui::Button::new(tr("Duplicate", "Дублировать"))).clicked()
                                && let Some(mut arrangement) = draft.edited.arrangements.iter().find(|arrangement| Some(&arrangement.id) == draft.edited.selected_arrangement.as_ref()).cloned() {
                                arrangement.id = new_id(); arrangement.name.push_str(tr(" copy", " копия")); draft.edited.selected_arrangement = Some(arrangement.id.clone()); draft.edited.arrangements.push(arrangement); ui.close();
                            }
                            if ui.add_enabled(draft.edited.selected_arrangement.is_some(), egui::Button::new(tr("Delete arrangement", "Удалить последовательность"))).clicked() {
                                draft.edited.arrangements.retain(|arrangement| Some(&arrangement.id) != draft.edited.selected_arrangement.as_ref()); draft.edited.selected_arrangement = None; ui.close();
                            }
                        });
                    });
                    let groups = draft.groups();
                    if let Some(arrangement) = draft.edited.arrangements.iter_mut().find(|arrangement| Some(&arrangement.id) == draft.edited.selected_arrangement.as_ref()) {
                        ui.horizontal(|ui| { ui.label(tr("Name", "Название")); ui.text_edit_singleline(&mut arrangement.name); });
                        let mut action = None;
                        for (index, group) in arrangement.groups.iter().enumerate() {
                            ui.push_id(("arrangement-entry", index), |ui| ui.horizontal(|ui| {
                                let width = (ui.available_width() - 108.0).max(120.0);
                                let label = format!("{} · {}", index + 1, if group.is_empty() { tr("Ungrouped", "Без группы") } else { group });
                                ui.add_sized([width, 24.0], egui::Label::new(label).truncate());
                                if ui.add_enabled(index > 0, egui::Button::new("↑").min_size(egui::vec2(24.0, 24.0))).on_hover_text(tr("Move up", "Переместить выше")).clicked() { action = Some((index, 0)); }
                                if ui.add_enabled(index + 1 < arrangement.groups.len(), egui::Button::new("↓").min_size(egui::vec2(24.0, 24.0))).on_hover_text(tr("Move down", "Переместить ниже")).clicked() { action = Some((index, 1)); }
                                if ui.add(egui::Button::new("×").min_size(egui::vec2(24.0, 24.0))).on_hover_text(tr("Remove entry", "Убрать элемент")).clicked() { action = Some((index, 2)); }
                            }));
                        }
                        if let Some((index, action)) = action { match action { 0 => arrangement.groups.swap(index, index - 1), 1 => arrangement.groups.swap(index, index + 1), _ => { arrangement.groups.remove(index); } } }
                        ui.menu_button(tr("Append group", "Добавить группу"), |ui| {
                            for group in &groups { if ui.button(if group.is_empty() { tr("Ungrouped", "Без группы") } else { group }).clicked() { arrangement.groups.push(group.clone()); ui.close(); } }
                        });
                    } else { ui.small(tr("The original order follows the slides without repeating groups.", "Исходный порядок следует списку слайдов без повторения групп.")); }
                    ui.separator(); ui.strong(tr("Rename groups", "Переименование групп"));
                    ui.small(tr("Rename updates every slide and arrangement reference. An existing name merges the groups.", "Переименование обновляет все слайды и ссылки последовательностей. Существующее имя объединяет группы."));
                    let mut rename = None;
                    for group in &groups {
                        ui.push_id(("group-rename", group), |ui| ui.horizontal(|ui| {
                            ui.add_sized([145.0, 24.0], egui::Label::new(if group.is_empty() { tr("Ungrouped", "Без группы") } else { group }).truncate());
                            let value = draft.renames.entry(group.clone()).or_insert_with(|| group.clone());
                            ui.add(egui::TextEdit::singleline(value).desired_width(240.0));
                            if ui.add_enabled(value != group, egui::Button::new(tr("Rename", "Переименовать"))).clicked() { rename = Some((group.clone(), value.clone())); }
                        }));
                    }
                    if let Some((old, new)) = rename { draft.rename_group(&old, &new); }
                    ui.separator(); ui.strong(tr("Slide groups", "Группы слайдов"));
                    let groups = draft.groups(); let mut assignments = vec![];
                    for slide in &draft.edited.slides {
                        ui.push_id(("slide-group", &slide.id), |ui| ui.horizontal(|ui| {
                            ui.add_sized([245.0, 24.0], egui::Label::new(&slide.name).truncate());
                            let mut group = slide.group.clone();
                            ui.add(egui::TextEdit::singleline(&mut group).desired_width(175.0));
                            egui::ComboBox::from_id_salt("slide-group-value").width(130.0).wrap_mode(egui::TextWrapMode::Truncate).selected_text(if group.is_empty() { tr("Ungrouped", "Без группы") } else { &group }).show_ui(ui, |ui| {
                                ui.selectable_value(&mut group, String::new(), tr("Ungrouped", "Без группы"));
                                for value in groups.iter().filter(|group| !group.is_empty()) { ui.selectable_value(&mut group, value.clone(), value); }
                            });
                            if group != slide.group { assignments.push((slide.id.clone(), group)); }
                        }));
                    }
                    for (slide, group) in assignments { draft.assign_slide(&slide, &group); }
                });
            });
        if apply {
            match self.apply_arrangement_draft(&draft) {
                Ok(()) => open = false,
                Err(error) => draft.error = Some(error),
            }
        }
        self.show_arrangements = open && !cancel;
        if self.show_arrangements {
            self.features.arrangement_editor = Some(draft);
        }
    }
    fn apply_arrangement_draft(&mut self, draft: &Draft) -> Result<(), String> {
        let ru = self.workspace.language == "ru";
        let index = self
            .workspace
            .presentations
            .iter()
            .position(|presentation| presentation.id == draft.original.id)
            .ok_or_else(|| {
                self.tr("The presentation was removed.", "Презентация удалена.")
                    .to_owned()
            })?;
        let candidate = draft.candidate(&self.workspace.presentations[index], ru)?;
        if candidate == self.workspace.presentations[index] {
            return Ok(());
        }
        let mut workspace = self.workspace.clone();
        workspace.presentations[index] = candidate.clone();
        workspace.validate()?;
        self.checkpoint();
        self.workspace.presentations[index] = candidate;
        self.features.playback_selection = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn presentation() -> Presentation {
        Presentation {
            copyright: Default::default(),
            announcement: false,
            id: "presentation".into(),
            name: "Presentation".into(),
            category: "Song".into(),
            slides: vec![
                Slide::text("Verse1", "First", "Verse"),
                Slide::text("Verse2", "Second", "Verse"),
                Slide::text("Chorus", "Third", "Chorus"),
            ],
            arrangements: vec![Arrangement {
                id: "set".into(),
                name: "Set".into(),
                groups: vec!["Verse".into(), "Chorus".into(), "Verse".into()],
            }],
            selected_arrangement: Some("set".into()),
            source_path: None,
        }
    }
    #[test]
    fn rename_updates_all_slides_and_repeated_arrangement_references() {
        let p = presentation();
        let mut draft = Draft::new(&p);
        draft.rename_group("Verse", "Куплет");
        let result = draft.candidate(&p, true).unwrap();
        assert_eq!(result.slides[0].group, "Куплет");
        assert_eq!(result.slides[1].group, "Куплет");
        assert_eq!(
            result.arrangements[0].groups,
            ["Куплет", "Chorus", "Куплет"]
        );
        assert_eq!(p.slides[0].group, "Verse");
    }
    #[test]
    fn last_member_reassignment_retargets_references_and_partial_move_preserves_group() {
        let p = presentation();
        let mut draft = Draft::new(&p);
        draft.assign_slide(&p.slides[0].id, "Chorus");
        assert_eq!(draft.edited.arrangements[0].groups[0], "Verse");
        draft.assign_slide(&p.slides[1].id, "Chorus");
        assert_eq!(
            draft.edited.arrangements[0].groups,
            ["Chorus", "Chorus", "Chorus"]
        );
        draft.candidate(&p, false).unwrap();
    }
    #[test]
    fn stale_group_changes_are_rejected_but_unrelated_text_edits_are_preserved() {
        let p = presentation();
        let mut draft = Draft::new(&p);
        draft.rename_group("Verse", "New verse");
        let mut current = p.clone();
        current.slides[0].notes = "Notes changed elsewhere".into();
        assert_eq!(
            draft.candidate(&current, false).unwrap().slides[0].notes,
            "Notes changed elsewhere"
        );
        current.slides[0].group = "External group".into();
        assert!(draft.candidate(&current, false).is_err());
    }
    #[test]
    fn applying_commits_once_and_cancelled_draft_does_not_change_selection_or_playback() {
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
        app.workspace.presentations = vec![presentation()];
        app.workspace.playlists.clear();
        app.selected_presentation = 0;
        app.features.playback_selection = Some(("presentation".into(), 2));
        let original = app.workspace.presentations[0].clone();
        let mut draft = Draft::new(&original);
        draft.edited.selected_arrangement = None;
        app.show_arrangements = false;
        app.features.arrangement_editor = Some(draft.clone());
        app.arrangements_window(&context);
        assert_eq!(app.workspace.presentations[0], original);
        assert!(app.features.playback_selection.is_some());
        assert!(app.undo.is_empty());
        draft.rename_group("Verse", "Куплет");
        app.apply_arrangement_draft(&draft).unwrap();
        assert_eq!(app.undo.len(), 1);
        assert!(app.features.playback_selection.is_none());
        app.undo();
        assert_eq!(app.workspace.presentations[0], original);
    }
}

#[cfg(test)]
mod dialog_tests {
    use super::*;
    fn draw(context: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 720.0),
                )),
                events,
                ..Default::default()
            },
            |_ui| app.arrangements_window(context),
        );
        output.textures_delta.clear();
        output
    }
    fn find_text(shape: &egui::epaint::Shape, text: &str) -> Option<egui::Pos2> {
        match shape {
            egui::epaint::Shape::Text(shape) if shape.galley.text() == text => {
                Some(shape.pos + shape.galley.rect.center().to_vec2())
            }
            egui::epaint::Shape::Vec(shapes) => {
                shapes.iter().find_map(|shape| find_text(shape, text))
            }
            _ => None,
        }
    }
    #[test]
    fn long_arrangements_fit_720p_and_real_cancel_keeps_original_selection_in_both_languages() {
        for language in ["en", "ru"] {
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
            let p = &mut app.workspace.presentations[app.selected_presentation];
            p.arrangements.push(Arrangement {
                id: "layout-test".into(),
                name: "Очень длинное название последовательности ".repeat(8),
                groups: p
                    .slides
                    .iter()
                    .map(|slide| slide.group.clone())
                    .cycle()
                    .take(30)
                    .collect(),
            });
            p.selected_arrangement = Some("layout-test".into());
            let original = p.clone();
            let mut draft = Draft::new(p);
            draft.edited.selected_arrangement = None;
            app.features.arrangement_editor = Some(draft);
            app.show_arrangements = true;
            for _ in 0..3 {
                let _ = draw(&context, &mut app, vec![]);
            }
            let bounds = context
                .memory(|memory| memory.area_rect(egui::Id::new("arrangement-editor-window")))
                .unwrap();
            assert!(
                bounds.width() <= 1280.0 && bounds.height() <= 720.0,
                "{language}: {bounds:?}"
            );
            let output = draw(&context, &mut app, vec![]);
            let position = output
                .shapes
                .iter()
                .find_map(|shape| {
                    find_text(
                        &shape.shape,
                        if language == "ru" {
                            "Отмена"
                        } else {
                            "Cancel"
                        },
                    )
                })
                .expect("Cancel button visible");
            for pressed in [true, false] {
                let _ = draw(
                    &context,
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert!(!app.show_arrangements);
            assert!(app.features.arrangement_editor.is_none());
            assert_eq!(
                app.workspace.presentations[app.selected_presentation],
                original
            );
            assert!(app.undo.is_empty());
        }
    }
}
