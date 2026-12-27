//! Desktop outline commands. Retain playlist occurrences and do not change the
//! live snapshot when organizing library entries.
use super::*;
use egui::{Response, Ui};
use toolbar::menu::{self, Action};
use toolbar::popovers::{dropdown, row};
impl App {
    pub(super) fn outline_menu(&mut self, button: &Response) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        dropdown(button, 297.).show(|ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(287.);
            if row(ui, tr("New Library", "Новая библиотека"), "", false, true).clicked()
            {
                self.library_create_library();
                ui.close();
            }
            if row(
                ui,
                tr("New Presentation", "Новая презентация"),
                "Ctrl+N",
                false,
                true,
            )
            .clicked()
            {
                self.begin_presentation();
                ui.close();
            }
            if row(ui, tr("New Playlist", "Новый плейлист"), "", false, true).clicked()
            {
                self.library_create_playlist();
                ui.close();
            }
            ui.menu_button(
                tr(
                    "         New Playlist from Template",
                    "         Новый плейлист из шаблона",
                ),
                |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_width(233.);
                    for template in self.ui_state.list_templates.clone() {
                        if row(ui, &template.name, "", false, true).clicked() {
                            self.create_playlist_copy(&template);
                            ui.close();
                        }
                    }
                    if ui
                        .button(tr("Edit Templates…", "Редактировать шаблоны…"))
                        .clicked()
                    {
                        self.ui_state.edit_templates = true;
                        ui.close();
                    }
                },
            );
            ui.separator();
            if row(
                ui,
                tr("Planning Center service…", "Служба Planning Center…"),
                "",
                false,
                true,
            )
            .clicked()
            {
                self.ui_state.views.planning = true;
                ui.close();
            }
            menu::desktop_menu_divider(ui);
        });
    }
    pub(super) fn detail_menu(&mut self, button: &Response, playlist: Option<&Playlist>) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        dropdown(button, 283.).show(|ui| {
            menu::desktop_menu_style(ui);
            ui.set_width(273.);
            let Some(list) = playlist else {
                if row(
                    ui,
                    tr("New Presentation", "Новая презентация"),
                    "Ctrl+N",
                    false,
                    true,
                )
                .clicked()
                {
                    self.begin_presentation();
                    ui.close();
                }
                menu::desktop_menu_divider(ui);
                return;
            };
            if row(ui, tr("New Header", "Новый заголовок"), "", false, true).clicked()
            {
                self.open_playlist_section_editor(&list.id, None, list.presentation_ids.len());
                ui.close();
            }
            for (name, category) in [
                (tr("New Placeholder", "Новый заполнитель"), "Placeholder"),
                (tr("New Cue", "Новый сигнал"), "Cue"),
            ] {
                if row(ui, name, "", false, true).clicked() {
                    let mut slide = Self::empty_slide("", 1920., 1080., 0);
                    slide.objects.clear();
                    self.add_playlist_item(name, category, slide);
                    if category == "Cue" {
                        self.ui_state.views.actions = true;
                    }
                    ui.close();
                }
            }
            ui.separator();
            if row(
                ui,
                tr("New media item…", "Новый медиа-материал…"),
                "",
                false,
                true,
            )
            .clicked()
            {
                ui.close();
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    if let Some(kind) = media::media_kind(&path) {
                        let name = path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        let mut slide = Self::empty_slide("", 1920., 1080., 0);
                        slide.objects.clear();
                        slide.media = Some(MediaAsset {
                            markers: Vec::new(),
                            presentation: Default::default(),
                            id: new_id(),
                            name: name.clone(),
                            path: path.to_string_lossy().into_owned(),
                            kind,
                            looping: false,
                            muted: false,
                        });
                        self.add_playlist_item(&name, "Media", slide);
                    } else {
                        self.notify(
                            tr("Unsupported media", "Формат медиа не поддерживается").into(),
                            true,
                        );
                    }
                }
            }
            if row(
                ui,
                tr("New Presentation", "Новая презентация"),
                "Ctrl+N",
                false,
                true,
            )
            .clicked()
            {
                self.begin_presentation();
                ui.close();
            }
            menu::desktop_menu_divider(ui);
        });
    }
    fn add_playlist_item(&mut self, name: &str, category: &str, slide: Slide) {
        self.checkpoint();
        self.workspace.presentations.push(Presentation {
            id: new_id(),
            name: name.into(),
            category: category.into(),
            slides: vec![slide],
            copyright: Default::default(),
            announcement: false,
            selected_arrangement: None,
            arrangements: vec![],
            source_path: None,
        });
        self.reveal_added_presentation(self.workspace.presentations.len() - 1, true);
        self.show_bible = false;
    }
    fn create_playlist_copy(&mut self, template: &Playlist) {
        let mut copy = template.clone();
        copy.retain_presentations(|id| self.workspace.presentations.iter().any(|p| &p.id == id));
        for section in &mut copy.sections {
            section.id = new_id();
        }
        copy.id = new_id();
        let base = copy.name.clone();
        let mut n = 1;
        while self.workspace.playlists.iter().any(|l| l.name == copy.name) {
            n += 1;
            copy.name = format!("{base} {n}");
        }
        let scope = LibraryScope::Playlist(copy.id.clone());
        self.checkpoint();
        self.workspace.playlists.push(copy.clone());
        self.focus_source(scope.clone());
        self.rename_source(scope, copy.name, true);
    }
    pub(super) fn template_dialog(&mut self, ctx: &egui::Context) {
        if !self.ui_state.edit_templates {
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut open = true;
        let mut remove = None;
        let mut create = None;
        egui::Window::new(tr("Playlist Templates", "Шаблоны плейлистов"))
            .id(egui::Id::new("playlist-templates"))
            .open(&mut open)
            .default_width(390.)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.set_width(390.);
                if self.ui_state.list_templates.is_empty() {
                    ui.label(tr(
                        "Use Save as Playlist Template from a playlist's menu.",
                        "Выберите «Сохранить как шаблон плейлиста» в меню плейлиста.",
                    ));
                }
                egui::ScrollArea::vertical()
                    .max_height(323.)
                    .show(ui, |ui| {
                        for (i, list) in self.ui_state.list_templates.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [235., 22.],
                                    egui::TextEdit::singleline(&mut list.name).char_limit(100),
                                );
                                if ui
                                    .add_enabled(
                                        !list.name.trim().is_empty(),
                                        egui::Button::new(tr("Use", "Создать")),
                                    )
                                    .clicked()
                                {
                                    create = Some(list.clone());
                                }
                                if ui.button(tr("Delete", "Удалить")).clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                    });
            });
        if let Some(i) = remove {
            self.ui_state.list_templates.remove(i);
        }
        if let Some(list) = create {
            self.create_playlist_copy(&list);
            open = false;
        }
        self.ui_state.edit_templates = open;
    }
    pub(super) fn desktop_playlist_commands(
        &mut self,
        ui: &mut Ui,
        playlist: &Playlist,
        index: usize,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        menu::desktop_menu_style(ui);
        ui.set_width(287.);
        let scope = LibraryScope::Playlist(playlist.id.clone());
        if row(ui, tr("Rename", "Переименовать"), "", false, true).clicked() {
            self.rename_source(scope.clone(), playlist.name.clone(), false);
            ui.close();
        }
        if row(
            ui,
            tr(
                "Save as Playlist Template…",
                "Сохранить как шаблон плейлиста…",
            ),
            "",
            false,
            self.ui_state.list_templates.len() < 128,
        )
        .clicked()
        {
            let mut copy = playlist.clone();
            copy.id = new_id();
            self.ui_state.list_templates.push(copy);
            self.ui_state.edit_templates = true;
            ui.close();
        }
        ui.separator();
        if row(ui, tr("Export", "Экспорт"), "", false, true).clicked() {
            self.focus_source(scope.clone());
            self.execute_menu_action(ui.ctx(), Action::ExportPlaylist);
            ui.close();
        }
        if row(
            ui,
            tr("Print…", "Печать…"),
            "Ctrl+P",
            false,
            !playlist.presentation_ids.is_empty(),
        )
        .clicked()
        {
            self.focus_source(scope.clone());
            self.ui_state.views.print.open = true;
            ui.close();
        }
        if row(ui, tr("Duplicate", "Дублировать"), "Ctrl+D", false, true).clicked() {
            self.create_playlist_copy(playlist);
            ui.close();
        }
        if row(ui, tr("Delete", "Удалить"), "Delete", false, true).clicked() {
            self.checkpoint();
            self.workspace.playlists.remove(index);
            if self.ui_state.library_scope == scope {
                self.focus_source(LibraryScope::All);
            }
            ui.close();
        }
        menu::desktop_menu_divider(ui);
    }
    pub(super) fn presentation_commands(
        &mut self,
        ui: &mut Ui,
        index: usize,
        playlist: Option<&Playlist>,
        pos: Option<usize>,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let Some(doc) = self.workspace.presentations.get(index).cloned() else {
            return;
        };
        menu::desktop_menu_style(ui);
        ui.set_width(313.);
        let home = self.workspace.library_of(&doc.id).map(str::to_owned);
        let libraries = std::iter::once((None, "Default".to_string()))
            .chain(
                self.workspace
                    .libraries
                    .iter()
                    .map(|l| (Some(l.id.clone()), l.name.clone())),
            )
            .collect::<Vec<_>>();
        let mut dest = None;
        for duplicate in [true, false] {
            ui.menu_button(
                if duplicate {
                    tr("         Add To", "         Добавить в")
                } else {
                    tr("         Move To", "         Переместить в")
                },
                |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_width(210.);
                    ui.weak(tr("         LIBRARY", "         БИБЛИОТЕКА"));
                    for (key, name) in &libraries {
                        if row(ui, name, "", *key == home, *key != home).clicked() {
                            dest = Some((duplicate, key.clone()));
                            ui.close();
                        }
                    }
                    if duplicate {
                        ui.separator();
                        ui.weak(tr("         PLAYLIST", "         ПЛЕЙЛИСТ"));
                        for list in self.workspace.playlists.clone() {
                            if row(ui, &list.name, "", false, true).clicked() {
                                self.checkpoint();
                                if let Some(target) = self
                                    .workspace
                                    .playlists
                                    .iter_mut()
                                    .find(|v| v.id == list.id)
                                {
                                    target.insert_presentation(
                                        target.presentation_ids.len(),
                                        doc.id.clone(),
                                    );
                                }
                                ui.close();
                            }
                        }
                    }
                    menu::desktop_menu_divider(ui);
                },
            );
        }
        if let Some((duplicate, key)) = dest {
            if duplicate {
                let scope = self.ui_state.library_scope.clone();
                self.ui_state.library_scope = LibraryScope::All;
                self.duplicate_presentation(index);
                self.ui_state.library_scope = scope;
            } else {
                self.checkpoint();
            }
            let target = if duplicate { index + 1 } else { index };
            if let Some(p) = self.workspace.presentations.get(target) {
                let id = p.id.clone();
                if let Err(e) = self.workspace.move_document(&id, key.as_deref()) {
                    self.notify(e, true);
                }
                self.focus_source(self.ui_state.library_scope.clone());
            }
            return;
        }
        ui.menu_button(
            tr("         Arrangement", "         Компоновка"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(220.);
                for (key, title) in std::iter::once((None, tr("Master", "Мастер"))).chain(
                    doc.arrangements
                        .iter()
                        .map(|a| (Some(a.id.clone()), a.name.as_str())),
                ) {
                    if row(ui, title, "", doc.selected_arrangement == key, true).clicked() {
                        self.checkpoint();
                        self.workspace.presentations[index].selected_arrangement = key;
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(tr("Edit…", "Правка…")).clicked() {
                    self.select_document(index);
                    self.show_arrangements = true;
                    ui.close();
                }
            },
        );
        ui.menu_button(
            tr("         Destination", "         Место назначения"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(178.);
                for (on, name) in [
                    (false, tr("Presentation", "Презентация")),
                    (true, tr("Announcements", "Оповещения")),
                ] {
                    if row(ui, name, "", doc.announcement == on, true).clicked() {
                        if on != doc.announcement {
                            self.checkpoint();
                            self.workspace.presentations[index].announcement = on;
                        }
                        ui.close();
                    }
                }
            },
        );
        ui.separator();
        if row(ui, tr("Edit", "Правка"), "", false, true).clicked() {
            self.select_document(index);
            self.mode = Mode::Edit;
            self.show_bible = false;
            ui.close();
        }
        ui.menu_button(
            tr("         Resize", "         Изменить размер"),
            |ui| {
                ui.set_width(240.);
                let mut resized = doc.clone();
                crate::editor::desktop::size_control(ui, &mut resized, 0, true, ru);
                if doc != resized {
                    self.checkpoint();
                    self.workspace.presentations[index] = resized;
                }
            },
        );
        if row(ui, tr("Reflow", "Разбивка"), "", false, true).clicked() {
            self.select_document(index);
            self.mode = Mode::Reflow;
            self.show_bible = false;
            ui.close();
        }
        ui.separator();
        if row(ui, tr("Copy", "Копировать"), "Ctrl+C", false, true).clicked() {
            self.ui_state.copied_document = Some(doc.id.clone());
            ui.close();
        }
        let clipboard = self.ui_state.copied_document.as_ref().and_then(|id| {
            self.workspace
                .presentations
                .iter()
                .position(|p| &p.id == id)
        });
        if row(
            ui,
            tr("Paste", "Вставить"),
            "Ctrl+V",
            false,
            clipboard.is_some(),
        )
        .clicked()
            && let Some(i) = clipboard
        {
            self.duplicate_presentation(i);
            ui.close();
            return;
        }
        if row(ui, tr("Delete", "Удалить"), "Delete", false, true).clicked() {
            if let (Some(l), Some(n)) = (playlist, pos) {
                self.checkpoint();
                if let Some(target) = self.workspace.playlists.iter_mut().find(|p| p.id == l.id) {
                    target.remove_presentation(n);
                }
                self.ui_state.library_occurrence = None;
            } else {
                self.request_remove_presentation(index);
            }
            ui.close();
            return;
        }
        if row(ui, tr("Duplicate", "Дублировать"), "Ctrl+D", false, true).clicked() {
            self.duplicate_presentation(index);
            ui.close();
            return;
        }
        if row(ui, tr("Rename…", "Переименовать…"), "", false, true).clicked() {
            self.open_presentation_properties(index);
            ui.close();
        }
        ui.separator();
        for (title, action) in [
            (
                tr("Export as bundle…", "Экспортировать как пакет…"),
                Action::ExportBundle,
            ),
            (
                tr("Export as images…", "Экспортировать как изображения…"),
                Action::ExportSlides,
            ),
            (
                tr("Export presentation…", "Экспортировать презентацию…"),
                Action::ExportPresentation,
            ),
        ] {
            if row(ui, title, "", false, true).clicked() {
                self.select_document(index);
                self.execute_menu_action(ui.ctx(), action);
                ui.close();
            }
        }
        menu::desktop_menu_divider(ui);
    }
}
