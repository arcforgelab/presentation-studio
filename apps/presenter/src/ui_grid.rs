//! Continuous native slide grid and playlist section headers.
use super::*;

#[derive(Clone, Copy)]
struct GridViewOptions {
    slide_names: bool,
    group_colors: bool,
    checkerboard: bool,
}
impl Default for GridViewOptions {
    fn default() -> Self {
        Self {
            slide_names: true,
            group_colors: true,
            checkerboard: true,
        }
    }
}
fn grid_view_options(context: &egui::Context) -> GridViewOptions {
    context.data_mut(|data| {
        data.get_temp(egui::Id::new("grid-view-options"))
            .unwrap_or_default()
    })
}
fn slide_caption(slides: &[Slide], order: &[usize], position: usize) -> String {
    let Some(slide) = order.get(position).and_then(|index| slides.get(*index)) else {
        return String::new();
    };
    if !slide.name.is_empty() {
        return slide.name.clone();
    }
    if position > 0
        && order
            .get(position - 1)
            .and_then(|index| slides.get(*index))
            .is_some_and(|previous| previous.group == slide.group)
    {
        String::new()
    } else {
        slide.group.clone()
    }
}
fn grid_control(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: &'static str,
    icon: Icon,
    label: &str,
    enabled: bool,
    color: Color32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if response.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, 2., Color32::from_white_alpha(14));
    }
    icon.paint(
        ui,
        rect.center(),
        17.,
        if enabled {
            color
        } else {
            color.gamma_multiply(0.45)
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    response.on_hover_text(label)
}
fn footer_icon(
    ui: &mut egui::Ui,
    id: &'static str,
    icon: Icon,
    label: &str,
    color: Color32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
    grid_control(ui, rect, id, icon, label, true, color)
}
fn transition_segments(
    ui: &mut egui::Ui,
    color: Color32,
    label: &str,
    enabled: bool,
) -> (bool, bool, egui::Response) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(60., 22.), Sense::hover());
    let cut_rect = egui::Rect::from_min_size(rect.min, Vec2::new(20., 22.));
    let fade_rect = cut_rect.translate(Vec2::new(20., 0.));
    let custom_rect = fade_rect.translate(Vec2::new(20., 0.));
    let cut = ui
        .interact(
            cut_rect,
            ui.id().with("cut"),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_text(format!("{label}: 0 s"));
    for x in [5., 14.] {
        ui.painter().rect_filled(
            egui::Rect::from_center_size(cut_rect.min + Vec2::new(x, 11.), Vec2::new(6., 14.)),
            0.,
            color,
        );
    }
    let fade = ui
        .interact(
            fade_rect,
            ui.id().with("fade"),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_text(format!("{label}: 0.35 s"));
    for y in 0..3 {
        for x in 0..3 {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    fade_rect.min + Vec2::new(3. + x as f32 * 5., 4. + y as f32 * 5.),
                    Vec2::splat(5.),
                ),
                0.,
                if (x + y) % 2 == 0 {
                    MUTED
                } else {
                    Color32::from_gray(45)
                },
            );
        }
    }
    let custom = grid_control(
        ui,
        custom_rect,
        "custom-transition",
        Icon::Next,
        label,
        enabled,
        MUTED,
    );
    (enabled && cut.clicked(), enabled && fade.clicked(), custom)
}

impl App {
    fn grid_footer(&mut self, parent: &mut egui::Ui) {
        egui::Panel::bottom("grid_footer")
            .exact_size(27.)
            .frame(egui::Frame::new().fill(Color32::from_gray(30)))
            .show(parent, |ui| {
                let (bar, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.), Sense::hover());
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(bar.shrink2(Vec2::new(2., 2.)))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(3., 0.);
                        ui.spacing_mut().slider_width = 75.;
                        ui.horizontal(|ui| {
                            if footer_icon(
                                ui,
                                "add-slide",
                                Icon::Plus,
                                self.tr("Add slide", "Добавить слайд"),
                                MUTED,
                            )
                            .clicked()
                            {
                                self.add_slide();
                            }
                            ui.add_space(4.);
                            let snapshot = self.client.snapshot();
                            ui.push_id("live-transition", |ui| {
                                let (cut, fade, custom) = transition_segments(
                                    ui,
                                    ORANGE,
                                    self.tr("Live transition", "Переход показа"),
                                    snapshot.connected,
                                );
                                if cut || fade {
                                    self.client.command(Command::SetTransition {
                                        milliseconds: if cut { 0 } else { 350 },
                                    });
                                }
                                egui::Popup::menu(&custom).show(|ui| {
                                    ui.label(
                                        self.tr(
                                            "Live fade duration",
                                            "Длительность перехода показа",
                                        ),
                                    );
                                    let mut value = snapshot.state.transition_ms;
                                    if ui
                                        .add_enabled(
                                            snapshot.connected,
                                            egui::Slider::new(&mut value, 0..=60000)
                                                .suffix(self.tr(" ms", " мс")),
                                        )
                                        .changed()
                                    {
                                        self.client.command(Command::SetTransition {
                                            milliseconds: value,
                                        });
                                    }
                                });
                            });
                            if let Some(presentation) = self.selected().cloned() {
                                ui.push_id("slide-transition", |ui| {
                                    let (cut, fade, custom) = transition_segments(
                                        ui,
                                        Color32::from_rgb(136, 76, 239),
                                        self.tr("Slide transition", "Переход слайда"),
                                        true,
                                    );
                                    if cut || fade {
                                        self.apply_grid_transition(
                                            self.selected_presentation,
                                            if cut { 0 } else { 350 },
                                            false,
                                        );
                                    }
                                    egui::Popup::menu(&custom).show(|ui| {
                                        self.grid_transition_editor(
                                            ui,
                                            self.selected_presentation,
                                            &presentation,
                                        )
                                    });
                                });
                            }
                            ui.add_space((ui.available_width() - 181.).max(0.));
                            for (mode, icon, en, ru) in [
                                (GridMode::Grid, Icon::Grid, "Grid view", "Сетка"),
                                (GridMode::Easy, Icon::Text, "Easy view", "Крупный текст"),
                                (GridMode::Table, Icon::Easy, "Outline view", "Структура"),
                            ] {
                                if footer_icon(
                                    ui,
                                    en,
                                    icon,
                                    self.tr(en, ru),
                                    if self.ui_state.grid_mode == mode {
                                        BLUE
                                    } else {
                                        MUTED
                                    },
                                )
                                .clicked()
                                {
                                    self.ui_state.grid_mode = mode;
                                }
                            }
                            let more = footer_icon(
                                ui,
                                "grid-view-options",
                                Icon::More,
                                self.tr("View options", "Параметры вида"),
                                MUTED,
                            );
                            egui::Popup::menu(&more).show(|ui| {
                                let mut options = grid_view_options(ui.ctx());
                                let names =
                                    self.tr("Show slide names", "Показывать названия слайдов");
                                let colors =
                                    self.tr("Use group colors", "Использовать цвета групп");
                                let checker = self
                                    .tr("Transparency checkerboard", "Шахматный фон прозрачности");
                                ui.checkbox(&mut options.slide_names, names);
                                ui.checkbox(&mut options.group_colors, colors);
                                ui.checkbox(&mut options.checkerboard, checker);
                                ui.ctx().data_mut(|data| {
                                    data.insert_temp(egui::Id::new("grid-view-options"), options)
                                });
                            });
                            ui.add_sized(
                                [75., 20.],
                                egui::Slider::new(
                                    &mut self.ui_state.thumbnail_width,
                                    120.0..=330.0,
                                )
                                .show_value(false),
                            );
                        });
                    },
                );
            });
    }

    fn apply_grid_transition(&mut self, presentation_index: usize, value: u32, all_slides: bool) {
        let Some(presentation) = self.workspace.presentations.get(presentation_index) else {
            return;
        };
        let selected = if self.selected_presentation == presentation_index {
            self.selected_slide
        } else {
            0
        };
        if !presentation
            .slides
            .iter()
            .enumerate()
            .any(|(index, slide)| (all_slides || index == selected) && slide.transition_ms != value)
        {
            return;
        }
        self.checkpoint();
        for (index, slide) in self.workspace.presentations[presentation_index]
            .slides
            .iter_mut()
            .enumerate()
        {
            if all_slides || index == selected {
                slide.transition_ms = value;
            }
        }
    }
    fn grid_transition_editor(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        presentation: &Presentation,
    ) {
        let selected = if self.selected_presentation == index {
            self.selected_slide
        } else {
            0
        };
        let Some(slide) = presentation.slides.get(selected) else {
            return;
        };
        ui.label(self.tr("Slide fade duration", "Длительность перехода слайда"));
        let all_id = egui::Id::new(("grid-transition-all-slides", &presentation.id));
        let mut all = ui
            .ctx()
            .data_mut(|data| data.get_temp::<bool>(all_id).unwrap_or(false));
        ui.checkbox(
            &mut all,
            self.tr("Apply to all slides", "Применять ко всем слайдам"),
        );
        ui.ctx().data_mut(|data| data.insert_temp(all_id, all));
        let mut value = slide.transition_ms;
        if ui
            .add(egui::Slider::new(&mut value, 0..=60000).suffix(self.tr(" ms", " мс")))
            .changed()
        {
            self.apply_grid_transition(index, value, all);
        }
    }
    fn grid_presentation_header(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        presentation: &Presentation,
    ) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.), Sense::hover());
        ui.painter().rect_filled(rect, 0., Color32::from_gray(18));
        let collapse = grid_control(
            ui,
            egui::Rect::from_center_size(rect.left_center() + Vec2::new(16., 0.), Vec2::splat(23.)),
            "collapse",
            Icon::Slide,
            self.tr(
                "Collapse / expand presentation",
                "Свернуть / развернуть презентацию",
            ),
            true,
            MUTED,
        );
        if collapse.clicked()
            && !self
                .ui_state
                .collapsed_presentations
                .remove(&presentation.id)
        {
            self.ui_state
                .collapsed_presentations
                .insert(presentation.id.clone());
        }
        let selected = if self.selected_presentation == index {
            self.selected_slide
        } else {
            0
        };
        let slide = presentation.slides.get(selected);
        let title_rect = egui::Rect::from_min_max(
            rect.min + Vec2::new(32., 0.),
            egui::pos2((rect.right() - 216.).max(rect.left() + 33.), rect.bottom()),
        );
        let mut job = egui::text::LayoutJob::simple_singleline(
            presentation.name.clone(),
            egui::FontId::proportional(12.5),
            Color32::from_gray(220),
        );
        job.wrap.max_width = title_rect.width();
        job.wrap.max_rows = 1;
        job.wrap.overflow_character = Some('…');
        let galley = ui.painter().layout_job(job);
        ui.painter().with_clip_rect(title_rect).galley(
            egui::pos2(
                title_rect.left(),
                title_rect.center().y - galley.size().y / 2.,
            ),
            galley,
            Color32::WHITE,
        );
        let controls_x = rect.right() - 211.;
        let transition_rect =
            egui::Rect::from_min_size(egui::pos2(controls_x, rect.top()), Vec2::new(57., 27.));
        let transition = ui
            .interact(
                transition_rect,
                ui.id().with("slide-transition"),
                Sense::click(),
            )
            .on_hover_text(self.tr("Slide transition", "Переход слайда"));
        ui.painter().text(
            transition_rect.left_center(),
            egui::Align2::LEFT_CENTER,
            format!(
                "{:.1}{}",
                slide.map_or(0, |s| s.transition_ms) as f64 / 1000.,
                self.tr("s", "с")
            ),
            egui::FontId::proportional(11.),
            BLUE,
        );
        Icon::Transition.paint(
            ui,
            transition_rect.right_center() - Vec2::new(10., 0.),
            17.,
            BLUE,
        );
        egui::Popup::menu(&transition)
            .show(|ui| self.grid_transition_editor(ui, index, presentation));
        for (offset, id, icon, en, ru) in [
            (0, "notes", Icon::Notes, "Slide notes", "Заметки слайда"),
            (
                1,
                "timeline",
                Icon::Timeline,
                "Macros and timeline",
                "Макросы и таймлайн",
            ),
            (
                2,
                "arrangement",
                Icon::Playlist,
                "Arrangements",
                "Порядок групп",
            ),
            (3, "theme", Icon::Theme, "Apply theme", "Применить тему"),
            (
                4,
                "destination",
                Icon::Target,
                "Presentation destinations are not available; configure screens and Looks",
                "Назначения презентации пока недоступны; настройте экраны и Looks",
            ),
            (
                5,
                "trigger",
                Icon::Next,
                "Trigger selected slide",
                "Показать выбранный слайд",
            ),
        ] {
            let button = grid_control(
                ui,
                egui::Rect::from_min_size(
                    egui::pos2(controls_x + 58. + offset as f32 * 25., rect.top() + 2.),
                    Vec2::new(24., 23.),
                ),
                id,
                icon,
                self.tr(en, ru),
                offset != 4,
                MUTED,
            );
            if offset == 0 {
                egui::Popup::menu(&button).width(320.).show(|ui| {
                    if let Some(slide) = slide {
                        ui.label(&slide.name);
                        let mut notes = slide.notes.clone();
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut notes)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(5),
                            )
                            .changed()
                        {
                            self.checkpoint();
                            self.workspace.presentations[index].slides[selected].notes = notes;
                        }
                    }
                });
            } else if button.clicked() {
                self.selected_presentation = index;
                self.selected_slide = selected;
                self.selected_object = None;
                match offset {
                    1 => self.show_automation = true,
                    2 => self.show_arrangements = true,
                    3 => self.show_theme_picker = true,
                    5 if slide.is_some() => self.take(selected),
                    _ => {}
                }
            }
        }
    }
    pub(crate) fn slide_grid(&mut self, ui: &mut egui::Ui) {
        if self.selected().is_none() {
            ui.vertical_centered(|ui| {
                ui.add_space(90.0);
                ui.heading(self.tr("Create a presentation", "Создайте презентацию"));
                if ui
                    .button(self.tr("New presentation…", "Новая презентация…"))
                    .clicked()
                {
                    self.add_presentation();
                }
                if ui
                    .button(self.tr("Import ProPresenter…", "Импорт ProPresenter…"))
                    .clicked()
                {
                    self.import();
                }
            });
            return;
        }
        self.grid_footer(ui);
        let view_options = grid_view_options(ui.ctx());
        let presentations: Vec<_> = match &self.ui_state.library_scope {
            LibraryScope::Playlist(id) if self.ui_state.continuous_playlist => self
                .workspace
                .playlists
                .iter()
                .find(|p| &p.id == id)
                .map(|l| {
                    l.presentation_ids
                        .iter()
                        .filter_map(|id| {
                            self.workspace
                                .presentations
                                .iter()
                                .enumerate()
                                .find(|(_, p)| &p.id == id)
                                .map(|(i, p)| (i, p.clone()))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => self
                .selected()
                .cloned()
                .map(|p| vec![(self.selected_presentation, p)])
                .unwrap_or_default(),
        };
        let playlist = match &self.ui_state.library_scope {
            LibraryScope::Playlist(id) if self.ui_state.continuous_playlist => self
                .workspace
                .playlists
                .iter()
                .find(|p| &p.id == id)
                .cloned(),
            _ => None,
        };
        let live = self.client.snapshot().state;
        let mut take = None;
        let mut edit = None;
        let mut menu_action = None;
        // Alignment is resolved by ScrollArea's outer content Ui. Keep it consistent
        // with the inner grid so selecting a playlist item aligns its header exactly.
        let vertical_spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.;
        egui::ScrollArea::vertical()
            .id_salt("slide_grid")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (occurrence, (pi, presentation)) in presentations.into_iter().enumerate() {
                    if let Some(playlist) = &playlist {
                        for section in playlist
                            .sections
                            .iter()
                            .filter(|s| s.before_index == occurrence)
                        {
                            self.grid_section(ui, &playlist.id, section);
                        }
                    }
                    ui.push_id((occurrence, &presentation.id), |ui| {
                        let order = features::arrangement_order(
                            &presentation,
                            presentation.selected_arrangement.as_deref(),
                        );
                        let known_position = self
                            .features
                            .playback_selection
                            .as_ref()
                            .filter(|(id, _)| id == &presentation.id)
                            .map(|(_, position)| *position);
                        let selected_position = if self.selected_presentation == pi {
                            arrangement_cursor(&order, self.selected_slide, known_position)
                        } else {
                            None
                        };
                        let live_position = live
                            .current
                            .as_ref()
                            .and_then(|current| {
                                presentation.slides.iter().position(|s| s.id == current.id)
                            })
                            .and_then(|index| arrangement_cursor(&order, index, known_position));
                        if let Some(playlist) = &playlist
                            && self.ui_state.grid_scroll_target.as_ref().is_some_and(
                                |(id, target)| id == &playlist.id && *target == occurrence,
                            )
                        {
                            ui.scroll_to_cursor(Some(egui::Align::Min));
                            self.ui_state.grid_scroll_target = None;
                        }
                        self.grid_presentation_header(ui, pi, &presentation);
                        if self
                            .ui_state
                            .collapsed_presentations
                            .contains(&presentation.id)
                        {
                            return;
                        }
                        egui::Frame::new()
                            .inner_margin(egui::Margin {
                                left: 20,
                                right: 20,
                                top: 11,
                                bottom: 15,
                            })
                            .show(ui, |ui| match self.ui_state.grid_mode {
                                GridMode::Grid => {
                                    let columns = ((ui.available_width() + 12.0)
                                        / (self.ui_state.thumbnail_width + 12.0))
                                        .floor()
                                        .max(1.0)
                                        as usize;
                                    let width = self
                                        .ui_state
                                        .thumbnail_width
                                        .min(ui.available_width())
                                        .max(40.0);
                                    for (row_index, chunk) in order
                                        .iter()
                                        .copied()
                                        .enumerate()
                                        .collect::<Vec<_>>()
                                        .chunks(columns)
                                        .enumerate()
                                    {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 12.0;
                                            for &(position, si) in chunk {
                                                let slide = &presentation.slides[si];
                                                let playing = live_position == Some(position);
                                                let selected = selected_position == Some(position)
                                                    && playlist.as_ref().is_none_or(|p| {
                                                        self.ui_state
                                                            .library_occurrence
                                                            .as_ref()
                                                            .is_none_or(|(id, index)| {
                                                                id != &p.id || *index == occurrence
                                                            })
                                                    });
                                                let color = group_color(&slide.group);
                                                ui.vertical(|ui| {
                                                    ui.set_width(width);
                                                    ui.spacing_mut().item_spacing.y = 0.0;
                                                    let height = width * slide.height.max(1.0)
                                                        / slide.width.max(1.0);
                                                    let (rect, response) = ui.allocate_exact_size(
                                                        Vec2::new(width, height + 18.0),
                                                        Sense::click(),
                                                    );
                                                    let canvas = egui::Rect::from_min_max(
                                                        rect.min,
                                                        egui::pos2(
                                                            rect.right(),
                                                            rect.bottom() - 18.0,
                                                        ),
                                                    );
                                                    if view_options.checkerboard {
                                                        checkerboard(ui, canvas);
                                                    }
                                                    paint_thumbnail(
                                                        &mut self.renderer,
                                                        ui,
                                                        canvas,
                                                        slide,
                                                        &RenderOptions {
                                                            transparent_background: false,
                                                            ..Default::default()
                                                        },
                                                    );
                                                    let footer = egui::Rect::from_min_max(
                                                        egui::pos2(rect.left(), canvas.bottom()),
                                                        rect.max,
                                                    );
                                                    ui.painter().rect_filled(
                                                        footer,
                                                        0.0,
                                                        if view_options.group_colors {
                                                            color
                                                        } else {
                                                            DETAIL
                                                        },
                                                    );
                                                    ui.painter().text(
                                                        footer.left_center() + Vec2::new(3.0, 0.0),
                                                        egui::Align2::LEFT_CENTER,
                                                        format!("{}", position + 1),
                                                        egui::FontId::proportional(15.0),
                                                        Color32::WHITE,
                                                    );
                                                    let title = if view_options.slide_names {
                                                        slide_caption(
                                                            &presentation.slides,
                                                            &order,
                                                            position,
                                                        )
                                                    } else {
                                                        String::new()
                                                    };
                                                    let galley = ui.painter().layout(
                                                        title,
                                                        egui::FontId::proportional(11.0),
                                                        Color32::WHITE,
                                                        (width - 30.0).max(10.0),
                                                    );
                                                    ui.painter().galley(
                                                        egui::pos2(
                                                            footer.left() + 23.0,
                                                            footer.center().y
                                                                - galley.size().y / 2.0,
                                                        ),
                                                        galley,
                                                        Color32::WHITE,
                                                    );
                                                    ui.painter().rect_stroke(
                                                        rect.expand(1.5),
                                                        1.0,
                                                        Stroke::new(
                                                            if playing { 2.5 } else { 1.0 },
                                                            if playing {
                                                                ORANGE
                                                            } else if selected {
                                                                BLUE
                                                            } else {
                                                                Color32::from_rgb(72, 72, 72)
                                                            },
                                                        ),
                                                        egui::StrokeKind::Outside,
                                                    );
                                                    if response.clicked() {
                                                        if let Some(playlist) = &playlist {
                                                            self.ui_state.library_occurrence = Some(
                                                                (playlist.id.clone(), occurrence),
                                                            );
                                                        }
                                                        take = Some((pi, position));
                                                    }
                                                    if response.double_clicked() {
                                                        edit = Some((pi, si));
                                                    }
                                                    if let Some(action) = slide_context_menu(
                                                        &response,
                                                        si,
                                                        presentation.slides.len(),
                                                        self.workspace.language == "ru",
                                                    ) {
                                                        menu_action =
                                                            Some((pi, si, position, action));
                                                    }
                                                });
                                            }
                                        });
                                        if (row_index + 1) * columns < order.len() {
                                            ui.add_space(12.);
                                        }
                                    }
                                }
                                GridMode::Table | GridMode::Easy => {
                                    let easy = self.ui_state.grid_mode == GridMode::Easy;
                                    for (position, &si) in order.iter().enumerate() {
                                        let slide = &presentation.slides[si];
                                        let selected = selected_position == Some(position);
                                        let playing = live_position == Some(position);
                                        let response = egui::Frame::new()
                                            .fill(if selected {
                                                Color32::from_rgb(46, 71, 99)
                                            } else {
                                                Color32::from_rgb(37, 37, 37)
                                            })
                                            .inner_margin(7)
                                            .show(ui, |ui| {
                                                ui.horizontal_top(|ui| {
                                                    ui.colored_label(
                                                        group_color(&slide.group),
                                                        format!("{}", position + 1),
                                                    );
                                                    if !easy {
                                                        let (rect, _) = ui.allocate_exact_size(
                                                            Vec2::new(106.0, 60.0),
                                                            Sense::hover(),
                                                        );
                                                        if view_options.checkerboard {
                                                            checkerboard(ui, rect);
                                                        }
                                                        paint_thumbnail(
                                                            &mut self.renderer,
                                                            ui,
                                                            rect,
                                                            slide,
                                                            &RenderOptions::default(),
                                                        );
                                                    }
                                                    ui.vertical(|ui| {
                                                        ui.strong(if slide.group.is_empty() {
                                                            &slide.name
                                                        } else {
                                                            &slide.group
                                                        });
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(slide.plain_text())
                                                                    .size(if easy {
                                                                        22.0
                                                                    } else {
                                                                        13.0
                                                                    }),
                                                            )
                                                            .wrap(),
                                                        );
                                                        if !slide.notes.is_empty() {
                                                            ui.small(
                                                                RichText::new(&slide.notes)
                                                                    .color(MUTED),
                                                            );
                                                        }
                                                    });
                                                    if playing {
                                                        ui.colored_label(
                                                            ORANGE,
                                                            self.tr("LIVE", "В ЭФИРЕ"),
                                                        );
                                                    }
                                                });
                                            })
                                            .response;
                                        let click = ui.interact(
                                            response.rect,
                                            response.id.with("take"),
                                            Sense::click(),
                                        );
                                        if click.clicked() {
                                            take = Some((pi, position));
                                        }
                                        if click.double_clicked() {
                                            edit = Some((pi, si));
                                        }
                                        if let Some(action) = slide_context_menu(
                                            &click,
                                            si,
                                            presentation.slides.len(),
                                            self.workspace.language == "ru",
                                        ) {
                                            menu_action = Some((pi, si, position, action));
                                        }
                                        ui.add_space(4.0);
                                    }
                                }
                            });
                    });
                }
                if let Some(playlist) = &playlist {
                    for section in playlist
                        .sections
                        .iter()
                        .filter(|s| s.before_index == playlist.presentation_ids.len())
                    {
                        self.grid_section(ui, &playlist.id, section);
                    }
                }
            });
        ui.spacing_mut().item_spacing.y = vertical_spacing;
        if let Some((pi, si, position, action)) = menu_action {
            self.selected_presentation = pi;
            self.selected_slide = si;
            self.selected_object = None;
            match action {
                SlideMenuAction::Take => take = Some((pi, position)),
                SlideMenuAction::Edit => edit = Some((pi, si)),
                SlideMenuAction::Duplicate => self.duplicate_slide(si),
                SlideMenuAction::MoveUp | SlideMenuAction::MoveDown => {
                    let next = if matches!(action, SlideMenuAction::MoveUp) {
                        si.checked_sub(1)
                    } else {
                        si.checked_add(1)
                    };
                    if let Some(next) = next
                        && next < self.workspace.presentations[pi].slides.len()
                    {
                        self.checkpoint();
                        self.workspace.presentations[pi].slides.swap(si, next);
                        self.selected_slide = next;
                        self.features.playback_selection = None;
                    }
                }
                SlideMenuAction::Delete => {
                    if self.workspace.presentations[pi].slides.len() > 1 {
                        self.checkpoint();
                        self.workspace.presentations[pi].slides.remove(si);
                        self.selected_slide =
                            si.min(self.workspace.presentations[pi].slides.len() - 1);
                        self.features.playback_selection = None;
                    }
                }
            }
        }
        if let Some((pi, position)) = take {
            self.selected_presentation = pi;
            self.take_order_position(position);
        }
        if let Some((pi, si)) = edit {
            self.selected_presentation = pi;
            self.selected_slide = si;
            self.selected_object = None;
            self.mode = Mode::Edit;
        }
    }
    fn grid_section(&mut self, ui: &mut egui::Ui, playlist: &str, section: &PlaylistSection) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.), Sense::click());
        ui.painter().rect_filled(
            rect,
            0.,
            Color32::from_rgba_unmultiplied(
                section.color[0],
                section.color[1],
                section.color[2],
                section.color[3],
            ),
        );
        ui.painter().text(
            rect.left_center() + Vec2::new(8., 0.),
            egui::Align2::LEFT_CENTER,
            &section.name,
            egui::FontId::new(17., egui::FontFamily::Name("studio-ui-bold".into())),
            Color32::BLACK,
        );
        let button = egui::Rect::from_center_size(
            rect.right_center() - Vec2::new(37., 0.),
            Vec2::new(32., 21.),
        );
        ui.painter()
            .rect_filled(button, 3., Color32::from_white_alpha(60));
        Icon::Settings.paint(ui, button.center(), 21., Color32::from_gray(235));
        if ui
            .interact(
                button,
                ui.id().with(("section-settings", &section.id)),
                Sense::click(),
            )
            .on_hover_text(self.tr("Edit playlist header", "Изменить раздел плейлиста"))
            .clicked()
            || response.double_clicked()
        {
            self.open_playlist_section_editor(playlist, Some(&section.id), section.before_index);
        }
        response.context_menu(|ui| {
            if ui
                .button(self.tr("Edit header…", "Изменить раздел…"))
                .clicked()
            {
                self.open_playlist_section_editor(
                    playlist,
                    Some(&section.id),
                    section.before_index,
                );
                ui.close();
            }
            if ui
                .button(self.tr("Remove header", "Удалить раздел"))
                .clicked()
            {
                self.remove_playlist_section(playlist, &section.id);
                ui.close();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_unnamed_group_slides_use_only_the_first_group_caption() {
        let slides = vec![
            Slide::text("", "A", "Verse 1"),
            Slide::text("", "B", "Verse 1"),
            Slide::text("Named slide", "C", "Verse 1"),
            Slide::text("", "D", "Chorus"),
        ];
        let order = [0, 1, 2, 3];
        assert_eq!(slide_caption(&slides, &order, 0), "Verse 1");
        assert_eq!(slide_caption(&slides, &order, 1), "");
        assert_eq!(slide_caption(&slides, &order, 2), "Named slide");
        assert_eq!(slide_caption(&slides, &order, 3), "Chorus");
        assert_eq!(slide_caption(&slides, &[0, 1, 0], 2), "");
    }
    #[test]
    fn slide_transition_edits_are_undoable_and_do_not_change_unselected_slides() {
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
        app.selected_presentation = 0;
        app.selected_slide = 0;
        app.workspace.presentations[0].slides = vec![
            Slide::text("First", "A", ""),
            Slide::text("Second", "B", ""),
        ];
        let before = serde_json::to_value(&app.workspace).unwrap();
        app.apply_grid_transition(0, 1500, false);
        assert_eq!(app.workspace.presentations[0].slides[0].transition_ms, 1500);
        assert_eq!(app.workspace.presentations[0].slides[1].transition_ms, 350);
        app.undo();
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
        app.apply_grid_transition(0, 2250, true);
        assert!(
            app.workspace.presentations[0]
                .slides
                .iter()
                .all(|slide| slide.transition_ms == 2250)
        );
    }
    #[test]
    fn native_header_footer_sizes_and_scroll_request_do_not_mutate_document() {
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
            let presentation = app.workspace.presentations[0].clone();
            let before = serde_json::to_value(&app.workspace).unwrap();
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1046., 625.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    let top = ui.cursor().top();
                    app.grid_presentation_header(ui, 0, &presentation);
                    assert_eq!(ui.cursor().top() - top, 27.);
                    app.grid_footer(ui);
                    let panel = egui::containers::panel::PanelState::load(
                        &context,
                        egui::Id::new("grid_footer"),
                    )
                    .unwrap();
                    assert_eq!(panel.outer_rect.height(), 27.);
                    assert!(panel.outer_rect.width() <= 1046.);
                },
            );
            output.textures_delta.clear();
            assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
            let playlist = app.workspace.playlists[0].clone();
            app.ui_state.library_scope = LibraryScope::Playlist(playlist.id.clone());
            app.ui_state.grid_scroll_target = Some((playlist.id, 0));
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1046., 625.),
                    )),
                    ..Default::default()
                },
                |ui| app.slide_grid(ui),
            );
            output.textures_delta.clear();
            assert!(app.ui_state.grid_scroll_target.is_none());
            assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
        }
    }

    #[test]
    fn selected_playlist_presentation_scrolls_header_without_spacing_strip() {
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
        let id = app.workspace.presentations[0].id.clone();
        app.workspace.presentations[0].slides = (0..24)
            .map(|index| Slide::text(&format!("Slide {index}"), "Test", "Verse"))
            .collect();
        app.workspace.playlists = vec![Playlist {
            id: "scroll-test".into(),
            name: "Service".into(),
            presentation_ids: vec![id],
            sections: vec![PlaylistSection {
                id: "before".into(),
                name: "Pre Show".into(),
                before_index: 0,
                color: [125, 191, 78, 255],
            }],
        }];
        app.ui_state.library_scope = LibraryScope::Playlist("scroll-test".into());
        app.ui_state.grid_scroll_target = Some(("scroll-test".into(), 0));
        let mut header_tops = vec![];
        for frame in 0..3 {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1046., 625.),
                    )),
                    time: Some(frame as f64),
                    ..Default::default()
                },
                |ui| app.slide_grid(ui),
            );
            header_tops = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill == Color32::from_gray(18) && rect.rect.height() == 27. =>
                    {
                        Some(rect.rect.top())
                    }
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
        }
        assert_eq!(header_tops, vec![0.]);
    }
}
