//! Local document properties and overlay libraries share the ordinary slide editor.
use super::*;

#[derive(Default)]
pub(crate) struct DocumentToolsState {
    properties: Option<PropertiesDraft>,
    overlay: Option<Layer>,
}
struct PropertiesDraft {
    id: String,
    name: String,
    category: String,
    error: Option<String>,
}

impl App {
    pub(crate) fn stage_assignment_controls(
        &mut self,
        ui: &mut egui::Ui,
        connection: &client::Connection,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        let outputs: Vec<_> = self
            .workspace
            .outputs
            .iter()
            .filter(|o| o.role == ScreenRole::Stage)
            .cloned()
            .collect();
        for output in outputs {
            ui.label(&output.name);
            let original = self
                .workspace
                .stage_assignments
                .get(&output.id)
                .cloned()
                .unwrap_or_default();
            let mut selection = original.clone();
            ui.add_enabled_ui(connection.connected && self.storage_error.is_none(), |ui| {
                egui::ComboBox::from_id_salt(("show-stage-layout", &output.id))
                    .selected_text(
                        self.workspace
                            .stage_layouts
                            .iter()
                            .find(|l| l.id == selection)
                            .map_or(tr("Default", "Основной"), |l| &l.name),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut selection,
                            String::new(),
                            tr("Default", "Основной"),
                        );
                        for layout in &self.workspace.stage_layouts {
                            ui.selectable_value(&mut selection, layout.id.clone(), &layout.name);
                        }
                    });
            });
            if selection != original {
                let before = self.workspace.clone();
                let was_dirty = self.dirty;
                if selection.is_empty() {
                    self.workspace.stage_assignments.remove(&output.id);
                } else {
                    self.workspace
                        .stage_assignments
                        .insert(output.id.clone(), selection);
                }
                self.dirty = true;
                self.save();
                if self.dirty {
                    self.workspace = before;
                    self.dirty = was_dirty;
                } else {
                    self.undo.push(before);
                    if self.undo.len() > 80 {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                    self.client.command(Command::SetStageLayouts {
                        layouts: self.workspace.stage_layouts.clone(),
                        assignments: self.workspace.stage_assignments.clone(),
                    });
                }
            }
        }
    }
    pub(crate) fn operator_dialog_open(&self) -> bool {
        self.ui_state.test_patterns_open
            || self.ui_state.application_menu_open
            || self.ui_state.search_open
            || self.ui_state.text_tools_open
            || self.ui_state.looks_open
            || self.ui_state.about_open
            || self.ui_state.help_open
            || self.show_settings
            || self.show_screens
            || self.show_stage_editor
            || self.show_theme_picker
            || self.show_arrangements
            || self.show_bible
            || self.show_automation
            || self.show_welcome
            || self.close_failed
            || self.features.show_sources
            || self.features.show_import_report
            || self.features.timer_editor.is_some()
            || self.features.playlist_editor.is_some()
            || self.ui_state.documents.properties.is_some()
            || self.ui_state.documents.overlay.is_some()
    }
    pub(crate) fn open_presentation_properties(&mut self, index: usize) {
        if let Some(p) = self.workspace.presentations.get(index) {
            self.ui_state.documents.properties = Some(PropertiesDraft {
                id: p.id.clone(),
                name: p.name.clone(),
                category: p.category.clone(),
                error: None,
            });
        }
    }
    pub(crate) fn duplicate_presentation(&mut self, index: usize) {
        let Some(mut copy) = self.workspace.presentations.get(index).cloned() else {
            return;
        };
        copy.id = new_id();
        copy.name = format!("{} {}", copy.name, self.tr("Copy", "— копия"));
        copy.source_path = None;
        for slide in &mut copy.slides {
            slide.id = new_id();
            for object in &mut slide.objects {
                object.id = new_id();
            }
        }
        for arrangement in &mut copy.arrangements {
            let id = new_id();
            if copy.selected_arrangement.as_ref() == Some(&arrangement.id) {
                copy.selected_arrangement = Some(id.clone());
            }
            arrangement.id = id;
        }
        self.checkpoint();
        self.workspace.presentations.insert(index + 1, copy);
        self.select_document(index + 1);
    }
    pub(crate) fn remove_presentation(&mut self, index: usize) {
        let Some(p) = self.workspace.presentations.get(index) else {
            return;
        };
        let id = p.id.clone();
        self.checkpoint();
        self.workspace.presentations.remove(index);
        for playlist in &mut self.workspace.playlists {
            playlist.retain_presentations(|value| value != &id);
        }
        self.select_document(index.min(self.workspace.presentations.len().saturating_sub(1)));
        // Retained native envelopes remain in the store for undo/recovery.
    }
    pub(crate) fn select_document(&mut self, index: usize) {
        self.selected_presentation = index;
        self.selected_slide = 0;
        self.selected_object = None;
        self.reflow_draft = None;
        self.features.playback_selection = None;
        self.ui_state.library_occurrence = None;
    }
    pub(crate) fn open_theme_editor(&mut self) {
        if let Some(index) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.category == "Theme")
        {
            self.select_document(index);
            self.mode = Mode::Edit;
        } else {
            self.create_document_kind("Theme", self.tr("New theme", "Новая тема"));
        }
    }
    fn create_document_kind(&mut self, category: &str, name: &str) {
        let mut document = Presentation {
            id: new_id(),
            name: name.into(),
            category: category.into(),
            slides: vec![Slide::text(name, "", "")],
            arrangements: vec![],
            selected_arrangement: None,
            source_path: None,
        };
        if category == "Mask" {
            document.slides[0].background = [0, 0, 0, 0];
            document.slides[0].objects.clear();
        }
        self.checkpoint();
        self.workspace.presentations.push(document);
        self.select_document(self.workspace.presentations.len() - 1);
        self.mode = Mode::Edit;
    }
    pub(crate) fn open_overlay_editor(&mut self, layer: Layer) {
        self.ui_state.documents.overlay = Some(layer);
    }
    pub(crate) fn document_tools_dialogs(&mut self, ctx: &egui::Context) {
        self.properties_dialog(ctx);
        self.overlay_library_dialog(ctx);
    }
    fn properties_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.ui_state.documents.properties.take() else {
            return;
        };
        let Some(index) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.id == draft.id)
        else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(tr("Presentation Properties", "Свойства презентации"))
            .id(egui::Id::new("presentation-properties"))
            .open(&mut open).collapsible(false).resizable(false).default_width(440.)
            .show(ctx, |ui| {
                egui::Grid::new("document-properties-grid").num_columns(2).spacing([16.,10.]).show(ui, |ui| {
                    ui.label(tr("Name", "Название")); ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(300.)); ui.end_row();
                    ui.label(tr("Library", "Библиотека")); ui.add(egui::TextEdit::singleline(&mut draft.category).desired_width(300.)); ui.end_row();
                    ui.label(tr("Slides", "Слайды")); ui.label(self.workspace.presentations[index].slides.len().to_string()); ui.end_row();
                });
                if self.native.contains_key(&draft.id) {
                    ui.add_space(8.);
                    ui.small(tr("The original import is retained. Export checks which changes can be preserved.", "Исходный импорт сохранён. При экспорте проверяется возможность переноса изменений."));
                }
                if let Some(error) = &draft.error { ui.colored_label(Color32::LIGHT_RED, error); }
                ui.separator();
                ui.horizontal(|ui| {
                    apply = ui.button(tr("Apply", "Применить")).clicked();
                    cancel = ui.button(tr("Cancel", "Отмена")).clicked();
                });
            });
        if apply {
            if draft.name.trim().is_empty()
                || draft.name.len() > 1024
                || draft.category.len() > 1024
            {
                draft.error = Some(
                    tr(
                        "Enter a name of up to 1024 bytes.",
                        "Укажите название длиной до 1024 байт.",
                    )
                    .into(),
                );
            } else {
                let p = &self.workspace.presentations[index];
                if p.name != draft.name.trim() || p.category != draft.category.trim() {
                    self.checkpoint();
                    let p = &mut self.workspace.presentations[index];
                    p.name = draft.name.trim().into();
                    p.category = draft.category.trim().into();
                }
                open = false;
            }
        }
        if open && !cancel {
            self.ui_state.documents.properties = Some(draft);
        }
    }
    fn overlay_library_dialog(&mut self, ctx: &egui::Context) {
        let Some(layer) = self.ui_state.documents.overlay else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |en, russian| if ru { russian } else { en };
        let (category, title) = match layer {
            Layer::Mask => ("Mask", tr("Masks Editor", "Редактор масок")),
            Layer::Announcements => ("Announcements", tr("Announcements", "Объявления")),
            _ => ("Props", tr("Props Editor", "Редактор объектов")),
        };
        let live = self.client.snapshot();
        let documents: Vec<_> = self
            .workspace
            .presentations
            .iter()
            .enumerate()
            .filter(|(_, p)| p.category == category)
            .map(|(i, p)| (i, p.clone()))
            .collect();
        let mut open = true;
        let mut edit = None;
        let mut create = false;
        egui::Window::new(title)
            .id(egui::Id::new("overlay-library"))
            .open(&mut open)
            .default_size([760., 500.])
            .max_size(ctx.content_rect().size() - Vec2::splat(32.))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    create = ui.button(tr("New", "Создать")).clicked();
                    if ui
                        .add_enabled(
                            live.connected,
                            egui::Button::new(tr("Clear layer", "Очистить слой")),
                        )
                        .clicked()
                    {
                        self.client.command(Command::Clear { layer: Some(layer) });
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (index, p) in &documents {
                            ui.strong(&p.name);
                            for slide in &p.slides {
                                ui.horizontal(|ui| {
                                    let (rect, response) = ui
                                        .allocate_exact_size(Vec2::new(150., 84.), Sense::click());
                                    checkerboard(ui, rect);
                                    paint_thumbnail(
                                        &mut self.renderer,
                                        ui,
                                        rect,
                                        slide,
                                        &RenderOptions::default(),
                                    );
                                    let showing =
                                        live.state.overlays.get(&layer).is_some_and(|slides| {
                                            slides.iter().any(|s| s.id == slide.id)
                                        });
                                    if showing {
                                        ui.painter().rect_stroke(
                                            rect,
                                            0.,
                                            Stroke::new(2., GREEN),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if response.double_clicked() {
                                        edit = Some((*index, slide.id.clone()));
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(&slide.name);
                                        if ui.button(tr("Edit…", "Редактировать…")).clicked()
                                        {
                                            edit = Some((*index, slide.id.clone()));
                                        }
                                        if ui
                                            .add_enabled(
                                                live.connected,
                                                egui::Button::new(if showing {
                                                    tr("Hide", "Скрыть")
                                                } else {
                                                    tr("Show", "Показать")
                                                }),
                                            )
                                            .clicked()
                                        {
                                            let mut slides = live
                                                .state
                                                .overlays
                                                .get(&layer)
                                                .cloned()
                                                .unwrap_or_default();
                                            if showing {
                                                slides.retain(|s| s.id != slide.id);
                                            } else {
                                                slides.push(slide.clone());
                                            }
                                            self.client
                                                .command(Command::SetOverlay { layer, slides });
                                        }
                                    });
                                });
                            }
                            ui.separator();
                        }
                        if documents.is_empty() {
                            ui.label(tr(
                                "Create an item, then edit its text, images and shapes.",
                                "Создайте элемент и настройте его текст, изображения и фигуры.",
                            ));
                        }
                    });
            });
        if create {
            self.create_document_kind(category, title);
            open = false;
        }
        if let Some((index, id)) = edit {
            self.select_document(index);
            self.selected_slide = self.workspace.presentations[index]
                .slides
                .iter()
                .position(|s| s.id == id)
                .unwrap_or(0);
            self.mode = Mode::Edit;
            open = false;
        }
        self.ui_state.documents.overlay = open.then_some(layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicated_document_remaps_identity_and_arrangements_and_undo_restores() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        app.workspace.presentations[0].arrangements = vec![Arrangement {
            id: "arr".into(),
            name: "Order".into(),
            groups: vec![],
        }];
        app.workspace.presentations[0].selected_arrangement = Some("arr".into());
        let before = serde_json::to_value(&app.workspace).unwrap();
        app.duplicate_presentation(0);
        let (first, copy) = (
            &app.workspace.presentations[0],
            &app.workspace.presentations[1],
        );
        assert_ne!(first.id, copy.id);
        assert_ne!(first.slides[0].id, copy.slides[0].id);
        assert_eq!(
            copy.selected_arrangement.as_ref(),
            Some(&copy.arrangements[0].id)
        );
        app.undo();
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    }
    #[test]
    fn deletion_updates_repeated_playlist_references_and_header_boundaries_and_is_undoable() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        let id = app.workspace.presentations[0].id.clone();
        app.workspace.playlists[0].presentation_ids = vec![
            id.clone(),
            id.clone(),
            app.workspace.presentations[1].id.clone(),
        ];
        app.workspace.playlists[0].sections = vec![PlaylistSection {
            id: new_id(),
            name: "Tail".into(),
            color: [0; 4],
            before_index: 3,
        }];
        let before = serde_json::to_value(&app.workspace).unwrap();
        app.remove_presentation(0);
        assert!(!app.workspace.playlists[0].presentation_ids.contains(&id));
        assert_eq!(app.workspace.playlists[0].sections[0].before_index, 1);
        app.workspace.validate().unwrap();
        app.undo();
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    }
}
