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
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 24.0),
        Sense::click_and_drag(),
    );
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

#[derive(Clone)]
struct LibraryDrag {
    document: String,
    source: Option<(String, usize)>,
}

enum Entry {
    Section(PlaylistSection),
    Presentation(String, Option<usize>),
}

impl App {
    fn drop_document(&mut self, payload: &LibraryDrag, list_id: &str, gap: usize, copy: bool) {
        let Some(pi) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.id == payload.document)
        else {
            return;
        };
        let Some(li) = self
            .workspace
            .playlists
            .iter()
            .position(|l| l.id == list_id)
        else {
            return;
        };
        let list = &self.workspace.playlists[li];
        let mut target = gap.min(list.presentation_ids.len());
        let origin = payload
            .source
            .as_ref()
            .filter(|(id, _)| id == list_id && !copy)
            .map(|(_, index)| *index);
        if let Some(index) = origin {
            if list.presentation_ids.get(index) != Some(&payload.document) {
                return;
            }
            target = target.saturating_sub(usize::from(index < target));
            if index == target {
                return;
            }
        }
        self.checkpoint();
        let list = &mut self.workspace.playlists[li];
        if let Some(index) = origin {
            // Section markers describe gaps. Reordering within the list keeps
            // their boundaries stable, including repeated document references.
            list.presentation_ids.remove(index);
            list.presentation_ids
                .insert(target, payload.document.clone());
        } else {
            list.insert_presentation(target, payload.document.clone());
        }
        if self.ui_state.library_scope == LibraryScope::Playlist(list_id.into()) {
            self.select_document(pi);
            self.ui_state.library_occurrence = Some((list_id.into(), target));
            self.ui_state.grid_scroll_target = self.ui_state.library_occurrence.clone();
        }
    }
    pub(crate) fn sidebar(&mut self, root: &mut egui::Ui) {
        let panel = egui::Panel::left("library_sidebar")
            .default_size(self.ui_state.library_width)
            .resizable(true)
            .min_size(150.0)
            .max_size((root.available_width() - 265.).clamp(150., 390.))
            .frame(egui::Frame::new().fill(DETAIL))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let mut drop_document = None;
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
                                if self.ui_state.desktop_layout {
                                    self.outline_menu(&plus);
                                } else {
                                    egui::Popup::menu(&plus).show(|ui| {
                                        if ui
                                            .button(
                                                self.tr("New presentation", "Новая презентация"),
                                            )
                                            .clicked()
                                        {
                                            self.begin_presentation();
                                            ui.close();
                                        }
                                        if ui
                                            .button(self.tr("New playlist", "Новый плейлист"))
                                            .clicked()
                                        {
                                            self.library_create_playlist();
                                            ui.close();
                                        }
                                        if ui
                                            .button(self.tr("New Library", "Создать библиотеку"))
                                            .clicked()
                                        {
                                            self.library_create_library();
                                            ui.close();
                                        }
                                    });
                                }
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
                                        ui.add_space(6.);
                                        if !self.ui_state.desktop_layout {
                                            let categories: std::collections::BTreeSet<_> = self
                                                .workspace
                                                .presentations
                                                .iter()
                                                .map(|p| p.category.clone())
                                                .filter(|c| !c.is_empty() && c != "Default")
                                                .collect();
                                            for category in categories {
                                                let scope =
                                                    LibraryScope::Category(category.clone());
                                                if source_row(
                                                    ui,
                                                    &category,
                                                    &category,
                                                    self.ui_state.library_scope == scope,
                                                    false,
                                                )
                                                .clicked()
                                                {
                                                    self.focus_source(scope);
                                                }
                                            }
                                        }
                                        let mut sources = vec![(
                                            LibraryScope::All,
                                            "default-library".to_owned(),
                                            if self.ui_state.desktop_layout {
                                                "Default".to_owned()
                                            } else {
                                                self.tr("Default", "Основная").to_owned()
                                            },
                                        )];
                                        sources.extend(self.workspace.libraries.iter().map(|l| {
                                            (
                                                LibraryScope::Library(l.id.clone()),
                                                l.id.clone(),
                                                l.name.clone(),
                                            )
                                        }));
                                        for (scope, key, title) in sources {
                                            let editing = self
                                                .ui_state
                                                .rename_source
                                                .as_ref()
                                                .is_some_and(|r| r.target == scope);
                                            let r = source_row(
                                                ui,
                                                &key,
                                                if editing { "" } else { &title },
                                                self.ui_state.library_scope == scope,
                                                false,
                                            );
                                            if r.clicked() && !editing {
                                                self.focus_source(scope.clone());
                                            }
                                            if matches!(scope, LibraryScope::Library(_)) {
                                                if r.double_clicked() {
                                                    self.rename_source(
                                                        scope.clone(),
                                                        title.clone(),
                                                        false,
                                                    );
                                                }
                                                egui::Popup::context_menu(&r)
                                                    .frame(toolbar::menu::menu_frame_for(
                                                        self.ui_state.desktop_layout,
                                                    ))
                                                    .show(|ui| {
                                                        if self.ui_state.desktop_layout {
                                                            toolbar::menu::desktop_menu_style(ui);
                                                            ui.set_width(202.);
                                                            if toolbar::popovers::row(
                                                                ui,
                                                                self.tr("Rename", "Переименовать"),
                                                                "",
                                                                false,
                                                                true,
                                                            )
                                                            .clicked()
                                                            {
                                                                self.rename_source(
                                                                    scope.clone(),
                                                                    title.clone(),
                                                                    false,
                                                                );
                                                                ui.close();
                                                            }
                                                            if toolbar::popovers::row(
                                                                ui,
                                                                self.tr("Delete", "Удалить"),
                                                                "Delete",
                                                                false,
                                                                true,
                                                            )
                                                            .clicked()
                                                                && let LibraryScope::Library(key) =
                                                                    &scope
                                                            {
                                                                self.checkpoint();
                                                                self.workspace
                                                                    .libraries
                                                                    .retain(|l| l.id != *key);
                                                                self.focus_source(
                                                                    LibraryScope::All,
                                                                );
                                                                ui.close();
                                                            }
                                                            toolbar::menu::desktop_menu_divider(ui);
                                                            return;
                                                        }
                                                        if ui
                                                            .button(
                                                                self.tr("Rename", "Переименовать"),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.rename_source(
                                                                scope.clone(),
                                                                title.clone(),
                                                                false,
                                                            );
                                                            ui.close();
                                                        }
                                                        if ui
                                                            .button(self.tr(
                                                                "New presentation",
                                                                "Создать презентацию",
                                                            ))
                                                            .clicked()
                                                        {
                                                            self.focus_source(scope.clone());
                                                            self.begin_presentation();
                                                            ui.close();
                                                        }
                                                    });
                                            }
                                            if let Some(payload) =
                                                r.dnd_release_payload::<LibraryDrag>()
                                            {
                                                let to = if let LibraryScope::Library(key) = &scope
                                                {
                                                    Some(key.as_str())
                                                } else {
                                                    None
                                                };
                                                if self.workspace.library_of(&payload.document)
                                                    != to
                                                {
                                                    self.checkpoint();
                                                    if let Err(err) = self
                                                        .workspace
                                                        .move_document(&payload.document, to)
                                                    {
                                                        self.notify(err, true);
                                                    }
                                                    self.focus_source(
                                                        self.ui_state.library_scope.clone(),
                                                    );
                                                }
                                            }
                                            self.inline_source_name(ui, r.rect, &scope);
                                        }
                                        let (heading, heading_response) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), 18.0),
                                            Sense::click(),
                                        );
                                        line_text(
                                            ui,
                                            heading.shrink2(Vec2::new(7.0, 0.0)),
                                            self.tr(
                                                "PLAYLIST",
                                                if self.ui_state.desktop_layout {
                                                    "ПЛЕЙЛИСТ"
                                                } else {
                                                    "ПЛЕЙЛИСТЫ"
                                                },
                                            ),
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
                                        ui.add_space(4.);
                                        for playlist in self.workspace.playlists.clone() {
                                            let scope = LibraryScope::Playlist(playlist.id.clone());
                                            let editing = self
                                                .ui_state
                                                .rename_source
                                                .as_ref()
                                                .is_some_and(|r| r.target == scope);
                                            let response = source_row(
                                                ui,
                                                &playlist.id,
                                                if editing { "" } else { &playlist.name },
                                                self.ui_state.library_scope
                                                    == LibraryScope::Playlist(playlist.id.clone()),
                                                true,
                                            );
                                            if response.clicked() && !editing {
                                                self.focus_source(scope.clone());
                                            }
                                            if response.double_clicked() {
                                                self.rename_source(
                                                    scope.clone(),
                                                    playlist.name.clone(),
                                                    false,
                                                );
                                            }
                                            self.inline_source_name(ui, response.rect, &scope);
                                            if let Some(payload) =
                                                response.dnd_release_payload::<LibraryDrag>()
                                            {
                                                drop_document = Some((
                                                    payload,
                                                    playlist.id.clone(),
                                                    playlist.presentation_ids.len(),
                                                    true,
                                                ));
                                            }
                                            egui::Popup::context_menu(&response)
                                                .frame(toolbar::menu::menu_frame_for(
                                                    self.ui_state.desktop_layout,
                                                ))
                                                .show(|ui| {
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
                            && let Some(p) =
                                self.workspace.presentations.iter().find(|p| &p.id == id)
                            && matches(p)
                        {
                            entries.push(Entry::Presentation(p.id.clone(), Some(position)));
                        }
                    }
                } else {
                    for presentation in &self.workspace.presentations {
                        if self.ui_state.desktop_layout
                            && matches!(
                                presentation.category.as_str(),
                                "Props" | "CCLI" | "Mask" | "Theme"
                            )
                        {
                            continue;
                        }
                        if matches(presentation)
                            && match &scope {
                                LibraryScope::Category(category) => {
                                    &presentation.category == category
                                }
                                LibraryScope::Library(id) => {
                                    self.workspace.library_of(&presentation.id) == Some(id.as_str())
                                }
                                LibraryScope::All if self.ui_state.desktop_layout => {
                                    self.workspace.library_of(&presentation.id).is_none()
                                }
                                _ => true,
                            }
                        {
                            entries.push(Entry::Presentation(presentation.id.clone(), None));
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
                    &format!(
                        "{count} {}",
                        self.tr(
                            "ITEMS",
                            if self.ui_state.desktop_layout {
                                "ЭЛЕМ."
                            } else {
                                "ЭЛЕМЕНТОВ"
                            }
                        )
                    ),
                    10.0,
                    Color32::from_gray(215),
                    false,
                );
                let add_item = small_button(
                    ui,
                    egui::Rect::from_center_size(
                        header.right_center() - Vec2::new(13.0, 0.0),
                        Vec2::splat(22.0),
                    ),
                    "presentation-plus",
                    Icon::Plus,
                    self.tr("New presentation", "Новая презентация"),
                );
                if self.ui_state.desktop_layout {
                    self.detail_menu(&add_item, playlist.as_ref());
                } else if add_item.clicked() {
                    self.begin_presentation();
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
                                Entry::Presentation(id, position) => {
                                    let Some((index, p)) = self
                                        .workspace
                                        .presentations
                                        .iter()
                                        .enumerate()
                                        .find(|(_, p)| p.id == id)
                                    else {
                                        continue;
                                    };
                                    let selected = self.selected_presentation == index
                                        && (position.is_none() || position == selected_occurrence);
                                    let response =
                                        presentation_row(ui, &p.name, &p.category, selected);
                                    if response.drag_started() {
                                        response.dnd_set_drag_payload(LibraryDrag {
                                            document: p.id.clone(),
                                            source: playlist
                                                .as_ref()
                                                .zip(position)
                                                .map(|(p, i)| (p.id.clone(), i)),
                                        });
                                    }
                                    if let Some((list, position)) = playlist.as_ref().zip(position)
                                        && response.dnd_hover_payload::<LibraryDrag>().is_some()
                                    {
                                        let after = ui.input(|i| {
                                            i.pointer
                                                .hover_pos()
                                                .is_some_and(|p| p.y >= response.rect.center().y)
                                        });
                                        ui.painter().hline(
                                            response.rect.x_range(),
                                            if after {
                                                response.rect.bottom()
                                            } else {
                                                response.rect.top()
                                            },
                                            Stroke::new(2., BLUE),
                                        );
                                        if let Some(payload) =
                                            response.dnd_release_payload::<LibraryDrag>()
                                        {
                                            drop_document = Some((
                                                payload,
                                                list.id.clone(),
                                                position + usize::from(after),
                                                ui.input(|i| {
                                                    i.modifiers.alt || i.modifiers.command
                                                }),
                                            ));
                                        }
                                    }
                                    if response.clicked()
                                        || response.double_clicked()
                                        || response.secondary_clicked()
                                    {
                                        self.show_bible = false;
                                        self.select_document(index);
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
                                    egui::Popup::context_menu(&response)
                                        .frame(toolbar::menu::menu_frame_for(
                                            self.ui_state.desktop_layout,
                                        ))
                                        .show(|ui| {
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
                        if count == 0 && !query.is_empty() {
                            ui.add(
                                egui::Label::new(self.tr("No presentations", "Нет презентаций"))
                                    .wrap(),
                            );
                        }
                    });
                if let Some((payload, list, gap, copy)) = drop_document {
                    self.drop_document(&payload, &list, gap, copy);
                }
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
        if self.ui_state.desktop_layout {
            self.desktop_playlist_commands(ui, playlist, index);
            return;
        }
        if ui.button(self.tr("Rename", "Переименовать")).clicked() {
            self.rename_source(
                LibraryScope::Playlist(playlist.id.clone()),
                playlist.name.clone(),
                false,
            );
            ui.close();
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
        if self.ui_state.desktop_layout {
            self.presentation_commands(ui, index, playlist, position);
            return;
        }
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
        if !self.workspace.libraries.is_empty() {
            let key = self.workspace.presentations[index].id.clone();
            let mut destination = self.workspace.library_of(&key).map(str::to_owned);
            let previous = destination.clone();
            ui.menu_button(
                self.tr("Move to Library", "Переместить в библиотеку"),
                |ui| {
                    if ui
                        .selectable_value(&mut destination, None, "Default")
                        .clicked()
                    {
                        ui.close();
                    }
                    for l in &self.workspace.libraries {
                        if ui
                            .selectable_value(&mut destination, Some(l.id.clone()), &l.name)
                            .clicked()
                        {
                            ui.close();
                        }
                    }
                },
            );
            if previous != destination {
                self.checkpoint();
                if let Err(err) = self.workspace.move_document(&key, destination.as_deref()) {
                    self.notify(err, true);
                }
                self.focus_source(self.ui_state.library_scope.clone());
            }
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
                self.request_remove_presentation(index);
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
    fn dropping_a_repeated_document_moves_only_the_chosen_occurrence_and_is_undoable() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            dir.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        let list = &mut app.workspace.playlists[0];
        let id = list.id.clone();
        let first = list.presentation_ids[0].clone();
        list.presentation_ids.push(first.clone());
        list.sections.push(PlaylistSection {
            id: new_id(),
            name: "Section".into(),
            color: [0; 4],
            before_index: 2,
        });
        let before = list.clone();
        let d = LibraryDrag {
            document: first.clone(),
            source: Some((id.clone(), 3)),
        };
        app.ui_state.library_scope = LibraryScope::Playlist(id.clone());
        app.drop_document(&d, &id, 1, false);
        assert_eq!(
            &app.workspace.playlists[0].presentation_ids[..2],
            &[first.clone(), first.clone()]
        );
        assert_eq!(app.workspace.playlists[0].sections[0].before_index, 2);
        assert_eq!(app.ui_state.library_occurrence, Some((id.clone(), 1)));
        app.undo();
        assert_eq!(app.workspace.playlists[0], before);
        app.drop_document(&d, &id, 4, true);
        assert_eq!(app.workspace.playlists[0].presentation_ids.len(), 5);
        app.workspace.validate().unwrap();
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
