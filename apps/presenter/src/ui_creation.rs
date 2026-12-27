//! File creation, placement and renaming. Library membership is independent of
//! document type (song, announcement, theme) and playlist membership.
use super::*;
use egui::{Align2, Context, Id, Ui, vec2};

pub(crate) struct NewDocument {
    pub name: String,
    pub theme: Option<String>,
    pub size: [u32; 2],
    pub library: Option<String>,
    pub playlist: Option<String>,
    focus: bool,
}
pub(crate) struct Rename {
    pub target: LibraryScope,
    pub value: String,
    focus: bool,
    just_created: bool,
}
fn unique<'a>(name: &str, names: impl Iterator<Item = &'a str>, numbered: bool) -> String {
    let taken = names
        .map(|s| s.trim().to_lowercase())
        .collect::<std::collections::HashSet<_>>();
    if !numbered && !taken.contains(&name.to_lowercase()) {
        return name.to_owned();
    }
    let mut n = if numbered { 1 } else { 2 };
    loop {
        let title = format!("{name} {n}");
        if !taken.contains(&title.to_lowercase()) {
            return title;
        }
        n += 1;
    }
}
pub(crate) fn select_name(ctx: &Context, response: &egui::Response, value: &str) {
    response.request_focus();
    if let Some(mut state) = egui::TextEdit::load_state(ctx, response.id) {
        use egui::text::{CCursor, CCursorRange};
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(value.chars().count()),
        )));
        state.store(ctx, response.id);
    }
}
impl App {
    pub(crate) fn library_create_playlist(&mut self) {
        let title = unique(
            self.tr("New Playlist", "Новый плейлист"),
            self.workspace.playlists.iter().map(|p| p.name.as_str()),
            true,
        );
        let id = new_id();
        self.checkpoint();
        self.workspace.playlists.push(Playlist {
            id: id.clone(),
            name: title.clone(),
            presentation_ids: vec![],
            sections: vec![],
        });
        self.focus_source(LibraryScope::Playlist(id.clone()));
        if self.ui_state.desktop_layout {
            self.rename_source(LibraryScope::Playlist(id), title, true);
        }
    }
    pub(crate) fn library_create_library(&mut self) {
        let title = unique(
            self.tr("New Library", "Новая библиотека"),
            self.workspace.libraries.iter().map(|l| l.name.as_str()),
            false,
        );
        let id = new_id();
        self.checkpoint();
        self.workspace.libraries.push(Library {
            id: id.clone(),
            name: title.clone(),
            presentation_ids: vec![],
        });
        self.focus_source(LibraryScope::Library(id.clone()));
        self.rename_source(LibraryScope::Library(id), title, true);
    }
    pub(crate) fn focus_source(&mut self, scope: LibraryScope) {
        let active = self.selected().map(|p| p.id.as_str());
        let mut occurrence = None;
        let target = match &scope {
            LibraryScope::Playlist(id) => {
                let list = self.workspace.playlists.iter().find(|p| &p.id == id);
                let pos = list
                    .and_then(|l| {
                        l.presentation_ids
                            .iter()
                            .position(|key| Some(key.as_str()) == active)
                    })
                    .unwrap_or(0);
                list.and_then(|l| l.presentation_ids.get(pos))
                    .and_then(|key| {
                        occurrence = Some((id.clone(), pos));
                        self.workspace
                            .presentations
                            .iter()
                            .position(|p| &p.id == key)
                    })
            }
            _ => {
                let accepts = |p: &Presentation| {
                    !(self.ui_state.desktop_layout
                        && matches!(p.category.as_str(), "Theme" | "CCLI" | "Props" | "Mask"))
                        && match &scope {
                            LibraryScope::Library(id) => {
                                self.workspace.library_of(&p.id) == Some(id.as_str())
                            }
                            LibraryScope::Category(name) => &p.category == name,
                            _ => {
                                !self.ui_state.desktop_layout
                                    || self.workspace.library_of(&p.id).is_none()
                            }
                        }
                };
                if self.selected().is_some_and(accepts) {
                    Some(self.selected_presentation)
                } else {
                    self.workspace.presentations.iter().position(accepts)
                }
            }
        };
        let index = target.unwrap_or(self.workspace.presentations.len());
        if index != self.selected_presentation {
            self.select_document(index);
        }
        self.ui_state.grid_scroll_target = occurrence.clone();
        self.ui_state.library_occurrence = occurrence;
        self.ui_state.library_scope = scope;
        self.ui_state.library_outline_open = true;
        self.search.clear();
        if target.is_none() {
            self.mode = Mode::Show;
        }
    }
    pub(crate) fn rename_source(
        &mut self,
        target: LibraryScope,
        value: String,
        just_created: bool,
    ) {
        self.ui_state.rename_source = Some(Rename {
            target,
            value,
            focus: true,
            just_created,
        });
    }
    pub(crate) fn inline_source_name(
        &mut self,
        ui: &mut Ui,
        rect: egui::Rect,
        scope: &LibraryScope,
    ) {
        if !self
            .ui_state
            .rename_source
            .as_ref()
            .is_some_and(|r| &r.target == scope)
        {
            return;
        }
        let mut rename = self.ui_state.rename_source.take().unwrap();
        let rect = egui::Rect::from_min_max(rect.min + vec2(40., 1.), rect.max - vec2(4., 1.));
        let response = ui.put(
            rect,
            egui::TextEdit::singleline(&mut rename.value)
                .font(egui::FontId::proportional(12.))
                .char_limit(160)
                .margin(egui::Margin::symmetric(3, 1))
                .desired_width(rect.width()),
        );
        if rename.focus {
            select_name(ui.ctx(), &response, &rename.value);
            response.scroll_to_me(None);
            rename.focus = false;
        } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            response.surrender_focus();
            return;
        } else if response.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let title = rename.value.trim().to_string();
            let duplicate =
                match scope {
                    LibraryScope::Library(id) => {
                        title.eq_ignore_ascii_case("Default")
                            || self.workspace.libraries.iter().any(|l| {
                                l.id != *id && l.name.to_lowercase() == title.to_lowercase()
                            })
                    }
                    LibraryScope::Playlist(id) => self
                        .workspace
                        .playlists
                        .iter()
                        .any(|p| p.id != *id && p.name.to_lowercase() == title.to_lowercase()),
                    _ => true,
                };
            if title.is_empty() || duplicate {
                self.notify(
                    self.tr(
                        "Choose a unique non-empty name",
                        "Введите непустое, свободное название",
                    )
                    .into(),
                    true,
                );
                rename.focus = true;
            } else {
                if !rename.just_created {
                    self.checkpoint();
                }
                match scope {
                    LibraryScope::Playlist(id) => {
                        if let Some(p) = self.workspace.playlists.iter_mut().find(|p| &p.id == id) {
                            p.name = title;
                        }
                    }
                    LibraryScope::Library(id) => {
                        if let Some(l) = self.workspace.libraries.iter_mut().find(|l| &l.id == id) {
                            l.name = title;
                        }
                    }
                    _ => {}
                }
                self.mark_changed();
                response.surrender_focus();
                return;
            }
        }
        self.ui_state.rename_source = Some(rename);
    }

    pub(crate) fn begin_presentation(&mut self) {
        if !self.ui_state.desktop_layout {
            self.add_presentation();
            return;
        }
        let mut draft = NewDocument {
            name: String::new(),
            theme: None,
            size: [1920, 1080],
            library: None,
            playlist: None,
            focus: true,
        };
        match &self.ui_state.library_scope {
            LibraryScope::Library(id) => draft.library = Some(id.clone()),
            LibraryScope::Playlist(id) => draft.playlist = Some(id.clone()),
            _ => {}
        }
        self.ui_state.new_document = Some(draft);
    }
    fn finish_presentation(&mut self, draft: &NewDocument) -> Result<(), String> {
        if draft.name.trim().is_empty()
            || draft.name.len() > 1024
            || draft.size.iter().any(|d| !(16..=8192).contains(d))
        {
            return Err(self
                .tr("Enter a name and valid size", "Проверьте имя и размер")
                .into());
        }
        let mut slide = Self::empty_slide("", draft.size[0] as f32, draft.size[1] as f32, 0);
        if let Some(theme) = &draft.theme {
            let template = self
                .find_template(theme)
                .ok_or("Choose an existing theme")?;
            slide = crate::features::themed_slide(&slide, &template, true);
        }
        let id = new_id();
        let mut next = self.workspace.clone();
        next.presentations.push(Presentation {
            copyright: Default::default(),
            id: id.clone(),
            name: draft.name.trim().into(),
            category: "Presentation".into(),
            announcement: false,
            slides: vec![slide],
            arrangements: vec![],
            selected_arrangement: None,
            source_path: None,
        });
        next.move_document(&id, draft.library.as_deref())?;
        if let Some(key) = &draft.playlist {
            let list = next
                .playlists
                .iter_mut()
                .find(|p| &p.id == key)
                .ok_or("Select an existing playlist")?;
            list.insert_presentation(list.presentation_ids.len(), id.clone());
        }
        next.validate()?;
        self.checkpoint();
        self.workspace = next;
        self.ui_state.documents.forget_origin();
        self.show_bible = false;
        self.reveal_added_presentation(self.workspace.presentations.len() - 1, false);
        if let Some(key) = &draft.playlist {
            self.focus_source(LibraryScope::Playlist(key.clone()));
        }
        self.mode = Mode::Show;
        Ok(())
    }
    pub(crate) fn creation_dialog(&mut self, ctx: &Context) {
        let Some(mut draft) = self.ui_state.new_document.take() else {
            return;
        };
        let id = Id::new("new-presentation-form");
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut create = false;
        let mut cancel = false;
        let size = (ctx.content_rect().width() - 42.).clamp(220., 378.);
        let panel = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0., 78.)))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(66))
                    .inner_margin(10)
                    .stroke(Stroke::new(1., Color32::from_gray(107))),
            )
            .show(ctx, |ui| {
                ui.set_width(size);
                ui.spacing_mut().item_spacing = vec2(6., 7.);
                ui.spacing_mut().interact_size.y = 22.;
                ui.visuals_mut().extreme_bg_color = Color32::from_gray(34);
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(107);
                let response = ui.add_sized(
                    [size, 22.],
                    egui::TextEdit::singleline(&mut draft.name)
                        .hint_text(tr("File name", "Имя файла"))
                        .char_limit(200),
                );
                if draft.focus {
                    response.request_focus();
                    draft.focus = false;
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    create = true;
                }
                ui.add_space(1.);
                let value = (size - 76.).max(100.);
                let choices = [
                    ([1280, 720], "1280 × 720"),
                    ([1920, 1080], "1920 × 1080"),
                    ([1920, 1200], "1920 × 1200"),
                    ([1024, 768], "1024 × 768"),
                    ([3840, 2160], "3840 × 2160"),
                    ([1080, 1920], "1080 × 1920"),
                ];
                egui::Grid::new("new-presentation-grid")
                    .num_columns(2)
                    .min_col_width(68.)
                    .spacing(vec2(7., 6.))
                    .show(ui, |ui| {
                        ui.label(tr("Theme", "Тема"));
                        let (tile, response) =
                            ui.allocate_exact_size(vec2(106., 54.), Sense::click());
                        let rect = egui::Rect::from_min_size(tile.min, vec2(92., 52.));
                        checkerboard(ui, rect);
                        if let Some(slide) =
                            draft.theme.as_deref().and_then(|id| self.find_template(id))
                        {
                            paint_thumbnail(
                                &mut self.renderer,
                                ui,
                                rect,
                                &slide,
                                &Default::default(),
                            );
                        }
                        ui.painter().rect_stroke(
                            rect,
                            0.,
                            Stroke::new(1., MUTED),
                            egui::StrokeKind::Inside,
                        );
                        Icon::ChevronDown.paint(ui, tile.right_center() - vec2(6., 0.), 11., MUTED);
                        egui::Popup::from_toggle_button_response(&response)
                            .width(394.)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .frame(egui::Frame::popup(ui.style()).fill(DETAIL).inner_margin(10))
                            .show(|ui| self.new_document_theme(ui, &mut draft.theme));
                        ui.end_row();
                        ui.label(tr("Size", "Размер"));
                        egui::ComboBox::from_id_salt("document-size")
                            .width(value)
                            .selected_text(format!("{} × {}", draft.size[0], draft.size[1]))
                            .show_ui(ui, |ui| {
                                for (dims, label) in choices {
                                    ui.selectable_value(&mut draft.size, dims, label);
                                }
                            });
                        ui.end_row();
                        ui.label(tr("Library", "Библиотека"));
                        let library = self
                            .workspace
                            .libraries
                            .iter()
                            .find(|l| Some(&l.id) == draft.library.as_ref())
                            .map_or("Default", |l| l.name.as_str());
                        egui::ComboBox::from_id_salt("doc-lib")
                            .width(value)
                            .selected_text(library)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut draft.library, None, "Default");
                                for lib in &self.workspace.libraries {
                                    ui.selectable_value(
                                        &mut draft.library,
                                        Some(lib.id.clone()),
                                        &lib.name,
                                    );
                                }
                            });
                        ui.end_row();
                        ui.label(tr("Playlist", "Плейлист"));
                        let none = tr("No playlist", "Нет плейлиста");
                        let label = self
                            .workspace
                            .playlists
                            .iter()
                            .find(|p| Some(&p.id) == draft.playlist.as_ref())
                            .map_or(none, |p| p.name.as_str());
                        egui::ComboBox::from_id_salt("doc-playlist")
                            .width(value)
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut draft.playlist, None, none);
                                for list in &self.workspace.playlists {
                                    ui.selectable_value(
                                        &mut draft.playlist,
                                        Some(list.id.clone()),
                                        &list.name,
                                    );
                                }
                            });
                        ui.end_row();
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let button = |name| {
                        egui::Button::new(name)
                            .min_size(vec2(80., 22.))
                            .corner_radius(0.)
                    };
                    if ui
                        .add_enabled(
                            !draft.name.trim().is_empty(),
                            button(tr("Create", "Создать")).stroke(Stroke::new(1., BLUE)),
                        )
                        .clicked()
                    {
                        create = true;
                    }
                    if ui.add(button(tr("Cancel", "Отмена"))).clicked() {
                        cancel = true;
                    }
                });
            });
        if create && !draft.name.trim().is_empty() {
            match self.finish_presentation(&draft) {
                Ok(()) => return,
                Err(error) => self.notify(error, true),
            }
        }
        if !cancel && !panel.should_close() {
            self.ui_state.new_document = Some(draft);
        }
    }
}

impl App {
    /// The desktop chooser opens a document or appends a reference. Neither
    /// operation sends a live take even when the operator double-clicks.
    pub(super) fn desktop_search(&mut self, ctx: &Context) {
        if self.use_tool_viewports(ctx) {
            if !self.ui_state.search_focus
                && ctx.input(|i| {
                    i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|pos| pos.y > 88.)
                })
            {
                self.ui_state.search_open = false;
                self.ui_state.search_query.clear();
                return;
            }
            if !self.tool_window(
                ctx,
                "search",
                self.tr("Search", "Поиск"),
                [264., 424.],
                Self::desktop_search,
            ) {
                self.ui_state.search_open = false;
                self.ui_state.search_query.clear();
                self.ui_state.search_index = 0;
            }
            return;
        }
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let keys = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let add = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        let enter = keys(egui::Key::Enter);
        let up = keys(egui::Key::ArrowUp);
        let down = keys(egui::Key::ArrowDown);
        let mut close = keys(egui::Key::Escape);
        let mut picked = None;
        let mut addition = None;
        let mut integrations = false;
        let mut website = None;
        if self.ui_state.search_focus {
            self.ui_state.search_playlist = match &self.ui_state.library_scope {
                LibraryScope::Playlist(id) => Some(id.clone()),
                _ => self
                    .ui_state
                    .search_playlist
                    .clone()
                    .filter(|id| self.workspace.playlists.iter().any(|p| &p.id == id))
                    .or_else(|| self.workspace.playlists.first().map(|p| p.id.clone())),
            };
        }
        let id = Id::new("quick-library-search");
        let response = egui::Window::new("Library")
            .id(id)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .fill(Color32::from_gray(35))
                    .inner_margin(3)
                    .corner_radius(7),
            )
            .show(ctx, |ui| {
                ui.set_width(254.);
                ui.spacing_mut().item_spacing = vec2(2., 0.);
                ui.horizontal(|ui| {
                    ui.label(Icon::Search.text(19.));
                    let response = ui.add_sized(
                        [222., 26.],
                        egui::TextEdit::singleline(&mut self.ui_state.search_query)
                            .font(egui::FontId::proportional(15.))
                            .frame(egui::Frame::NONE)
                            .hint_text(tr("Library", "Библиотека")),
                    );
                    if self.ui_state.search_focus || up || down {
                        response.request_focus();
                        self.ui_state.search_focus = false;
                    }
                    if response.changed() {
                        self.ui_state.search_index = 0;
                    }
                });
                ui.add(egui::Separator::default().spacing(2.));
                ui.horizontal(|ui| {
                    ui.add_space(72.);
                    for (i, name) in ["Ekkya Studio", "SongSelect", "MultiTracks"]
                        .into_iter()
                        .enumerate()
                    {
                        let (rect, r) = ui.allocate_exact_size(vec2(34., 31.), Sense::click());
                        let color = if self.ui_state.search_provider == i {
                            BLUE
                        } else {
                            MUTED
                        };
                        if i == 0 {
                            crate::brand::mark(ui, rect.shrink(3.), None);
                        } else {
                            (if i == 1 { Icon::Globe } else { Icon::Audio }).paint(
                                ui,
                                rect.center(),
                                24.,
                                color,
                            );
                        }
                        if r.on_hover_text(name).clicked() {
                            self.ui_state.search_provider = i;
                            self.ui_state.search_index = 0;
                        }
                    }
                });
                ui.add(egui::Separator::default().spacing(2.));
                ui.allocate_ui(vec2(254., 329.), |ui| {
                    ui.set_min_height(329.);
                    if self.ui_state.search_provider != 0 {
                        ui.vertical_centered(|ui| {
                            ui.add_space(80.);
                            ui.strong(if self.ui_state.search_provider == 1 {
                                "SongSelect"
                            } else {
                                "MultiTracks"
                            });
                            ui.weak(tr("Provider not connected", "Сервис не подключён"));
                            if ui
                                .button(tr("Sign in on website ↗", "Войти на сайте ↗"))
                                .clicked()
                            {
                                website = Some(if self.ui_state.search_provider == 1 {
                                    "https://songselect.ccli.com/"
                                } else {
                                    "https://www.multitracks.com/"
                                });
                            }
                            integrations = ui.button(tr("Integrations…", "Интеграции…")).clicked();
                        });
                        return;
                    }
                    let words = self.ui_state.search_query.trim().to_lowercase();
                    if words.is_empty() {
                        return;
                    }
                    let words = words.split_whitespace().collect::<Vec<_>>();
                    let mut results = vec![];
                    for (pi, p) in self.workspace.presentations.iter().enumerate() {
                        if matches!(p.category.as_str(), "CCLI" | "Mask" | "Props" | "Theme") {
                            continue;
                        }
                        let title = format!("{} {}", p.name, p.category).to_lowercase();
                        for (si, s) in p.slides.iter().enumerate() {
                            let detail =
                                format!("{} {} {} {}", s.name, s.group, s.notes, s.plain_text())
                                    .to_lowercase();
                            if words
                                .iter()
                                .all(|w| title.contains(w) || detail.contains(w))
                            {
                                results.push((pi, si));
                                break;
                            }
                        }
                    }
                    let idx = self
                        .ui_state
                        .search_index
                        .saturating_add(usize::from(down))
                        .saturating_sub(usize::from(up))
                        .min(results.len().saturating_sub(1));
                    self.ui_state.search_index = idx;
                    if let Some(&(pi, si)) = results.get(idx) {
                        if add {
                            addition = Some(pi);
                        } else if enter {
                            picked = Some((pi, si));
                        }
                    }
                    if results.is_empty() {
                        ui.weak(tr("No results", "Ничего не найдено"));
                    }
                    let mut scroll = egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height(327.);
                    if up || down {
                        scroll = scroll.vertical_scroll_offset((idx as f32 * 24. - 116.).max(0.));
                    }
                    scroll.show_rows(ui, 24., results.len(), |ui, range| {
                        for n in range {
                            let (pi, si) = results[n];
                            let p = &self.workspace.presentations[pi];
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 24.),
                                Sense::click(),
                            );
                            let painter =
                                ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                            if n == idx || r.hovered() {
                                painter.rect_filled(rect, 1., if n == idx { BLUE } else { LINE });
                            }
                            let name = self
                                .workspace
                                .library_of(&p.id)
                                .and_then(|id| {
                                    self.workspace.libraries.iter().find(|item| item.id == id)
                                })
                                .map_or("Default", |item| item.name.as_str());
                            let font = egui::FontId::proportional(12.);
                            let clip = egui::Rect::from_min_max(rect.min, rect.max - vec2(92., 0.));
                            painter.with_clip_rect(clip.intersect(ui.clip_rect())).text(
                                rect.left_center() + vec2(6., 0.),
                                Align2::LEFT_CENTER,
                                &p.name,
                                font.clone(),
                                Color32::WHITE,
                            );
                            painter
                                .with_clip_rect(
                                    egui::Rect::from_min_max(clip.right_top(), rect.max)
                                        .intersect(ui.clip_rect()),
                                )
                                .text(
                                    rect.right_center() - vec2(7., 0.),
                                    Align2::RIGHT_CENTER,
                                    name,
                                    font,
                                    Color32::from_gray(194),
                                );
                            if r.clicked() {
                                self.ui_state.search_index = n;
                            }
                            if r.double_clicked() {
                                picked = Some((pi, si));
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr("Open", "Открыть")).clicked() {
                                    picked = Some((pi, si));
                                    ui.close();
                                }
                                for list in &self.workspace.playlists {
                                    if ui.button(format!("+ {}", list.name)).clicked() {
                                        self.ui_state.search_playlist = Some(list.id.clone());
                                        addition = Some(pi);
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                });
                ui.vertical_centered(|ui| {
                    ui.add_space(1.);
                    ui.label(
                        RichText::new(tr(
                            "[Ctrl+Enter] Add to Playlist   [Enter] Open",
                            "[Ctrl+Enter] Добавить в плейлист  [Enter] Открыть",
                        ))
                        .size(10.)
                        .color(MUTED),
                    );
                    ui.add_space(2.);
                });
            });
        if let Some(url) = website {
            self.open_studio_link(url);
        }
        if integrations {
            self.open_settings_page(settings::SettingsPage::Integrations);
            close = true;
        }
        if let Some(pi) = addition {
            let id = self.workspace.presentations[pi].id.clone();
            if let Some(index) = self
                .workspace
                .playlists
                .iter()
                .position(|l| Some(&l.id) == self.ui_state.search_playlist.as_ref())
            {
                self.checkpoint();
                let list = &mut self.workspace.playlists[index];
                list.insert_presentation(list.presentation_ids.len(), id);
                let name = list.name.clone();
                self.notify(
                    format!(
                        "{}  {name}",
                        tr("Added to playlist", "Добавлено в плейлист")
                    ),
                    false,
                );
            } else {
                self.notify(
                    tr("Create a playlist first", "Сначала создайте плейлист").into(),
                    true,
                );
            }
        }
        if let Some((pi, si)) = picked
            && self.stage_editor_can_leave(ctx)
        {
            self.switch_main_mode(ctx, Mode::Show);
            self.select_document(pi);
            self.selected_slide = si;
            self.mode = Mode::Show;
            self.reveal_current_library();
            let p = &self.workspace.presentations[pi];
            self.ui_state.collapsed_presentations.remove(&p.id);
            self.ui_state.grid_reveal_slide = Some(p.slides[si].id.clone());
            close = true;
        }
        if let Some(response) = response
            && response.response.clicked_elsewhere()
            && !egui::Popup::is_any_open(ctx)
            && ctx.pointer_interact_pos().is_some_and(|p| p.y > 89.)
        {
            close = true;
        }
        if close {
            self.ui_state.search_open = false;
            self.ui_state.search_query.clear();
            self.ui_state.search_index = 0;
        }
    }
}

#[cfg(test)]
mod creation_tests {
    use super::*;
    #[test]
    fn desktop_document_stays_in_its_library_and_playlist_across_reload() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        app.workspace = crate::startup::blank("Blank", "ru");
        app.library_create_library();
        let library = app.workspace.libraries[0].id.clone();
        assert!(app.ui_state.rename_source.take().unwrap().just_created);
        app.begin_presentation();
        let draft = app.ui_state.new_document.take().unwrap();
        assert_eq!(draft.library.as_ref(), Some(&library));
        assert!(app.finish_presentation(&draft).is_err());
        assert!(app.workspace.presentations.is_empty());
        app.library_create_playlist();
        let playlist = app.workspace.playlists.last().unwrap().id.clone();
        assert!(app.ui_state.rename_source.take().unwrap().just_created);
        app.begin_presentation();
        let mut draft = app.ui_state.new_document.take().unwrap();
        assert_eq!(draft.playlist.as_ref(), Some(&playlist));
        draft.library = Some(library);
        draft.name = "  Зал  ".into();
        draft.size = [1280, 720];
        app.finish_presentation(&draft).unwrap();
        app.save();
        let saved = app
            .store
            .as_ref()
            .unwrap()
            .load_workspace()
            .unwrap()
            .unwrap();
        let doc = &saved.presentations[0];
        assert_eq!(doc.name, "Зал");
        assert_eq!(doc.slides[0].transition_ms, 0);
        assert_eq!([doc.slides[0].width, doc.slides[0].height], [1280., 720.]);
        assert_eq!(
            saved.libraries[0].presentation_ids,
            std::slice::from_ref(&doc.id)
        );
        assert_eq!(
            saved.playlists.last().unwrap().presentation_ids,
            std::slice::from_ref(&doc.id)
        );
        assert!(saved.playlists[0].presentation_ids.is_empty());
        assert!(saved.outputs.iter().all(|s| !s.enabled));
        app.add_slide();
        let added = app.slide().unwrap();
        assert_eq!([added.width, added.height], [1280., 720.]);
        assert_eq!(added.transition_ms, 0);
        assert_eq!(added.objects[0].rect, doc.slides[0].objects[0].rect);
    }
}
