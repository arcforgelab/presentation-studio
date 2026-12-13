//! Library outline/detail controls, using the native reference's 172 pt column.
use super::*;

const ROW_HEIGHT: f32 = 22.0;
const SOURCE: Color32 = Color32::from_rgb(70, 70, 70);
const SELECTED_DETAIL: Color32 = Color32::from_rgb(36, 87, 202);

fn line_text(ui: &egui::Ui, rect: egui::Rect, text: &str, size: f32, color: Color32, strong: bool) {
    let mut format = egui::TextFormat {
        font_id: egui::FontId::proportional(size),
        color,
        ..Default::default()
    };
    if strong {
        format.font_id.family = egui::FontFamily::Name("studio-ui-bold".into());
    }
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = rect.width().max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().with_clip_rect(rect).galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

fn small_button(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: &str,
    icon: Icon,
    label: &str,
) -> egui::Response {
    let response = ui.interact(rect, ui.id().with(id), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 2.0, Color32::from_white_alpha(14));
    }
    icon.paint(ui, rect.center(), 15.0, MUTED);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_text(label)
}

fn source_row(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    selected: bool,
    playlist: bool,
) -> egui::Response {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let response = ui.interact(rect, ui.id().with(("source-row", id)), Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(2.0, 1.0)),
            2.0,
            if selected {
                Color32::from_gray(90)
            } else {
                Color32::from_white_alpha(10)
            },
        );
        if selected {
            ui.painter().rect_stroke(
                rect.shrink2(Vec2::new(2.0, 1.0)),
                2.0,
                Stroke::new(1.0, Color32::from_gray(137)),
                egui::StrokeKind::Inside,
            );
        }
    }
    let icon =
        egui::Rect::from_center_size(rect.left_center() + Vec2::new(31.0, 0.0), Vec2::splat(15.0));
    ui.painter().rect_filled(
        icon,
        3.0,
        if playlist {
            Color32::from_rgb(85, 174, 220)
        } else {
            ORANGE
        },
    );
    (if playlist {
        Icon::Playlist
    } else {
        Icon::Library
    })
    .paint(ui, icon.center(), 13.0, Color32::WHITE);
    line_text(
        ui,
        egui::Rect::from_min_max(
            rect.min + Vec2::new(46.0, 0.0),
            rect.max - Vec2::new(3.0, 0.0),
        ),
        label,
        12.0,
        Color32::from_gray(225),
        false,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    response.on_hover_text(label)
}

fn presentation_text_rects(
    ui: &egui::Ui,
    rect: egui::Rect,
    name: &str,
    library: &str,
) -> (egui::Rect, Option<egui::Rect>) {
    let left = rect.left() + 27.;
    let right = rect.right() - 3.;
    let available = (right - left).max(0.);
    if library.is_empty() {
        return (
            egui::Rect::from_min_max(
                egui::pos2(left, rect.top()),
                egui::pos2(right, rect.bottom()),
            ),
            None,
        );
    }
    let measure = |text: &str, size| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), MUTED)
            .size()
            .x
    };
    // Long presentation names have priority; the category can shrink to an
    // ellipsis, while short titles still leave enough room for the full category.
    let category = measure(library, 11.5)
        .min(65.)
        .min((available - measure(name, 12.) - 4.).max(12.))
        .min(available * 0.45);
    let secondary = egui::Rect::from_min_max(
        egui::pos2(right - category, rect.top()),
        egui::pos2(right, rect.bottom()),
    );
    let primary = egui::Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2((secondary.left() - 3.).max(left), rect.bottom()),
    );
    (primary, Some(secondary))
}

fn presentation_row(
    ui: &mut egui::Ui,
    name: &str,
    library: &str,
    selected: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            0.0,
            if selected {
                SELECTED_DETAIL
            } else {
                Color32::from_white_alpha(8)
            },
        );
    }
    Icon::Slide.paint(
        ui,
        rect.left_center() + Vec2::new(13.0, 0.0),
        15.0,
        if selected { Color32::WHITE } else { MUTED },
    );
    let (primary, secondary) = presentation_text_rects(ui, rect, name, library);
    line_text(ui, primary, name, 12.0, Color32::from_gray(225), false);
    if let Some(secondary) = secondary {
        line_text(ui, secondary, library, 11.5, MUTED, false);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, name)
    });
    response.on_hover_text(if library.is_empty() {
        name.to_owned()
    } else {
        format!("{name}\n{library}")
    })
}

fn section_row(ui: &mut egui::Ui, section: &PlaylistSection) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 23.0), Sense::click());
    let amount = 0.2 * f32::from(section.color[3]) / 255.0;
    let component = |value| (47.0 + (f32::from(value) - 47.0) * amount).round() as u8;
    ui.painter().rect_filled(
        rect,
        0.0,
        Color32::from_rgb(
            component(section.color[0]),
            component(section.color[1]),
            component(section.color[2]),
        ),
    );
    line_text(
        ui,
        rect.shrink2(Vec2::new(4.0, 0.0)),
        &section.name,
        12.0,
        Color32::from_gray(235),
        true,
    );
    response.on_hover_text(&section.name)
}

enum Entry {
    Section(PlaylistSection),
    Presentation(usize, Option<usize>),
}

impl App {
    fn library_create_playlist(&mut self) {
        self.checkpoint();
        let id = new_id();
        self.workspace.playlists.push(Playlist {
            id: id.clone(),
            name: self.tr("New playlist", "Новый плейлист").into(),
            presentation_ids: vec![],
            sections: vec![],
        });
        self.ui_state.library_scope = LibraryScope::Playlist(id);
        self.ui_state.library_occurrence = None;
    }

    pub(crate) fn sidebar(&mut self, root: &mut egui::Ui) {
        let panel = egui::Panel::left("library_sidebar")
            .default_size(self.ui_state.library_width)
            .resizable(true)
            .min_size(150.0)
            .max_size(360.0)
            .frame(egui::Frame::new().fill(DETAIL))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                egui::Panel::bottom("library_filter")
                    .exact_size(24.0)
                    .frame(egui::Frame::new().fill(DETAIL))
                    .show(ui, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 24.0),
                            Sense::hover(),
                        );
                        let field = rect.shrink2(Vec2::new(4.0, 2.0));
                        ui.painter().rect_filled(field, 5.0, Color32::from_gray(65));
                        ui.painter().rect_stroke(
                            field,
                            5.0,
                            Stroke::new(1.0, Color32::from_gray(82)),
                            egui::StrokeKind::Inside,
                        );
                        Icon::Filter.paint(
                            ui,
                            field.left_center() + Vec2::new(10.0, 0.0),
                            14.0,
                            MUTED,
                        );
                        let hint = self.tr("Filter", "Фильтр");
                        ui.put(
                            egui::Rect::from_min_max(
                                field.min + Vec2::new(21.0, 0.0),
                                field.max - Vec2::new(2.0, 0.0),
                            ),
                            egui::TextEdit::singleline(&mut self.search)
                                .frame(egui::Frame::NONE)
                                .hint_text(hint)
                                .desired_width(f32::INFINITY),
                        );
                    });
                let full_height = ui.available_height();
                let outline_height = if self.ui_state.library_outline_open {
                    (full_height * self.ui_state.outline_fraction)
                        .clamp(125.0, (full_height - 90.0).max(125.0))
                } else {
                    18.0
                };
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), outline_height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let (background, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), outline_height),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(background, 0.0, SOURCE);
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(background)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                            |ui| {
                                let (title, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 18.0),
                                    Sense::hover(),
                                );
                                line_text(
                                    ui,
                                    egui::Rect::from_min_max(
                                        title.min + Vec2::new(7.0, 0.0),
                                        title.max - Vec2::new(49.0, 0.0),
                                    ),
                                    self.tr("LIBRARY", "БИБЛИОТЕКА"),
                                    10.5,
                                    MUTED,
                                    true,
                                );
                                let plus = small_button(
                                    ui,
                                    egui::Rect::from_center_size(
                                        title.right_center() - Vec2::new(38.0, 0.0),
                                        Vec2::splat(20.0),
                                    ),
                                    "library-plus",
                                    Icon::Plus,
                                    self.tr("Add", "Добавить"),
                                );
                                egui::Popup::menu(&plus).show(|ui| {
                                    if ui
                                        .button(self.tr("New presentation", "Новая презентация"))
                                        .clicked()
                                    {
                                        self.add_presentation();
                                        ui.close();
                                    }
                                    if ui
                                        .button(self.tr("New playlist", "Новый плейлист"))
                                        .clicked()
                                    {
                                        self.library_create_playlist();
                                        ui.close();
                                    }
                                });
                                if small_button(
                                    ui,
                                    egui::Rect::from_center_size(
                                        title.right_center() - Vec2::new(13.0, 0.0),
                                        Vec2::splat(22.0),
                                    ),
                                    "library-collapse",
                                    if self.ui_state.library_outline_open {
                                        Icon::ChevronUp
                                    } else {
                                        Icon::ChevronDown
                                    },
                                    self.tr("Show / hide sources", "Показать / скрыть источники"),
                                )
                                .clicked()
                                {
                                    self.ui_state.library_outline_open =
                                        !self.ui_state.library_outline_open;
                                }
                                if !self.ui_state.library_outline_open {
                                    return;
                                }
                                egui::ScrollArea::vertical()
                                    .id_salt("library_outline")
                                    .auto_shrink([false, false])
                                    .max_height((outline_height - 18.0).max(1.0))
                                    .show(ui, |ui| {
                                        let categories: std::collections::BTreeSet<_> = self
                                            .workspace
                                            .presentations
                                            .iter()
                                            .map(|p| p.category.clone())
                                            .filter(|category| {
                                                !category.is_empty() && category != "Default"
                                            })
                                            .collect();
                                        for category in categories {
                                            if source_row(
                                                ui,
                                                &category,
                                                &category,
                                                self.ui_state.library_scope
                                                    == LibraryScope::Category(category.clone()),
                                                false,
                                            )
                                            .clicked()
                                            {
                                                self.ui_state.library_scope =
                                                    LibraryScope::Category(category);
                                                self.ui_state.library_occurrence = None;
                                            }
                                        }
                                        if source_row(
                                            ui,
                                            "default-library",
                                            self.tr("Default", "Основная"),
                                            self.ui_state.library_scope == LibraryScope::All,
                                            false,
                                        )
                                        .clicked()
                                        {
                                            self.ui_state.library_scope = LibraryScope::All;
                                            self.ui_state.library_occurrence = None;
                                        }
                                        let (heading, heading_response) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), 18.0),
                                            Sense::click(),
                                        );
                                        line_text(
                                            ui,
                                            heading.shrink2(Vec2::new(7.0, 0.0)),
                                            self.tr("PLAYLIST", "ПЛЕЙЛИСТЫ"),
                                            10.5,
                                            MUTED,
                                            true,
                                        );
                                        heading_response.context_menu(|ui| {
                                            if ui
                                                .button(self.tr("New playlist", "Новый плейлист"))
                                                .clicked()
                                            {
                                                self.library_create_playlist();
                                                ui.close();
                                            }
                                        });
                                        for playlist in self.workspace.playlists.clone() {
                                            let response = source_row(
                                                ui,
                                                &playlist.id,
                                                &playlist.name,
                                                self.ui_state.library_scope
                                                    == LibraryScope::Playlist(playlist.id.clone()),
                                                true,
                                            );
                                            if response.clicked() {
                                                self.ui_state.library_scope =
                                                    LibraryScope::Playlist(playlist.id.clone());
                                                self.ui_state.library_occurrence = None;
                                            }
                                            response.context_menu(|ui| {
                                                self.library_playlist_context(ui, &playlist)
                                            });
                                        }
                                    });
                            },
                        );
                    },
                );
                let (split, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::drag());
                ui.painter().rect_filled(split, 0.0, Color32::from_gray(14));
                if response.dragged() {
                    self.ui_state.outline_fraction = (self.ui_state.outline_fraction
                        + ui.input(|input| input.pointer.delta().y) / full_height.max(1.0))
                    .clamp(0.15, 0.75);
                }
                let scope = self.ui_state.library_scope.clone();
                let playlist = if let LibraryScope::Playlist(id) = &scope {
                    self.workspace
                        .playlists
                        .iter()
                        .find(|p| &p.id == id)
                        .cloned()
                } else {
                    None
                };
                let query = self.search.to_lowercase();
                let matches = |presentation: &Presentation| {
                    query.is_empty()
                        || presentation.name.to_lowercase().contains(&query)
                        || presentation
                            .slides
                            .iter()
                            .any(|slide| slide.plain_text().to_lowercase().contains(&query))
                };
                let mut entries = vec![];
                if let Some(playlist) = &playlist {
                    for position in 0..=playlist.presentation_ids.len() {
                        entries.extend(
                            playlist
                                .sections
                                .iter()
                                .filter(|section| section.before_index == position)
                                .cloned()
                                .map(Entry::Section),
                        );
                        if let Some(id) = playlist.presentation_ids.get(position)
                            && let Some((index, p)) = self
                                .workspace
                                .presentations
                                .iter()
                                .enumerate()
                                .find(|(_, p)| &p.id == id)
                            && matches(p)
                        {
                            entries.push(Entry::Presentation(index, Some(position)));
                        }
                    }
                } else {
                    for (index, presentation) in self.workspace.presentations.iter().enumerate() {
                        if matches(presentation)
                            && match &scope {
                                LibraryScope::Category(category) => {
                                    &presentation.category == category
                                }
                                _ => true,
                            }
                        {
                            entries.push(Entry::Presentation(index, None));
                        }
                    }
                }
                let count = entries.len();
                let (header, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.0), Sense::hover());
                ui.painter()
                    .rect_filled(header, 0.0, Color32::from_gray(35));
                line_text(
                    ui,
                    egui::Rect::from_min_max(
                        header.min + Vec2::new(7.0, 0.0),
                        header.max - Vec2::new(25.0, 0.0),
                    ),
                    &format!("{count} {}", self.tr("ITEMS", "ЭЛЕМЕНТОВ")),
                    10.0,
                    Color32::from_gray(215),
                    false,
                );
                if small_button(
                    ui,
                    egui::Rect::from_center_size(
                        header.right_center() - Vec2::new(13.0, 0.0),
                        Vec2::splat(22.0),
                    ),
                    "presentation-plus",
                    Icon::Plus,
                    self.tr("New presentation", "Новая презентация"),
                )
                .clicked()
                {
                    self.add_presentation();
                }
                let selected_occurrence = playlist.as_ref().and_then(|playlist| {
                    self.ui_state
                        .library_occurrence
                        .as_ref()
                        .filter(|(id, position)| {
                            id == &playlist.id
                                && playlist
                                    .presentation_ids
                                    .get(*position)
                                    .is_some_and(|id| self.selected().is_some_and(|p| &p.id == id))
                        })
                        .map(|(_, position)| *position)
                        .or_else(|| {
                            playlist
                                .presentation_ids
                                .iter()
                                .position(|id| self.selected().is_some_and(|p| &p.id == id))
                        })
                });
                egui::ScrollArea::vertical()
                    .id_salt("library_detail")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entry in entries {
                            match entry {
                                Entry::Section(section) => {
                                    let response = section_row(ui, &section);
                                    if let Some(playlist) = &playlist {
                                        if response.double_clicked() {
                                            self.open_playlist_section_editor(
                                                &playlist.id,
                                                Some(&section.id),
                                                section.before_index,
                                            );
                                        }
                                        response.context_menu(|ui| {
                                            if ui
                                                .button(
                                                    self.tr("Edit section…", "Изменить раздел…"),
                                                )
                                                .clicked()
                                            {
                                                self.open_playlist_section_editor(
                                                    &playlist.id,
                                                    Some(&section.id),
                                                    section.before_index,
                                                );
                                                ui.close();
                                            }
                                            if ui
                                                .button(self.tr("Remove section", "Удалить раздел"))
                                                .clicked()
                                            {
                                                self.remove_playlist_section(
                                                    &playlist.id,
                                                    &section.id,
                                                );
                                                ui.close();
                                            }
                                        });
                                    }
                                }
                                Entry::Presentation(index, position) => {
                                    let p = self.workspace.presentations[index].clone();
                                    let selected = self.selected_presentation == index
                                        && (position.is_none() || position == selected_occurrence);
                                    let response =
                                        presentation_row(ui, &p.name, &p.category, selected);
                                    if response.clicked() || response.double_clicked() {
                                        self.selected_presentation = index;
                                        self.selected_slide = 0;
                                        self.selected_object = None;
                                        self.reflow_draft = None;
                                        self.ui_state.library_occurrence = playlist
                                            .as_ref()
                                            .zip(position)
                                            .map(|(p, position)| (p.id.clone(), position));
                                        self.ui_state.grid_scroll_target =
                                            self.ui_state.library_occurrence.clone();
                                    }
                                    if response.double_clicked() {
                                        self.mode = Mode::Edit;
                                    }
                                    response.context_menu(|ui| {
                                        self.library_presentation_context(
                                            ui,
                                            index,
                                            playlist.as_ref(),
                                            position,
                                        )
                                    });
                                }
                            }
                        }
                        if count == 0 {
                            ui.add(
                                egui::Label::new(self.tr("No presentations", "Нет презентаций"))
                                    .wrap(),
                            );
                        }
                    });
            });
        self.ui_state.library_width = panel.response.rect.width();
    }

    fn library_playlist_context(&mut self, ui: &mut egui::Ui, playlist: &Playlist) {
        let Some(index) = self
            .workspace
            .playlists
            .iter()
            .position(|p| p.id == playlist.id)
        else {
            return;
        };
        let mut name = playlist.name.clone();
        if ui.text_edit_singleline(&mut name).changed() {
            self.checkpoint();
            self.workspace.playlists[index].name = name;
        }
        if ui
            .button(self.tr(
                "Add selected presentation",
                "Добавить выбранную презентацию",
            ))
            .clicked()
            && let Some(p) = self.selected()
        {
            let id = p.id.clone();
            self.checkpoint();
            self.workspace.playlists[index].presentation_ids.push(id);
            ui.close();
        }
        if ui
            .button(self.tr("Add section…", "Добавить раздел…"))
            .clicked()
        {
            self.open_playlist_section_editor(&playlist.id, None, playlist.presentation_ids.len());
            ui.close();
        }
        if ui
            .button(self.tr("Delete playlist", "Удалить плейлист"))
            .clicked()
        {
            self.checkpoint();
            self.workspace.playlists.remove(index);
            self.ui_state.library_scope = LibraryScope::All;
            self.ui_state.library_occurrence = None;
            ui.close();
        }
    }

    fn library_presentation_context(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        playlist: Option<&Playlist>,
        position: Option<usize>,
    ) {
        if ui.button(self.tr("Properties…", "Свойства…")).clicked() {
            self.open_presentation_properties(index);
            ui.close();
        }
        if ui
            .button(self.tr("Edit presentation", "Редактировать презентацию"))
            .clicked()
        {
            self.select_document(index);
            self.mode = Mode::Edit;
            ui.close();
        }
        if ui.button(self.tr("Reflow…", "Разбивка текста…")).clicked() {
            self.select_document(index);
            self.mode = Mode::Reflow;
            ui.close();
        }
        if ui
            .button(self.tr("Duplicate presentation", "Дублировать презентацию"))
            .clicked()
        {
            self.duplicate_presentation(index);
            ui.close();
        }
        ui.menu_button(self.tr("Export", "Экспорт"), |ui| {
            for (action, en, ru) in [
                (0, "Presentation…", "Презентация…"),
                (1, "Slides as PNG…", "Слайды в PNG…"),
                (2, "Presentation with media…", "Презентация с медиа…"),
            ] {
                if ui.button(self.tr(en, ru)).clicked() {
                    self.select_document(index);
                    match action {
                        0 => self.export(),
                        1 => self.export_png(),
                        _ => self.export_native_bundle(),
                    }
                    ui.close();
                }
            }
        });
        ui.separator();
        if let (Some(playlist), Some(position)) = (playlist, position) {
            if ui
                .button(self.tr("Insert section before…", "Вставить раздел перед…"))
                .clicked()
            {
                self.open_playlist_section_editor(&playlist.id, None, position);
                ui.close();
            }
            if let Some(list_index) = self
                .workspace
                .playlists
                .iter()
                .position(|p| p.id == playlist.id)
            {
                for (offset, enabled, en, ru) in [
                    (-1_isize, position > 0, "Move up", "Выше"),
                    (
                        1,
                        position + 1 < playlist.presentation_ids.len(),
                        "Move down",
                        "Ниже",
                    ),
                ] {
                    if ui
                        .add_enabled(enabled, egui::Button::new(self.tr(en, ru)))
                        .clicked()
                    {
                        self.checkpoint();
                        self.workspace.playlists[list_index]
                            .presentation_ids
                            .swap(position, (position as isize + offset) as usize);
                        self.ui_state.library_occurrence = None;
                        ui.close();
                    }
                }
                if ui
                    .button(self.tr("Remove from playlist", "Убрать из плейлиста"))
                    .clicked()
                {
                    self.checkpoint();
                    self.workspace.playlists[list_index].remove_presentation(position);
                    self.ui_state.library_occurrence = None;
                    ui.close();
                }
            }
        } else {
            let id = self.workspace.presentations[index].id.clone();
            ui.menu_button(
                self.tr("Add to playlist", "Добавить в плейлист"),
                |ui| {
                    for list in self.workspace.playlists.clone() {
                        if ui.button(&list.name).clicked() {
                            self.checkpoint();
                            if let Some(target) = self
                                .workspace
                                .playlists
                                .iter_mut()
                                .find(|p| p.id == list.id)
                            {
                                target.presentation_ids.push(id.clone());
                            }
                            ui.close();
                        }
                    }
                    if self.workspace.playlists.is_empty() {
                        ui.label(self.tr("No playlists", "Нет плейлистов"));
                    }
                },
            );
            ui.separator();
            if ui
                .button(self.tr("Delete from library", "Удалить из библиотеки"))
                .clicked()
            {
                self.remove_presentation(index);
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(app: &mut App, context: &egui::Context, events: Vec<egui::Event>) -> Vec<egui::Pos2> {
        let mut positions = vec![];
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(800.0, 688.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                app.sidebar(ui);
                assert_eq!(ui.available_rect_before_wrap().left(), 172.0);
            },
        );
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.galley.job.text == "Repeat"
            {
                positions.push(text.pos);
            }
        }
        output.textures_delta.clear();
        positions
    }
    fn click(app: &mut App, context: &egui::Context, point: egui::Pos2) {
        frame(
            app,
            context,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            app,
            context,
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    #[test]
    fn library_sections_repeat_selection_and_outline_collapse_work_in_both_languages() {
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
            app.workspace.presentations[0].name = "Repeat".into();
            app.workspace.playlists = vec![Playlist {
                id: "test-playlist".into(),
                name: "Service".into(),
                presentation_ids: vec![
                    app.workspace.presentations[0].id.clone(),
                    app.workspace.presentations[1].id.clone(),
                    app.workspace.presentations[0].id.clone(),
                ],
                sections: vec![PlaylistSection {
                    id: "section".into(),
                    name: "Music".into(),
                    before_index: 0,
                    color: [94, 153, 197, 255],
                }],
            }];
            app.ui_state.library_scope = LibraryScope::Playlist("test-playlist".into());
            let before = serde_json::to_value(&app.workspace).unwrap();
            frame(&mut app, &context, vec![]);
            let repeats = frame(&mut app, &context, vec![]);
            assert_eq!(repeats.len(), 2);
            click(&mut app, &context, repeats[1] + Vec2::new(5.0, 5.0));
            assert_eq!(
                app.ui_state.library_occurrence,
                Some(("test-playlist".into(), 2))
            );
            click(&mut app, &context, egui::pos2(159.0, 9.0));
            assert!(!app.ui_state.library_outline_open);
            frame(&mut app, &context, vec![]);
            assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
        }
    }

    #[test]
    fn persisted_library_width_does_not_shrink_across_fresh_contexts() {
        let directory = tempfile::tempdir().unwrap();
        let mut saved_width = 243.;
        for _ in 0..3 {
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
            app.ui_state.library_width = saved_width;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1000., 688.),
                    )),
                    ..Default::default()
                },
                |ui| app.sidebar(ui),
            );
            output.textures_delta.clear();
            assert_eq!(app.ui_state.library_width, 243.);
            saved_width = app.ui_state.library_width;
        }
    }

    #[test]
    fn presentation_titles_take_priority_without_overlapping_category_in_both_languages() {
        let context = egui::Context::default();
        configure_style(&context);
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            for (name, library) in [
                ("Announcements", "Sample 1"),
                ("Sample Presentation", "Default"),
                ("Another In The Fire", "Sample 1"),
                ("Объявления", "Основная"),
                (
                    "Очень длинное название презентации",
                    "Длинное название библиотеки",
                ),
            ] {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(172., 24.));
                let (primary, secondary) = presentation_text_rects(ui, rect, name, library);
                let secondary = secondary.unwrap();
                assert!(primary.right() + 3. <= secondary.left());
                assert_eq!(secondary.right(), 169.);
                assert!(primary.left() >= rect.left() && secondary.right() <= rect.right());
                assert!(secondary.width() >= 12. && primary.width() > 0.);
                if name != "Очень длинное название презентации" {
                    let natural = ui
                        .painter()
                        .layout_no_wrap(name.into(), egui::FontId::proportional(12.), MUTED)
                        .size()
                        .x;
                    assert!(
                        primary.width() >= natural,
                        "{name}: title should fit completely"
                    );
                }
            }
        });
        output.textures_delta.clear();
    }
}
