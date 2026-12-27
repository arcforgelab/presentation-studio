//! Continuous native slide grid and playlist section headers.
use super::*;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct GridViewOptions {
    slide_names: bool,
    group_colors: bool,
    checkerboard: bool,
    by_group: bool,
    background: Color,
    media: bool,
    family: String,
    size: f32,
    fg: Color,
    align: TextAlign,
    vertical: TextVerticalAlign,
    truncation: u8,
}
impl Default for GridViewOptions {
    fn default() -> Self {
        Self {
            slide_names: true,
            group_colors: true,
            checkerboard: true,
            by_group: false,
            background: [0, 0, 0, 255],
            media: false,
            family: "Arial".into(),
            size: 14.,
            fg: [255; 4],
            align: TextAlign::Left,
            vertical: TextVerticalAlign::Top,
            truncation: 1,
        }
    }
}
fn slide_rows(
    slides: &[Slide],
    order: &[usize],
    columns: usize,
    by_group: bool,
) -> Vec<Vec<(usize, usize)>> {
    let mut rows: Vec<Vec<(usize, usize)>> = vec![];
    for (position, i) in order.iter().copied().enumerate() {
        if rows.last().is_none_or(|row| {
            row.len() >= columns || by_group && slides[i].group != slides[order[position - 1]].group
        }) {
            rows.push(Vec::new());
        }
        rows.last_mut().unwrap().push((position, i));
    }
    rows
}
fn draw_text_view(
    renderer: &mut Renderer,
    ui: &mut egui::Ui,
    slide: &Slide,
    canvas: egui::Rect,
    options: &GridViewOptions,
    table: bool,
) {
    if !ui.is_rect_visible(canvas) {
        return;
    }
    let font_size = options.size.clamp(7., 72.);
    let width = (canvas.width() - 8.).max(10.);
    let height = (canvas.height() - 10.).max(10.);
    let raw = slide.plain_text();
    let mut text = presenter_core::RichText {
        font_size,
        font_family: options.family.clone(),
        color: options.fg,
        align: options.align,
        vertical_align: options.vertical,
        text: if table {
            raw.replace(['\r', '\n'], " ")
        } else {
            raw
        },
        ..Default::default()
    };
    let max_lines = (height / (font_size * 1.2)).floor().max(1.) as usize;
    let metrics = renderer.measure_text(&text, width);
    let lines = &metrics.line_ranges;
    if lines.len() > max_lines {
        text.text = match options.truncation {
            0 => format!(
                "…{}",
                text.text
                    .get(lines[lines.len() - max_lines].start..)
                    .unwrap_or_default()
                    .trim_start()
            ),
            1 if max_lines > 1 => {
                let count = max_lines / 2;
                let head = text
                    .text
                    .get(..lines[count - 1].end)
                    .unwrap_or_default()
                    .trim_end();
                let tail = text
                    .text
                    .get(lines[lines.len() - (max_lines - count)].start..)
                    .unwrap_or_default()
                    .trim_start();
                format!("{head}…\n{tail}")
            }
            _ => format!(
                "{}…",
                text.text
                    .get(..lines[max_lines - 1].end)
                    .unwrap_or_default()
                    .trim_end()
            ),
        };
    }
    renderer.paint_text(
        ui,
        egui::Rect::from_min_size(
            canvas.min + Vec2::new(4., if table { 1. } else { 9. }),
            Vec2::new(width, height),
        ),
        &text,
        1.,
    );
}
fn view_popup(ui: &mut egui::Ui, opt: &mut GridViewOptions, mode: GridMode, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    ui.set_width(236.);
    ui.spacing_mut().item_spacing = Vec2::new(4., 6.);
    ui.spacing_mut().interact_size.y = 22.;
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(12.));
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(12.));
    ui.checkbox(&mut opt.by_group, tr("Slides by group", "Слайды по группе"));
    ui.horizontal(|ui| {
        let mut plain = !opt.checkerboard;
        if ui
            .checkbox(
                &mut plain,
                tr("Thumbnail background", "Цвет фона миниатюры"),
            )
            .changed()
        {
            opt.checkerboard = !plain;
        }
        ui.color_edit_button_srgba_unmultiplied(&mut opt.background);
    });
    ui.small(tr(
        "Thumbnail background (preview only)",
        "Цвет фона миниатюры (только при предпросмотре)",
    ));
    if mode != GridMode::Grid {
        ui.separator();
        ui.checkbox(
            &mut opt.media,
            tr(
                "Show media and slide backgrounds",
                "Показывать действия для мультимедиа и цвета фона",
            ),
        );
        ui.label(tr("Font", "Шрифт"));
        ui.horizontal(|ui| {
            ui.add_sized(
                [118., 22.],
                egui::TextEdit::singleline(&mut opt.family).char_limit(64),
            );
            ui.add(
                egui::DragValue::new(&mut opt.size)
                    .range(7.0..=72.)
                    .suffix(" pt"),
            );
            ui.color_edit_button_srgba_unmultiplied(&mut opt.fg);
        });
        ui.horizontal(|ui| {
            for (i, (a, l)) in [
                (TextAlign::Left, tr("Left", "Слева")),
                (TextAlign::Center, tr("Center", "Центр")),
                (TextAlign::Right, tr("Right", "Справа")),
                (TextAlign::Justify, tr("Justify", "По ширине")),
            ]
            .into_iter()
            .enumerate()
            {
                if text_palette::align_button(ui, 54., l, i, opt.align == a) {
                    opt.align = a;
                }
            }
        });
        ui.horizontal(|ui| {
            for (i, (a, l)) in [
                (TextVerticalAlign::Top, tr("Top", "Сверху")),
                (TextVerticalAlign::Middle, tr("Middle", "Посередине")),
                (TextVerticalAlign::Bottom, tr("Bottom", "Снизу")),
            ]
            .into_iter()
            .enumerate()
            {
                if text_palette::align_button(ui, 74., l, i + 4, opt.vertical == a) {
                    opt.vertical = a;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Truncation", "Усечение"));
            let labels = [
                tr("Start", "Начало"),
                tr("Middle", "Середина"),
                tr("End", "Конец"),
            ];
            egui::ComboBox::from_id_salt("truncate")
                .selected_text(labels[opt.truncation.min(2) as usize])
                .width(127.)
                .show_ui(ui, |ui| {
                    for (i, n) in labels.iter().enumerate() {
                        ui.selectable_value(&mut opt.truncation, i as u8, *n);
                    }
                });
        });
    }
    ui.separator();
    ui.checkbox(
        &mut opt.slide_names,
        tr("Show slide names", "Показывать названия слайдов"),
    );
    ui.checkbox(
        &mut opt.group_colors,
        tr("Use group colors", "Использовать цвета групп"),
    );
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
pub(super) fn footer_icon(
    ui: &mut egui::Ui,
    id: &'static str,
    icon: Icon,
    label: &str,
    color: Color32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
    grid_control(ui, rect, id, icon, label, true, color)
}
pub(super) fn transition_segments(
    ui: &mut egui::Ui,
    color: Color32,
    label: &str,
    enabled: bool,
) -> (bool, bool, egui::Response) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(80., 22.), Sense::hover());
    let cut_rect = egui::Rect::from_min_size(rect.min, Vec2::new(20., 22.));
    let fade_rect = cut_rect.translate(Vec2::new(28., 0.));
    let custom_rect = fade_rect.translate(Vec2::new(27., 0.));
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
    for x in [5., 15.] {
        ui.painter().rect_filled(
            egui::Rect::from_center_size(cut_rect.min + Vec2::new(x, 11.), Vec2::new(8., 14.)),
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

/// Compact slider geometry shared by both desktop bins.
pub(super) fn zoom_control(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    label: &str,
) {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(98., 22.), Sense::click_and_drag());
    let slide = rect.shrink2(Vec2::new(5., 0.));
    let old = *value;
    if let Some(pos) = response.interact_pointer_pos() {
        *value = egui::remap_clamp(pos.x, slide.x_range(), range.clone());
    }
    if response.has_focus() {
        let delta = ui.input_mut(|i| {
            let right = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight);
            let left = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft);
            i32::from(right) - i32::from(left)
        });
        *value = (*value + delta as f32 * (*range.end() - *range.start()) / 40.)
            .clamp(*range.start(), *range.end());
    }
    if *value != old {
        response.mark_changed();
    }
    let x = egui::remap_clamp(*value, range, slide.x_range());
    let center = egui::pos2(x, slide.center().y);
    let p = ui.painter();
    p.line_segment(
        [slide.left_center(), slide.right_center()],
        Stroke::new(3., Color32::from_gray(176)),
    );
    p.line_segment(
        [slide.left_center(), center],
        Stroke::new(3., Color32::from_rgb(0, 121, 223)),
    );
    p.circle(
        center,
        6.5,
        Color32::from_white_alpha(if response.hovered() { 194 } else { 124 }),
        Stroke::new(
            1.,
            if response.has_focus() {
                BLUE
            } else {
                Color32::from_gray(211)
            },
        ),
    );
    response.widget_info(|| egui::WidgetInfo::slider(true, *value as f64, label));
    response.on_hover_text(label);
}

impl App {
    fn transition_caption(&self, ui: &mut egui::Ui, ms: u32) {
        let text = if ms == 0 {
            self.tr("Cut 0s", "Стык 0s").into()
        } else {
            format!("{} {}s", self.tr("Fade", "Плавно"), ms as f64 / 1000.)
        };
        ui.small(text);
    }

    pub(super) fn media_transition_controls(&self, ui: &mut egui::Ui) {
        let snapshot = self.client.snapshot();
        let duration = snapshot.state.media_transition_ms;
        ui.push_id("media-transition", |ui| {
            let (cut, fade, custom) = transition_segments(
                ui,
                Color32::from_rgb(152, 101, 210),
                self.tr("Media transition", "Переход медиа"),
                snapshot.connected,
            );
            let mut value = duration;
            if cut || fade {
                value = if cut { 0 } else { 350 };
            }
            egui::Popup::menu(&custom).show(|ui| {
                ui.label(self.tr("Background fade duration", "Длительность смены фона"));
                ui.add(egui::Slider::new(&mut value, 0..=60000).suffix(self.tr(" ms", " мс")));
            });
            if value != duration {
                self.client.command(Command::SetMediaTransition {
                    milliseconds: value,
                });
            }
            self.transition_caption(ui, value);
        });
    }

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
                            let desktop = self.ui_state.desktop_layout;
                            if !desktop || self.selected().is_none() {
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
                                        ui.label(self.tr(
                                            "Live fade duration",
                                            "Длительность перехода показа",
                                        ));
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
                                if self.selected().is_none() {
                                    self.transition_caption(ui, snapshot.state.transition_ms);
                                }
                            }
                            if let Some(presentation) = self.selected().cloned() {
                                ui.push_id("slide-transition", |ui| {
                                    let (cut, fade, custom) = transition_segments(
                                        ui,
                                        if desktop {
                                            ORANGE
                                        } else {
                                            Color32::from_rgb(136, 76, 239)
                                        },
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
                            if desktop {
                                if let Some(slide) = self
                                    .selected()
                                    .and_then(|p| p.slides.get(self.selected_slide))
                                {
                                    self.transition_caption(ui, slide.transition_ms);
                                }
                                if !self.ui_state.media_visible
                                    || self.media_ui.source == media::MediaSource::Catalog
                                {
                                    ui.add_space(5.);
                                    self.media_transition_controls(ui);
                                }
                            }
                            ui.add_space(
                                (ui.available_width()
                                    - if self.ui_state.desktop_layout {
                                        217.
                                    } else {
                                        181.
                                    })
                                .max(0.),
                            );
                            for (mode, icon, en, ru) in [
                                (GridMode::Grid, Icon::Grid, "Grid view", "Сетка"),
                                (GridMode::Easy, Icon::Easy, "Easy view", "Крупный текст"),
                                (GridMode::Table, Icon::Table, "Outline view", "Структура"),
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
                            egui::Popup::from_toggle_button_response(&more)
                                .width(254.)
                                .align(egui::RectAlign::TOP_END)
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                .frame(egui::Frame::popup(ui.style()).fill(DETAIL).inner_margin(8))
                                .show(|ui| {
                                    view_popup(
                                        ui,
                                        &mut self.ui_state.grid_options,
                                        self.ui_state.grid_mode,
                                        self.workspace.language == "ru",
                                    )
                                });
                            if desktop {
                                let label = self.tr("Slide size", "Размер слайдов");
                                zoom_control(
                                    ui,
                                    &mut self.ui_state.thumbnail_width,
                                    120.0..=330.0,
                                    label,
                                );
                            } else {
                                ui.add_sized(
                                    [75., 20.],
                                    egui::Slider::new(
                                        &mut self.ui_state.thumbnail_width,
                                        120.0..=330.0,
                                    )
                                    .show_value(false),
                                );
                            }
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
                "Presentation destination",
                "Слой показа презентации",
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
                offset != 4 || presentation.category != "Theme",
                if offset == 4 && presentation.announcement {
                    GREEN
                } else {
                    MUTED
                },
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
            } else if offset == 4 && presentation.category != "Theme" {
                egui::Popup::menu(&button).show(|ui| {
                    ui.set_min_width(174.);
                    ui.weak(self.tr("Destination", "Слой показа"));
                    for (value, label) in [
                        (false, self.tr("Presentation", "Презентация")),
                        (true, self.tr("Announcements", "Объявления")),
                    ] {
                        if ui
                            .selectable_label(presentation.announcement == value, label)
                            .clicked()
                        {
                            if presentation.announcement != value {
                                self.checkpoint();
                                self.workspace.presentations[index].announcement = value;
                            }
                            ui.close();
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
        self.grid_footer(ui);
        if self.selected().is_none() {
            let rect = egui::Rect::from_center_size(
                ui.available_rect_before_wrap().center(),
                Vec2::splat(100.),
            );
            let response = ui.interact(rect, ui.id().with("create-first"), Sense::click());
            ui.painter().rect_filled(
                rect,
                10.,
                Color32::from_gray(if response.hovered() { 78 } else { 55 }),
            );
            ui.painter().rect_stroke(
                rect,
                10.,
                Stroke::new(1., Color32::from_gray(86)),
                egui::StrokeKind::Inside,
            );
            for v in [Vec2::X, Vec2::Y] {
                ui.painter().line_segment(
                    [rect.center() - v * 16., rect.center() + v * 16.],
                    Stroke::new(3., Color32::from_gray(210)),
                );
            }
            let title = self.tr("Create Presentation", "Создать презентацию");
            ui.painter().text(
                rect.center_bottom() + Vec2::new(0., 12.),
                egui::Align2::CENTER_TOP,
                title,
                egui::FontId::proportional(13.5),
                MUTED,
            );
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
            if response.clicked() {
                self.begin_presentation();
            }
            response.context_menu(|ui| {
                if ui
                    .button(self.tr("New Presentation", "Новая презентация"))
                    .clicked()
                {
                    self.begin_presentation();
                    ui.close();
                }
                if ui
                    .button(self.tr("Import workspace…", "Импорт рабочей области…"))
                    .clicked()
                {
                    self.import_workspace();
                    ui.close();
                }
                if ui
                    .button(self.tr("Add sample playlist", "Добавить пример плейлиста"))
                    .clicked()
                {
                    self.add_sample_content();
                    ui.close();
                }
            });
            return;
        }
        let view_options = self.ui_state.grid_options.clone();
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
        if presentations.is_empty()
            && let Some(playlist) = &playlist
        {
            let mut add = None;
            ui.vertical_centered(|ui| {
                ui.add_space(42.);
                ui.heading(&playlist.name);
                ui.weak(self.tr(
                    "Add a presentation from the library or create one.",
                    "Выберите презентацию из библиотеки или создайте новую.",
                ));
                ui.add_space(9.);
                if ui
                    .button(self.tr("New presentation", "Новая презентация"))
                    .clicked()
                {
                    self.begin_presentation();
                }
                ui.menu_button(
                    self.tr("Add from library…", "Из библиотеки…"),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(305.)
                            .show(ui, |ui| {
                                for (i, p) in self.workspace.presentations.iter().enumerate() {
                                    if ui.button(&p.name).clicked() {
                                        add = Some(i);
                                        ui.close();
                                    }
                                }
                            });
                    },
                );
            });
            if let Some(index) = add {
                self.checkpoint();
                self.reveal_added_presentation(index, true);
            }
            return;
        }
        let live = self.client.snapshot().state;
        let mut action_drop = None;
        let mut take = None;
        let mut edit = None;
        let mut menu_action = None;
        let mut selected_range = None;
        let mut slide_drop = None;
        let mut media_drop = None;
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
                        let in_occurrence=playlist.as_ref().is_none_or(|p| self.ui_state.library_occurrence.as_ref().is_none_or(|(id,i)|id!=&p.id || *i==occurrence));
                        let selection=self.ui_state.slide_selection.clone();
                        let is_selected=|position:usize,slide:&Slide|{
                            in_occurrence && (if selection.active(&presentation.id) {
                                selection.contains(&presentation.id,&slide.id)
                            }else{selected_position==Some(position)})
                        };
                        let current=if presentation.announcement {
                            live.overlays.get(&Layer::Announcements).and_then(|s|s.last())
                        }else{live.current.as_ref()};
                        let live_occurrence=if presentation.announcement{&self.ui_state.live_announcement_occurrence}else{&self.ui_state.live_occurrence};
                        let remembered=live_occurrence.as_ref().filter(|(_,_,slide,_)|current.is_some_and(|s|&s.id==slide));
                        let active_occurrence=playlist.as_ref().is_none_or(|list|{
                            let active=remembered.filter(|(id,i,_,_)|id==&list.id && list.presentation_ids.get(*i)==Some(&presentation.id))
                                .map(|(_,i,_,_)|*i).or_else(||list.presentation_ids.iter().position(|id|id==&presentation.id));
                            active==Some(occurrence)
                        });
                        let live_position=current.filter(|_|active_occurrence)
                            .and_then(|current|presentation.slides.iter().position(|s|s.id==current.id))
                            .and_then(|index|arrangement_cursor(&order,index,remembered.map(|(_,_,_,i)|*i)));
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
                        let desktop=self.ui_state.desktop_layout;
                        let mode=self.ui_state.grid_mode;
                        let margin=if desktop&&mode==GridMode::Table{egui::Margin::symmetric(2,4)}else if desktop {egui::Margin::symmetric(9,9)}else{egui::Margin::symmetric(20,13)};
                        egui::Frame::new()
                            .inner_margin(margin)
                            .show(ui, |ui| match mode {
                                GridMode::Grid | GridMode::Easy if desktop||mode==GridMode::Grid => {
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
                                    let rows=slide_rows(&presentation.slides,&order,columns,view_options.by_group);
                                    for (row_index,chunk) in rows.iter().enumerate(){
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 12.0;
                                            for &(position, si) in chunk {
                                                let slide = &presentation.slides[si];
                                                let playing = live_position == Some(position);
                                                let selected = is_selected(position,slide);
                                                let color=self.workspace.settings.labels.iter().find(|s|s.name==slide.name&&s.color[3]!=0)
                                                    .or_else(||self.workspace.settings.group(&slide.group)).filter(|s|s.color[3]>0)
                                                    .map_or_else(||group_color(&slide.group),|s|Color32::from_rgba_unmultiplied(s.color[0],s.color[1],s.color[2],s.color[3]));
                                                ui.vertical(|ui| {
                                                    ui.set_width(width);
                                                    ui.spacing_mut().item_spacing.y = 0.0;
                                                    let height = width * slide.height.max(1.0)
                                                        / slide.width.max(1.0);
                                                    let (rect, response) = ui.allocate_exact_size(
                                                        Vec2::new(width, height + 18.0),
                                                        Sense::click_and_drag(),
                                                    );
                                                    if self.ui_state.grid_reveal_slide.as_ref()==Some(&slide.id){
                                                        response.scroll_to_me(Some(egui::Align::Center));
                                                        self.ui_state.grid_reveal_slide=None;
                                                    }
                                                    let canvas = egui::Rect::from_min_max(
                                                        rect.min,
                                                        egui::pos2(
                                                            rect.right(),
                                                            rect.bottom() - 18.0,
                                                        ),
                                                    );
                                                    if mode==GridMode::Easy{
                                                        let [r,g,b,a]=view_options.background;
                                                        ui.painter().rect_filled(canvas,0.,Color32::from_rgba_unmultiplied(r,g,b,a));
                                                        if view_options.media {
                                                            let [r,g,b,a]=slide.background;ui.painter().rect_filled(canvas,0.,Color32::from_rgba_unmultiplied(r,g,b,a));
                                                            if let Some(asset)=slide.media.as_ref().filter(|a|!a.presentation.foreground){self.posters.paint(ui,canvas,asset,0.);}
                                                        }
                                                        draw_text_view(&mut self.renderer,ui,slide,canvas,&view_options,false);
                                                        if view_options.media && let Some(asset)=slide.media.as_ref().filter(|a|a.presentation.foreground){self.posters.paint(ui,canvas,asset,0.);}
                                                    }else{
                                                    if view_options.checkerboard {
                                                        checkerboard(ui, canvas);
                                                    }else{let [r,g,b,a]=view_options.background;ui.painter().rect_filled(canvas,0.,Color32::from_rgba_unmultiplied(r,g,b,a));}
                                                    paint_media_thumbnail(&mut self.renderer, &mut self.posters, ui, canvas, slide);
                                                    }
                                                    cue_badges(ui,slide,canvas);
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
                                                    let number=ui.painter().text(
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
                                                    let mut job=egui::text::LayoutJob::simple_singleline(
                                                        title,egui::FontId::proportional(12.),Color32::WHITE);
                                                    job.wrap.max_width=(footer.right()-number.right()-8.).max(1.);
                                                    job.wrap.max_rows=1;
                                                    job.wrap.overflow_character=Some('…');
                                                    let galley=ui.painter().layout_job(job);
                                                    ui.painter().with_clip_rect(footer.intersect(ui.clip_rect())).galley(
                                                        egui::pos2(number.right()+4.,footer.center().y-galley.size().y/2.),
                                                        galley,Color32::WHITE);
                                                    if let Some(media)=&slide.media{
                                                        let badge=egui::Rect::from_min_size(canvas.min+Vec2::splat(2.),Vec2::splat(16.));
                                                        ui.painter().rect_filled(badge,2.,Color32::from_black_alpha(180));
                                                        let icon=match media.kind{MediaKind::Video=>Icon::Video,MediaKind::Image=>Icon::Media,MediaKind::Audio=>Icon::Audio};
                                                        icon.paint(ui,badge.center(),13.,Color32::WHITE);
                                                    }
                                                    if slide.behavior.hot_key.is_none() && (position==0||presentation.slides[order[position-1]].group!=slide.group)
                                                        && let Some(group)=self.workspace.settings.group(&slide.group)&&!group.key.is_empty(){
                                                        let badge=egui::Rect::from_min_size(canvas.min+Vec2::new(if slide.media.is_some(){20.}else{2.},2.),Vec2::splat(16.));
                                                        ui.painter().rect_filled(badge,2.,Color32::from_rgb(252,168,53));
                                                        ui.painter().text(badge.center(),egui::Align2::CENTER_CENTER,&group.key,egui::FontId::proportional(12.5),Color32::BLACK);
                                                    }
                                                    if !slide.notes.is_empty(){
                                                        let badge=egui::Rect::from_min_size(canvas.right_top()+Vec2::new(-18.,2.),Vec2::splat(16.));
                                                        ui.painter().rect_filled(badge,2.,Color32::from_black_alpha(180));
                                                        Icon::Notes.paint(ui,badge.center(),13.,Color32::WHITE);
                                                    }
                                                    ui.painter().rect_stroke(
                                                        rect.expand(1.5),
                                                        1.0,
                                                        Stroke::new(
                                                            if playing { 2.5 } else if desktop&&selected{4.0}else{1.0},
                                                            if playing {
                                                                if presentation.announcement{GREEN}else{ORANGE}
                                                            } else if selected {
                                                                if desktop{Color32::from_rgb(0,122,246)}else{BLUE}
                                                            } else {
                                                                Color32::from_rgb(72, 72, 72)
                                                            },
                                                        ),
                                                        egui::StrokeKind::Outside,
                                                    );
                                                    if response.drag_started(){
                                                        let slides=if selection.contains(&presentation.id,&slide.id){
                                                            presentation.slides.iter().filter(|s|selection.contains(&presentation.id,&s.id)).map(|s|s.id.clone()).collect()
                                                        }else{vec![slide.id.clone()]};
                                                        response.dnd_set_drag_payload(slide_selection::SlideDrag{presentation:presentation.id.clone(),slides});
                                                    }
                                                    if response.dnd_hover_payload::<slide_selection::SlideDrag>().is_some(){
                                                        let after=ui.input(|i|i.pointer.hover_pos().is_some_and(|p|p.x>rect.center().x));
                                                        ui.painter().vline(if after{rect.right()+5.}else{rect.left()-5.},rect.y_range(),Stroke::new(3.,BLUE));
                                                        if let Some(payload)=response.dnd_release_payload::<slide_selection::SlideDrag>(){
                                                            slide_drop=Some((payload,presentation.id.clone(),si+usize::from(after),ui.input(|i|i.modifiers.alt||i.modifiers.command)));
                                                        }
                                                    }
                                                    if let Some(action)=response.dnd_release_payload::<views::DropAction>(){
                                                        action_drop=Some((slide.id.clone(),(*action).clone()));
                                                    }
                                                    if self.workspace.settings.cues.contains_key(&slide.id){
                                                        Icon::Lightning.paint(ui,canvas.right_top()+Vec2::new(-12.,10.),16.,ORANGE);
                                                    }
                                                    if response.dnd_hover_payload::<media::MediaDrag>().is_some(){
                                                        ui.painter().rect_stroke(rect,1.,Stroke::new(2.,GREEN),egui::StrokeKind::Inside);
                                                        if let Some(payload)=response.dnd_release_payload::<media::MediaDrag>(){
                                                            media_drop=Some((pi,si,payload.asset.clone()));
                                                        }
                                                    }
                                                    if response.clicked() {
                                                        if let Some(playlist) = &playlist {
                                                            self.ui_state.library_occurrence = Some(
                                                                (playlist.id.clone(), occurrence),
                                                            );
                                                        }
                                                        let mods=ui.input(|i|i.modifiers);
                                                        if mods.shift || mods.command || mods.ctrl || mods.alt {
                                                            selected_range=Some((pi,position,mods));
                                                        }else if !response.double_clicked() { take=Some((pi,position)); }
                                                    }
                                                    if response.double_clicked() && ui.input(|i|i.modifiers.is_none()) {
                                                        edit = Some((pi, si));
                                                    }
                                                    if response.secondary_clicked(){
                        if let Some(playlist)=&playlist{self.ui_state.library_occurrence=Some((playlist.id.clone(),occurrence));}
                        if !self.ui_state.slide_selection.contains(&presentation.id,&slide.id){selected_range=Some((pi,position,egui::Modifiers::NONE));}
                    }
                    if let Some(action)=if desktop {self.slide_popup(&response,slide,presentation.slides.len()).map(SlideMenuAction::Desktop)}
                    else {slide_context_menu(&response,si,presentation.slides.len(),self.workspace.language=="ru")} {
                                                        menu_action =
                                                            Some((pi, si, position, action));
                                                    }
                                                });
                                            }
                                        });
                                        if row_index+1<rows.len(){
                                            ui.add_space(12.);
                                        }
                                    }
                                }
                                GridMode::Table | GridMode::Easy | GridMode::Grid => {
                                    let easy = self.ui_state.grid_mode == GridMode::Easy;
                                    for (position, &si) in order.iter().enumerate() {
                                        let slide = &presentation.slides[si];
                                        let selected = is_selected(position,slide);
                                        let playing = live_position == Some(position);
                                        let response=if desktop{
                                            let (r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),94.),Sense::hover());
                                            let body=egui::Rect::from_min_max(r.min+Vec2::new(26.,2.),r.max-Vec2::splat(2.));
                                            let num=egui::Rect::from_min_size(r.min,Vec2::new(25.,r.height()));
                                            ui.painter().rect_filled(num,0.,Color32::from_gray(109));
                                            ui.painter().text(num.center(),egui::Align2::CENTER_CENTER,format!("{}",position+1),egui::FontId::proportional(12.),Color32::WHITE);
                                            let thumb=egui::Rect::from_min_size(body.min,Vec2::new(160.,90.));
                                            let detail=egui::Rect::from_min_max(thumb.right_top(),body.max);
                                            if view_options.checkerboard{checkerboard(ui,thumb);}else{let [r,g,b,a]=view_options.background;ui.painter().rect_filled(thumb,0.,Color32::from_rgba_unmultiplied(r,g,b,a));}
                                            paint_media_thumbnail(&mut self.renderer, &mut self.posters, ui, thumb, slide);
                                            cue_badges(ui,slide,thumb);
                                            let bg=if playing{Color32::from_rgb(67,50,34)}else if selected{Color32::from_rgb(0,122,246)}else{Color32::from_gray(30)};
                                            ui.painter().rect_filled(detail,0.,bg);
                                            ui.painter().line_segment([r.left_bottom(),r.right_bottom()],Stroke::new(1.,Color32::from_gray(65)));
                                            let title=if !slide.name.is_empty() && view_options.slide_names{slide.name.as_str()}
                                                else if position>0 && presentation.slides[order[position-1]].group==slide.group{""}
                                                else if slide.group.is_empty(){self.tr("Group","Группа")}else{&slide.group};
                                            if !title.is_empty(){ui.painter().text(detail.min+Vec2::new(11.,6.),egui::Align2::LEFT_TOP,title,egui::FontId::proportional(12.),Color32::from_gray(229));}
                                            let frame=egui::Rect::from_min_max(detail.min+Vec2::new(7.,if title.is_empty(){6.}else{25.}),detail.max);
                                            if frame.width()>10.{draw_text_view(&mut self.renderer,ui,slide,frame,&view_options,true);}
                                            if playing{ui.painter().rect_stroke(body,0.,Stroke::new(2.,if presentation.announcement{GREEN}else{ORANGE}),egui::StrokeKind::Outside);}
                                            response
                                        }else{egui::Frame::new()
                                            .stroke(if playing&&desktop{Stroke::new(2.,if presentation.announcement{GREEN}else{ORANGE})}else{Stroke::NONE})
                                            .fill(if playing&&desktop{Color32::from_rgb(65,50,35)}else if selected {
                                                Color32::from_rgb(46, 71, 99)
                                            } else {
                                                Color32::from_rgb(37, 37, 37)
                                            })
                                            .inner_margin(if desktop{2}else{7})
                                            .show(ui, |ui| {
                                                ui.set_min_width(ui.available_width());
                                                ui.horizontal_top(|ui| {
                                                    ui.colored_label(
                                                        if desktop{Color32::WHITE}else{group_color(&slide.group)},
                                                        format!("{}", position + 1),
                                                    );
                                                    if !easy {
                                                        let (rect, _) = ui.allocate_exact_size(
                                                            if desktop{Vec2::new(160.,90.)}else{Vec2::new(106.0, 60.0)},
                                                            Sense::hover(),
                                                        );
                                                        if view_options.checkerboard {
                                                            checkerboard(ui, rect);
                                                        }
                                                        paint_media_thumbnail(&mut self.renderer, &mut self.posters, ui, rect, slide);
                                                        cue_badges(ui,slide,rect);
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
                                                    if playing&&!desktop {
                                                        ui.colored_label(
                                                            ORANGE,
                                                            self.tr("LIVE", "В ЭФИРЕ"),
                                                        );
                                                    }
                                                });
                                            })
                                            .response};
                                        if self.ui_state.grid_reveal_slide.as_ref()==Some(&slide.id){
                                            response.scroll_to_me(Some(egui::Align::Center));
                                            self.ui_state.grid_reveal_slide=None;
                                        }
                                        let click = ui.interact(
                                            response.rect,
                                            response.id.with("take"),
                                            Sense::click(),
                                        );
                                        if let Some(action)=click.dnd_release_payload::<views::DropAction>(){
                                            action_drop=Some((presentation.slides[si].id.clone(),(*action).clone()));
                                        }
                                        if click.clicked() {
                                            if let Some(playlist)=&playlist{self.ui_state.library_occurrence=Some((playlist.id.clone(),occurrence));}
                                            let mods=ui.input(|i|i.modifiers);
                                            if mods.shift || mods.command || mods.ctrl || mods.alt { selected_range=Some((pi,position,mods)); }
                                            else if !click.double_clicked(){take=Some((pi,position));}
                                        }
                                        if click.double_clicked() && ui.input(|i|i.modifiers.is_none()) {
                                            edit = Some((pi, si));
                                        }
                                        if click.secondary_clicked(){
                        if let Some(playlist)=&playlist{self.ui_state.library_occurrence=Some((playlist.id.clone(),occurrence));}
                        if !self.ui_state.slide_selection.contains(&presentation.id,&slide.id){selected_range=Some((pi,position,egui::Modifiers::NONE));}
                    }
                    if let Some(action)=if desktop {self.slide_popup(&click,slide,presentation.slides.len()).map(SlideMenuAction::Desktop)}
                    else {slide_context_menu(&click,si,presentation.slides.len(),self.workspace.language=="ru")} {
                                            menu_action = Some((pi, si, position, action));
                                        }
                                        if !desktop{ui.add_space(4.0);}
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
        if let Some((id, action)) = action_drop {
            self.begin_slide_action(id, action);
        }
        if let Some((payload, destination, at, copy)) = slide_drop {
            self.drop_slides(&payload, &destination, at, copy);
        }
        if let Some((pi, si, asset)) = media_drop
            && let Some(asset) = self.workspace.media.iter().find(|m| m.id == asset).cloned()
        {
            self.checkpoint();
            self.workspace.presentations[pi].slides[si].media = Some(asset);
        }
        if let Some((pi, position, mods)) = selected_range {
            let p = &self.workspace.presentations[pi];
            let order = features::arrangement_order(p, p.selected_arrangement.as_deref());
            self.select_slide_range(pi, position, &order, mods.shift, mods.command || mods.ctrl);
        }
        if let Some((pi, si, position, action)) = menu_action {
            let p = &self.workspace.presentations[pi];
            if !self
                .ui_state
                .slide_selection
                .contains(&p.id, &p.slides[si].id)
            {
                self.ui_state.slide_selection.clear();
            }
            self.selected_presentation = pi;
            self.selected_slide = si;
            self.selected_object = None;
            match action {
                SlideMenuAction::Desktop(a) => self.cue_action(ui.ctx(), a),
                SlideMenuAction::Take => take = Some((pi, position)),
                SlideMenuAction::Edit => edit = Some((pi, si)),
                SlideMenuAction::Duplicate => self.insert_slide_copies(self.selected_slides()),
                SlideMenuAction::MoveUp | SlideMenuAction::MoveDown => {
                    self.move_selected_slides(matches!(action, SlideMenuAction::MoveDown))
                }
                SlideMenuAction::Delete => self.delete_selected_slides(),
            }
        }
        if let Some((pi, position)) = take {
            self.ui_state.slide_selection.clear();
            self.selected_object = None;
            self.selected_presentation = pi;
            self.take_order_position(position);
        }
        if let Some((pi, si)) = edit {
            self.ui_state.slide_selection.clear();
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
