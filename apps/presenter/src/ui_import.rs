//! Interactive imports select a library before parsing or copying any assets.
//! Batch/CLI import retains its strict duplicate-identifier policy.
use super::*;
use presenter_compat::{ImportReport, NativeKind};
use std::collections::{HashSet, VecDeque};

#[derive(Default, Clone)]
pub(crate) struct Destination {
    pub library: Option<String>,
    pub playlist: Option<String>,
}

#[derive(Default)]
pub(super) struct PendingImports {
    paths: VecDeque<PathBuf>,
    destination: Destination,
}

impl PendingImports {
    pub(super) fn active(&self) -> bool {
        !self.paths.is_empty()
    }
}
impl Destination {
    pub(crate) fn place(&self, workspace: &mut Workspace, start: usize) -> Result<(), String> {
        for index in start..workspace.presentations.len() {
            let id = workspace.presentations[index].id.clone();
            workspace.move_document(&id, self.library.as_deref())?;
            if let Some(key) = &self.playlist {
                let playlist = workspace
                    .playlists
                    .iter_mut()
                    .find(|p| &p.id == key)
                    .ok_or("Unknown destination playlist")?;
                playlist.insert_presentation(playlist.presentation_ids.len(), id);
            }
        }
        Ok(())
    }
}
impl App {
    pub(crate) fn begin_file_import(&mut self, path: PathBuf) {
        if !self.ui_state.desktop_layout
            || !path
                .extension()
                .and_then(|v| v.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("pro") || ext.eq_ignore_ascii_case("proBundle")
                })
        {
            self.import_path(path);
            return;
        }
        if !self.ui_state.imports.active() {
            let mut destination = Destination::default();
            match &self.ui_state.library_scope {
                LibraryScope::Library(id) => destination.library = Some(id.clone()),
                LibraryScope::Playlist(id) => destination.playlist = Some(id.clone()),
                _ => {}
            }
            self.ui_state.imports.destination = destination;
        }
        self.ui_state.imports.paths.push_back(path);
    }

    pub(crate) fn prepare_interactive_import(
        &self,
        report: &mut ImportReport,
        dest: &Destination,
    ) -> Result<(), String> {
        if report.presentations.len() != 1
            || report.native_documents.len() != 1
            || !report.playlists.is_empty()
            || report.native_documents[0].kind() != NativeKind::Presentation
        {
            // A playlist tree can carry links to other documents. Keep its identities intact.
            return Ok(());
        }
        let p = &mut report.presentations[0];
        let doc = &mut report.native_documents[0];
        let names: HashSet<_> = self
            .workspace
            .presentations
            .iter()
            .filter(|other| self.workspace.library_of(&other.id) == dest.library.as_deref())
            .map(|other| other.name.trim().to_lowercase())
            .collect();
        let base = p.name.trim();
        let mut title = base.to_owned();
        let mut suffix = 1;
        while names.contains(&title.to_lowercase()) {
            title = format!("{base}-{suffix}");
            suffix += 1;
        }
        let conflict = self
            .workspace
            .presentations
            .iter()
            .any(|existing| existing.id == p.id)
            || self
                .store
                .as_ref()
                .map(|s| s.load_native(&p.id))
                .transpose()
                .map_err(|e| e.to_string())?
                .flatten()
                .is_some_and(|bytes| bytes != doc.original_bytes());
        if conflict {
            let copy = doc.independent_copy(&title).map_err(|e| e.to_string())?;
            let fresh = copy.presentation();
            if fresh.slides.len() != p.slides.len() {
                return Err("Inconsistent slide count".into());
            }
            p.id = fresh.id;
            // The projection may have relinked media to a managed folder.
            for (slide, new) in p.slides.iter_mut().zip(fresh.slides) {
                slide.id = new.id;
            }
            *doc = copy;
        }
        p.name = title;
        Ok(())
    }

    pub(super) fn import_destination_dialog(&mut self, ctx: &egui::Context) {
        if !self.ui_state.imports.active() {
            return;
        }
        let mut pending = std::mem::take(&mut self.ui_state.imports);
        let dest = &mut pending.destination;
        let ru = self.workspace.language == "ru";
        let tr = |en, ru_text| if ru { ru_text } else { en };
        let mut accept = false;
        let mut cancel = false;
        let result = egui::Modal::new(egui::Id::new("import-destination"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(Color32::from_gray(68))
                    .corner_radius(7.)
                    .inner_margin(12),
            )
            .show(ctx, |ui| {
                ui.set_width(266.);
                ui.spacing_mut().item_spacing = Vec2::new(7., 8.);
                ui.spacing_mut().interact_size.y = 22.;
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(109);
                ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
                for style in [egui::TextStyle::Button, egui::TextStyle::Body] {
                    ui.style_mut()
                        .text_styles
                        .insert(style, egui::FontId::proportional(12.));
                }
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(tr("Import Presentation", "Импорт презентации"))
                            .size(13.),
                    );
                    ui.add_space(3.);
                    ui.label(tr(
                        "Choose an import destination.",
                        "Выберите место для импорта.",
                    ));
                    if pending.paths.len() > 1 {
                        ui.add(
                            egui::Label::new(
                                pending.paths[0]
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .as_ref(),
                            )
                            .truncate(),
                        );
                    }
                });
                egui::Grid::new("import-selector")
                    .num_columns(2)
                    .spacing([8., 5.])
                    .min_col_width(74.)
                    .show(ui, |ui| {
                        ui.label(tr("Library", "Библиотека"));
                        let library = self
                            .workspace
                            .libraries
                            .iter()
                            .find(|l| Some(&l.id) == dest.library.as_ref())
                            .map_or("Default", |l| l.name.as_str());
                        egui::ComboBox::from_id_salt("import-library")
                            .width(181.)
                            .selected_text(library)
                            .truncate()
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut dest.library, None, "Default");
                                for lib in &self.workspace.libraries {
                                    ui.selectable_value(
                                        &mut dest.library,
                                        Some(lib.id.clone()),
                                        &lib.name,
                                    );
                                }
                            });
                        ui.end_row();
                        ui.label(tr("Playlist", "Плейлист"));
                        let none = tr("None", "Нет");
                        let playlist = self
                            .workspace
                            .playlists
                            .iter()
                            .find(|p| Some(&p.id) == dest.playlist.as_ref())
                            .map_or(none, |p| p.name.as_str());
                        egui::ComboBox::from_id_salt("import-playlist")
                            .width(181.)
                            .selected_text(playlist)
                            .truncate()
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut dest.playlist, None, none);
                                for pl in &self.workspace.playlists {
                                    ui.selectable_value(
                                        &mut dest.playlist,
                                        Some(pl.id.clone()),
                                        &pl.name,
                                    );
                                }
                            });
                        ui.end_row();
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_space(20.);
                    cancel = ui
                        .add_sized([105., 22.], egui::Button::new(tr("Cancel", "Отмена")))
                        .clicked();
                    accept = ui
                        .add_sized(
                            [105., 22.],
                            egui::Button::new("OK")
                                .stroke(Stroke::new(1., Color32::from_rgb(31, 120, 207))),
                        )
                        .clicked();
                });
            });
        if !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            accept = true;
        }
        if cancel || result.should_close() {
            pending.paths.pop_front();
        } else if accept
            && self.stage_editor_can_leave(ctx)
            && let Some(path) = pending.paths.pop_front()
        {
            let count = self.workspace.presentations.len();
            self.import_path_to(path, Some(dest));
            if self.workspace.presentations.len() > count {
                self.ui_state.documents.forget_origin();
                self.switch_main_mode(ctx, Mode::Show);
                if let Some(playlist) = &dest.playlist {
                    self.focus_source(LibraryScope::Playlist(playlist.clone()));
                }
            }
        }
        self.ui_state.imports = pending;
    }
}
