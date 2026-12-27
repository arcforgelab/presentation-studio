//! Local document properties and overlay libraries share the ordinary slide editor.
use super::*;

#[derive(Default)]
pub(crate) struct DocumentToolsState {
    properties: Option<PropertiesDraft>,
    remove_id: Option<String>,
    origin: Option<EditorOrigin>,
    overlay: Option<Layer>,
}
impl DocumentToolsState {
    pub(super) fn forget_origin(&mut self) {
        self.origin = None;
    }
}
struct EditorOrigin {
    document: Option<String>,
    slide: Option<String>,
    selection: slide_selection::SlideSelection,
    occurrence: Option<(String, usize)>,
    playback: Option<(String, usize)>,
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
                self.assign_stage(&output.id, selection);
            }
        }
    }
    pub(super) fn assign_stage(&mut self, output_id: &str, selection: String) {
        if !self
            .workspace
            .outputs
            .iter()
            .any(|o| o.id == output_id && o.role == ScreenRole::Stage)
            || !selection.is_empty()
                && !self
                    .workspace
                    .stage_layouts
                    .iter()
                    .any(|l| l.id == selection)
            || self
                .workspace
                .stage_assignments
                .get(output_id)
                .map(String::as_str)
                .unwrap_or_default()
                == selection
        {
            return;
        }
        let before = self.workspace.clone();
        let was_dirty = self.dirty;
        if selection.is_empty() {
            self.workspace.stage_assignments.remove(output_id);
        } else {
            self.workspace
                .stage_assignments
                .insert(output_id.to_owned(), selection);
        }
        self.dirty = true;
        self.save();
        if self.dirty {
            self.workspace = before;
            self.dirty = was_dirty;
        } else {
            self.undo.push(self.edit_step(before));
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
    pub(crate) fn operator_dialog_open(&self) -> bool {
        self.show_stage_editor || self.other_operator_dialog_open()
    }
    pub(crate) fn other_operator_dialog_open(&self) -> bool {
        self.ui_state.test_patterns_open
            || self.ui_state.export_images.active()
            || self.ui_state.edit_templates
            || self.ui_state.activity.stop_dialog
            || self.ui_state.new_document.is_some()
            || self.ui_state.imports.active()
            || self.ui_state.documents.remove_id.is_some()
            || self.ui_state.cue_dialog.is_some()
            || self.ui_state.rename_source.is_some()
            || self.ui_state.clipboard_import.is_some()
            || self.ui_state.views.has_focus_dialog()
            || self.ui_state.capture.open
            || self.ui_state.section_editor.is_some()
            || self.media_ui.dialog_open()
            || self.ui_state.application_menu_open
            || self.ui_state.search_open
            || self.ui_state.text_tools_open
            || self.ui_state.looks_open
            || self.ui_state.about_open
            || self.ui_state.check_update
            || self.ui_state.help_open
            || self.ui_state.settings.manager
            || self.show_settings
            || self.show_screens
            || self.show_theme_picker
            || self.show_arrangements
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
                object.renew_id();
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
        if let Some(library) = self.workspace.libraries.iter_mut().find(|l| {
            l.presentation_ids
                .contains(&self.workspace.presentations[index].id)
        }) {
            library.presentation_ids.push(copy.id.clone());
        }
        self.workspace.presentations.insert(index + 1, copy);
        self.reveal_added_presentation(index + 1, true);
    }
    pub(crate) fn remove_presentation(&mut self, index: usize) {
        let Some(p) = self.workspace.presentations.get(index) else {
            return;
        };
        let id = p.id.clone();
        self.checkpoint();
        self.workspace.presentations.remove(index);
        for library in &mut self.workspace.libraries {
            library.presentation_ids.retain(|value| value != &id);
        }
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
        self.ui_state.slide_selection.clear();
        self.ui_state.library_occurrence = None;
    }
    pub(crate) fn in_auxiliary_editor(&self) -> bool {
        self.show_stage_editor
            || self.mode == Mode::Edit
                && self.selected().is_some_and(|p| {
                    matches!(p.category.as_str(), "Theme" | "Props" | "Mask" | "CCLI")
                })
    }
    pub(crate) fn remember_main_document(&mut self) {
        if self.ui_state.desktop_layout && self.ui_state.documents.origin.is_none() {
            self.ui_state.documents.origin = Some(EditorOrigin {
                document: self.selected().map(|p| p.id.clone()),
                slide: self.slide().map(|s| s.id.clone()),
                selection: self.ui_state.slide_selection.clone(),
                occurrence: self.ui_state.library_occurrence.clone(),
                playback: self.features.playback_selection.clone(),
            });
        }
    }
    fn restore_main_document(&mut self) {
        let Some(origin) = self.ui_state.documents.origin.take() else {
            return;
        };
        let pi = self
            .workspace
            .presentations
            .iter()
            .position(|p| Some(&p.id) == origin.document.as_ref())
            .unwrap_or(self.workspace.presentations.len());
        self.select_document(pi);
        if let Some(si) = self.selected().and_then(|p| {
            p.slides
                .iter()
                .position(|s| Some(&s.id) == origin.slide.as_ref())
        }) {
            self.selected_slide = si;
            self.ui_state.slide_selection = origin.selection;
            self.features.playback_selection = origin.playback;
            self.ui_state.library_occurrence = origin.occurrence;
        }
    }
    pub(crate) fn is_main_mode(&self, mode: Mode) -> bool {
        self.mode == mode
            && !self.show_bible
            && !(self.ui_state.desktop_layout && self.in_auxiliary_editor())
    }
    pub(crate) fn switch_main_mode(&mut self, ctx: &egui::Context, mode: Mode) {
        if !self.stage_editor_can_leave(ctx) {
            return;
        }
        crate::editor::shapes::cancel(ctx);
        self.show_stage_editor = false;
        self.show_bible = false;
        self.restore_main_document();
        if mode != Mode::Show && self.slide().is_none() {
            if !self.ui_state.desktop_layout {
                self.begin_presentation();
            }
            self.mode = Mode::Show;
            return;
        }
        self.mode = mode;
        if self.ui_state.desktop_layout {
            self.ui_state.search_open = false;
        }
        self.reflow_draft = None;
        self.show_theme_picker = false;
        self.ui_state.text_tools_open = false;
    }
    pub(crate) fn open_bible_view(&mut self, ctx: &egui::Context) {
        if !self.stage_editor_can_leave(ctx) {
            return;
        }
        self.switch_main_mode(ctx, Mode::Show);
        self.ui_state.bible_view.activate();
        self.ui_state.search_open = false;
        self.show_bible = true;
    }
    pub(crate) fn editor_picker(&mut self, ui: &mut egui::Ui) {
        use toolbar::{menu, popovers};
        menu::desktop_menu_style(ui);
        ui.set_width(156.);
        for (kind, en, ru) in [
            ("Stage", "Stage Editor", "Редактор сцены"),
            ("Theme", "Theme Editor", "Редактор тем"),
            ("CCLI", "CCLI Editor", "Редактор CCLI"),
            ("Props", "Overlay Editor", "Редактор оверлеев"),
            ("Mask", "Mask Editor", "Редактор масок"),
        ] {
            let checked = if self.show_stage_editor {
                kind == "Stage"
            } else {
                self.mode == Mode::Edit && self.selected().is_some_and(|p| p.category == kind)
            };
            if popovers::row(ui, self.tr(en, ru), "", checked, true).clicked() {
                ui.close();
                if checked || !self.stage_editor_can_leave(ui.ctx()) {
                    return;
                }
                self.remember_main_document();
                self.show_bible = false;
                self.show_stage_editor = kind == "Stage";
                match kind {
                    "Stage" => {}
                    "Theme" => self.open_theme_editor(),
                    _ => self.open_studio_overlay(kind),
                }
            }
        }
        menu::desktop_menu_divider(ui);
    }
    pub(crate) fn open_theme_editor(&mut self) {
        self.remember_main_document();
        if let Some(index) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.category == "Theme")
        {
            self.select_document(index);
            self.mode = Mode::Edit;
        } else {
            if self.ui_state.desktop_layout {
                self.first_theme_layout();
            } else {
                self.create_document_kind("Theme", self.tr("New theme", "Новая тема"));
            }
        }
    }
    pub(crate) fn create_document_kind(&mut self, category: &str, name: &str) {
        let mut document = Presentation {
            copyright: Default::default(),
            announcement: false,
            id: new_id(),
            name: name.into(),
            category: category.into(),
            slides: vec![Slide::text(name, "", "")],
            arrangements: vec![],
            selected_arrangement: None,
            source_path: None,
        };
        if category == "CCLI" {
            document.slides[0] = presenter_core::copyright_template();
        }
        if matches!(category, "Mask" | "Props") {
            document.slides[0].background = [0, 0, 0, 0];
            document.slides[0].objects.clear();
        }
        self.checkpoint();
        self.workspace.presentations.push(document);
        self.select_document(self.workspace.presentations.len() - 1);
        self.mode = Mode::Edit;
    }
    pub(crate) fn open_studio_overlay(&mut self, category: &str) {
        self.remember_main_document();
        if let Some(i) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.category == category)
        {
            self.select_document(i);
            self.mode = Mode::Edit;
        } else {
            let title = if category == "CCLI" {
                "CCLI"
            } else if category == "Mask" {
                self.tr("Mask", "Маска")
            } else {
                self.tr("Overlay", "Оверлей")
            };
            self.create_document_kind(category, title);
        }
    }
    pub(crate) fn open_overlay_editor(&mut self, layer: Layer) {
        self.ui_state.documents.overlay = Some(layer);
    }
    pub(crate) fn document_tools_dialogs(&mut self, ctx: &egui::Context) {
        self.remove_dialog(ctx);
        self.properties_dialog(ctx);
        self.overlay_library_dialog(ctx);
    }
    pub(super) fn request_remove_presentation(&mut self, index: usize) {
        self.ui_state.documents.remove_id = self
            .workspace
            .presentations
            .get(index)
            .map(|p| p.id.clone());
    }
    fn remove_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.ui_state.documents.remove_id.take() else {
            return;
        };
        let Some(index) = self.workspace.presentations.iter().position(|p| p.id == id) else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let name = &self.workspace.presentations[index].name;
        let mut cancel = false;
        let mut remove = false;
        let modal = egui::Modal::new(egui::Id::new("confirm-remove-presentation"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(Color32::from_gray(68))
                    .corner_radius(7.)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.set_width(330.);
                ui.spacing_mut().item_spacing.y = 11.;
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(109);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(if ru {
                            "Удалить презентацию?"
                        } else {
                            "Delete presentation?"
                        })
                        .size(15.)
                        .strong(),
                    );
                    ui.label(if ru {
                        format!("«{name}» будет удалена из библиотеки и всех плейлистов.")
                    } else {
                        format!("“{name}” will be removed from the library and all playlists.")
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_space(45.);
                    cancel = ui
                        .add_sized(
                            [110., 24.],
                            egui::Button::new(if ru { "Отмена" } else { "Cancel" }),
                        )
                        .clicked();
                    remove = ui
                        .add_sized(
                            [110., 24.],
                            egui::Button::new(if ru { "Удалить" } else { "Delete" }),
                        )
                        .clicked();
                });
            });
        if remove {
            self.remove_presentation(index);
            if self.ui_state.desktop_layout {
                self.focus_source(self.ui_state.library_scope.clone());
            }
        } else if !cancel && !modal.should_close() {
            self.ui_state.documents.remove_id = Some(id);
        }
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
