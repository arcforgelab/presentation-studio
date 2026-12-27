//! The Stage editor is part of the operator's main surface on desktop.
//! It works on the same isolated draft and commit path as compact mode.
use super::*;
use crate::ui::Icon;
use egui::{Align, Align2, Color32 as C, Layout, Sense, Stroke, Ui, vec2};
pub(crate) fn rulers(ui: &Ui, rect: egui::Rect, canvas: egui::Rect, scale: f32) {
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(
        egui::Rect::from_min_size(rect.min, vec2(rect.width(), 18.)),
        0.,
        C::from_gray(25),
    );
    p.rect_filled(
        egui::Rect::from_min_size(rect.min, vec2(17., rect.height())),
        0.,
        C::from_gray(25),
    );
    let ink = C::from_gray(188);
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    // Leave enough space even for five-digit labels on large display layouts.
    let step = [
        1., 2., 5., 10., 25., 50., 100., 250., 500., 1000., 2500., 5000.,
    ]
    .into_iter()
    .find(|step| scale * step >= 4.)
    .unwrap_or(10000.);
    for vertical in [false, true] {
        let (start, end, origin) = if vertical {
            (rect.top() + 18., rect.bottom(), canvas.top())
        } else {
            (rect.left() + 17., rect.right(), canvas.left())
        };
        let lo = ((start - origin) / scale / step).ceil() as i32;
        let hi = (((end - origin) / scale / step).floor() as i32).min(lo.saturating_add(800));
        for i in lo..=hi {
            let position = origin + i as f32 * scale * step;
            let at = if vertical {
                egui::pos2(rect.left(), position)
            } else {
                egui::pos2(position, rect.top())
            };
            let length = if i % 10 == 0 {
                8.
            } else if i % 5 == 0 {
                6.
            } else {
                4.
            };
            let v = if vertical { vec2(1., 0.) } else { vec2(0., 1.) };
            p.line_segment([at, at + length * v], Stroke::new(1., ink));
            if i % 10 == 0 && !vertical {
                p.text(
                    at + vec2(2., 8.),
                    Align2::LEFT_TOP,
                    format!("{}", (i as f32 * step) as i32),
                    egui::FontId::proportional(9.),
                    ink,
                );
            }
        }
    }
}
pub(crate) fn preview(ru: bool) -> LiveState {
    let mut live = LiveState {
        current: Some(Slide::text(
            if ru {
                "Текущий слайд"
            } else {
                "Current"
            },
            if ru {
                "Текущий слайд\nТекст"
            } else {
                "Current Slide\nText"
            },
            if ru { "Куплет" } else { "Verse" },
        )),
        next: Some(Slide::text(
            if ru {
                "Следующий слайд"
            } else {
                "Next"
            },
            if ru {
                "Следующий слайд Текст"
            } else {
                "Next Slide Text"
            },
            if ru { "Припев" } else { "Chorus" },
        )),
        video_remaining_seconds: Some(45296),
        audio_remaining_seconds: Some(274),
        capture_status: if ru {
            "Запись (пример)"
        } else {
            "Recording (sample)"
        }
        .into(),
        presentation_name: if ru {
            "Презентация"
        } else {
            "Presentation"
        }
        .into(),
        ..Default::default()
    };
    if let Some(current) = &mut live.current {
        current.notes = if ru {
            "Заметки текущего слайда"
        } else {
            "Current slide notes"
        }
        .into();
    }
    if let Some(next) = &mut live.next {
        next.notes = if ru {
            "Заметки следующего слайда"
        } else {
            "Next slide notes"
        }
        .into();
    }
    live.timers.push(ShowTimer {
        timing: Default::default(),
        local_minute: None,
        id: "stage-editor-preview".into(),
        name: "Segment Countdown".into(),
        duration_seconds: 300.,
        remaining_seconds: 300.,
        running: false,
    });
    live
}
// Only the editor receives placeholder media. Never put the sample assets in
// the workspace, the operator's live preview or the output configuration.
pub(super) fn marker_preview(sample: &mut LiveState, state: Option<&LiveState>, ru: bool) -> bool {
    if let Some(live) = state.filter(|s| {
        s.audio.is_some() || s.media.as_ref().is_some_and(|m| m.kind == MediaKind::Video)
    }) {
        sample.media.clone_from(&live.media);
        sample.audio.clone_from(&live.audio);
        sample.video_position = live.video_position;
        sample.audio_position = live.audio_position;
        return false;
    }
    let example = |id: &str, kind| MediaAsset {
        markers: [
            (0, "Intro", "Вступление"),
            (30000, "Verse", "Куплет"),
            (60000, "Chorus", "Припев"),
            (120000, "Outro", "Финал"),
        ]
        .into_iter()
        .map(|(source_ms, en, local)| PlaybackMarker {
            id: format!("{id}-{source_ms}"),
            name: if ru { local } else { en }.into(),
            color: [255; 4],
            source_ms,
            actions: vec![],
        })
        .collect(),
        id: id.into(),
        name: id.into(),
        kind,
        path: String::new(),
        looping: false,
        muted: true,
        presentation: Default::default(),
    };
    sample.media = Some(example("stage-example-video", MediaKind::Video));
    sample.audio = Some(example("stage-example-audio", MediaKind::Audio));
    sample.video_position = Some(StageMediaPosition {
        source_ms: 45000,
        end_ms: Some(150000),
    });
    sample.audio_position = Some(StageMediaPosition {
        source_ms: 38000,
        end_ms: Some(150000),
    });
    true
}

pub(super) fn stage_toolbar(
    ui: &mut Ui,
    bounds: egui::Rect,
    layout: &mut StageLayout,
    selected: &mut Option<String>,
    live: &LiveState,
    ru: bool,
) {
    let tr = |e, r| if ru { r } else { e };
    let tools = [
        (
            Icon::Slide,
            tr(
                "Insert current slide object",
                "Вставить объект текущего слайда",
            ),
        ),
        (
            Icon::Next,
            tr(
                "Insert next slide object",
                "Вставить объект следующего слайда",
            ),
        ),
        (Icon::Monitor, tr("Screen preview", "Предпросмотр экрана")),
        (Icon::Timer, tr("Timers", "Таймеры")),
        (
            Icon::Timeline,
            tr("Playback markers", "Маркеры воспроизведения"),
        ),
        (Icon::Text, tr("Insert text", "Вставить текст")),
        (Icon::Theme, tr("Shapes", "Фигуры")),
        (
            Icon::Edit,
            tr("Draw a custom shape", "Нарисовать произвольную фигуру"),
        ),
        (Icon::Circle, tr("Fill", "Заливка")),
        (Icon::More, tr("More", "Ещё")),
    ];
    let width = (bounds.width() - 48.).clamp(1., 818.);
    let bar = egui::Rect::from_center_size(bounds.center_top() + vec2(0., 47.), vec2(width, 40.));
    ui.painter().rect_filled(bar, 5., C::from_gray(35));
    let slot = (width - 8.) / tools.len() as f32;
    for (i, (icon, title)) in tools.into_iter().enumerate() {
        let center = bar.left_center() + vec2(4. + (i as f32 + 0.5) * slot, 0.);
        if matches!(icon, Icon::Timer | Icon::Text | Icon::More) {
            ui.painter().vline(
                center.x - slot * 0.5,
                bar.shrink(7.).y_range(),
                Stroke::new(1., C::from_gray(74)),
            );
        }
        let rect = egui::Rect::from_center_size(center, vec2((slot - 6.).max(1.), 30.));
        if matches!(icon, Icon::Edit) {
            let hit = ui
                .interact(rect, ui.id().with("stage-pen"), Sense::click())
                .on_hover_text(title);
            if hit.clicked() {
                crate::editor::shapes::start(ui.ctx(), &layout.slide, true);
            }
            if crate::editor::shapes::active(ui.ctx()) {
                ui.painter().rect_filled(rect, 4., crate::ui::BLUE);
            } else if hit.hovered() {
                ui.painter().rect_filled(rect, 4., C::from_gray(65));
            }
            icon.paint(ui, center, 20., C::from_gray(235));
            continue;
        }
        let button = if matches!(icon, Icon::Monitor) {
            let response = ui.interact(rect, ui.id().with("stage-screen-preview"), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, 4., C::from_gray(65));
            }
            icon.paint(ui, center, 20., C::from_gray(235));
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
            response
        } else {
            ui.place(rect, egui::Button::new(icon.text(20.)).frame(false))
        }
        .on_hover_text(title);
        if matches!(icon, Icon::Text) {
            if button.clicked() {
                insert_text(layout, selected, tr("New text", "Новый текст"), None);
            }
            continue;
        }
        egui::Popup::menu(&button).show(|ui| match icon {
            Icon::Monitor => stage_screen_menu(ui, layout, selected, live, ru),
            Icon::Timeline => {
                for (label, source) in marker_choices(ru) {
                    if ui.button(label).clicked() {
                        let name = marker_layer_name(&source, ru).unwrap_or(label);
                        insert_text(layout, selected, name, Some(source));
                        ui.close();
                    }
                }
            }
            Icon::Theme => stage_shapes_menu(ui, layout, selected, ru),
            Icon::Circle => {
                ui.horizontal(|ui| {
                    ui.label(tr("Layout background", "Фон схемы"));
                    ui.color_edit_button_srgba_unmultiplied(&mut layout.slide.background);
                });
                if let Some(object) = layout
                    .slide
                    .objects
                    .iter_mut()
                    .find(|o| Some(&o.id) == selected.as_ref())
                    && !layout.bindings.iter().any(|b| {
                        b.object_id == object.id
                            && matches!(b.source, StageSource::ScreenPreview { .. })
                    })
                {
                    ui.separator();
                    crate::editor::inspector::appearance(ui, object, ru);
                }
            }
            Icon::More => {
                for source in [StageSource::StageMessage, StageSource::Presentation] {
                    let label = stage_source_label(&source, ru);
                    if ui.button(label).clicked() {
                        insert_text(layout, selected, label, Some(source));
                        ui.close();
                    }
                }
                for (group, label) in [(true, tr("Group", "Группа")), (false, tr("Label", "Ярлык"))]
                {
                    ui.menu_button(label, |ui| {
                        for (next, title) in [
                            (false, tr("Current slide", "Текущий слайд")),
                            (true, tr("Next slide", "Следующий слайд")),
                        ] {
                            if ui.button(title).clicked() {
                                let source = if group {
                                    StageSource::GroupName { next }
                                } else {
                                    StageSource::SlideLabel { next }
                                };
                                insert_text(
                                    layout,
                                    selected,
                                    &format!("{label} · {title}"),
                                    Some(source),
                                );
                                ui.close();
                            }
                        }
                    });
                }
                let label = stage_source_label(&StageSource::CaptureStatus, ru);
                if ui.button(label).clicked() {
                    insert_text(layout, selected, label, Some(StageSource::CaptureStatus));
                    ui.close();
                }
                ui.separator();
                ui.menu_button(tr("Arrange", "Компоновка"), |ui| {
                    stage_object_commands(ui, layout, selected, ru)
                });
            }
            Icon::Timer => {
                ui.set_width(if ru { 260. } else { 218. });
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() * 0.55).max(80.))
                    .show(ui, |ui| {
                        for timer in &live.timers {
                            if ui
                                .add(egui::Button::new(&timer.name).truncate())
                                .on_hover_text(&timer.name)
                                .clicked()
                            {
                                insert_text(
                                    layout,
                                    selected,
                                    &timer.name,
                                    Some(StageSource::Timer {
                                        timer_id: timer.id.clone(),
                                        format: StageTimerFormat::MinutesSeconds,
                                    }),
                                );
                                ui.close();
                            }
                        }
                        if live.timers.is_empty()
                            && ui.button(tr("First timer", "Первый таймер")).clicked()
                        {
                            insert_text(
                                layout,
                                selected,
                                tr("First timer", "Первый таймер"),
                                Some(StageSource::FirstTimer),
                            );
                            ui.close();
                        }
                    });
                ui.separator();
                for (label, source) in [
                    (
                        tr("System clock", "Системные часы"),
                        StageSource::Clock {
                            format: StageClockFormat::HoursMinutesSeconds24,
                        },
                    ),
                    (
                        tr("Video countdown", "Оставшееся время видео"),
                        StageSource::VideoRemaining,
                    ),
                    (
                        stage_source_label(&StageSource::AudioRemaining, ru),
                        StageSource::AudioRemaining,
                    ),
                ] {
                    if ui.button(label).clicked() {
                        insert_text(layout, selected, label, Some(source));
                        ui.close();
                    }
                }
            }
            Icon::Slide | Icon::Next => {
                let next = matches!(icon, Icon::Next);
                for (label, source) in [
                    (
                        tr("Text", "Текст"),
                        StageSource::SlideText {
                            next,
                            source: StageTextSource::Text,
                            transform: StageTextTransform::None,
                        },
                    ),
                    (
                        tr("Preview image", "Изображение предпросмотра"),
                        StageSource::SlideImage { next },
                    ),
                    (
                        tr("Notes", "Примечания"),
                        StageSource::SlideText {
                            next,
                            source: StageTextSource::Notes,
                            transform: StageTextTransform::None,
                        },
                    ),
                ] {
                    if ui.button(label).clicked() {
                        let name = if next {
                            tr("Next slide", "Следующий слайд")
                        } else {
                            tr("Current slide", "Текущий слайд")
                        };
                        insert_text(layout, selected, &format!("{name} · {label}"), Some(source));
                        ui.close();
                    }
                }
            }
            _ => {}
        });
    }
}
impl App {
    pub(crate) fn stage_editor_can_leave(&mut self, ctx: &egui::Context) -> bool {
        if !self.show_stage_editor || !self.ui_state.desktop_layout {
            return true;
        }
        let draft = ctx.data(|d| d.get_temp::<StageDraft>(egui::Id::new("stage-editor-draft")));
        if let Some(draft) = draft
            && draft.document != draft.baseline
        {
            self.notify(
                self.tr(
                    "Save or cancel the Stage draft first.",
                    "Сначала сохраните или отмените изменения схемы сцены.",
                )
                .into(),
                true,
            );
            return false;
        }
        true
    }
    pub(crate) fn stage_menu_commands(&self, ui: &mut Ui) {
        let key = egui::Id::new("stage-editor-draft");
        let Some(mut draft) = ui.data(|d| d.get_temp::<StageDraft>(key)) else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let old = draft.snapshot();
        if let Some(layout) = draft
            .document
            .layouts
            .iter_mut()
            .find(|s| Some(&s.id) == draft.selected.as_ref())
        {
            ui.menu_button(self.tr("Insert", "Вставка"), |ui| {
                let mut conn = self.client.snapshot();
                screen_inputs(&mut conn, &self.workspace);
                stage_insert_menu(ui, layout, &mut draft.object, &conn.state, ru)
            });
            ui.menu_button(self.tr("Arrange", "Компоновка"), |ui| {
                stage_object_commands(ui, layout, &mut draft.object, ru)
            });
            if draft.document != old.document {
                draft.record(old);
            }
        }
        ui.data_mut(|d| d.insert_temp(key, draft));
    }
    pub(crate) fn desktop_stage_editor(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        let key = egui::Id::new("stage-editor-draft");
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let selected = self.features.stage_selection.clone().or_else(|| {
            self.workspace
                .outputs
                .iter()
                .find(|o| o.role == ScreenRole::Stage)
                .and_then(|o| self.workspace.stage_assignments.get(&o.id).cloned())
        });
        let mut draft = ctx
            .data(|d| d.get_temp::<StageDraft>(key))
            .unwrap_or_else(|| StageDraft::new(&self.workspace, selected));
        let current = StageDocument {
            layouts: self.workspace.stage_layouts.clone(),
            assignments: self.workspace.stage_assignments.clone(),
        };
        if draft.baseline != current && draft.document == draft.baseline {
            draft = StageDraft::new(&self.workspace, draft.selected.clone());
        }
        let before = draft.snapshot();
        let mut history = false;
        let mut save = std::mem::take(&mut draft.save_requested);
        let mut apply = false;
        let mut cancel = false;
        let mut show = false;
        let mut conn = self.client.snapshot();
        screen_inputs(&mut conn, &self.workspace);
        let mut sample = preview(ru);
        let demo_markers =
            draft.document.layouts.iter().any(|layout| {
                layout
                    .bindings
                    .iter()
                    .any(|b| matches!(b.source, StageSource::PlaybackMarker { .. }))
            }) && marker_preview(&mut sample, conn.connected.then_some(&conn.state), ru);
        sample.timers[0].remaining_seconds = 45296.;
        sample.timers[0].duration_seconds = 45296.;
        sample.timers.extend(conn.state.timers.iter().cloned());
        if conn.connected {
            sample.audio_remaining_seconds = conn.state.audio_remaining_seconds;
            sample.capture_status.clone_from(&conn.state.capture_status);
        }
        let clock = StageClock {
            hour24: 13,
            minute: 23,
            second: 0,
        };
        let bg = |color| egui::Frame::new().fill(color).inner_margin(4);
        egui::Panel::left("layout-library")
            .exact_size(163.)
            .frame(bg(C::from_gray(35)))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Layouts", "Схемы"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if Icon::Plus
                            .button(ui, tr("Add layout", "Добавить схему"))
                            .clicked()
                        {
                            let mut doc = current_next_layout();
                            doc.name = format!(
                                "{} {}",
                                tr("Layout", "Схема"),
                                draft.document.layouts.len() + 1
                            );
                            draft.selected = Some(doc.id.clone());
                            draft.object = None;
                            draft.document.layouts.push(doc);
                        }
                    });
                });
                ui.separator();
                let mut duplicate = None;
                let mut delete = None;
                egui::ScrollArea::vertical()
                    .id_salt("stage-layouts")
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - 226.).max(110.))
                    .show(ui, |ui| {
                        for (i, layout) in draft.document.layouts.iter().enumerate() {
                            let selected = draft.selected.as_ref() == Some(&layout.id);
                            let (rect, r) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 103.),
                                Sense::click(),
                            );
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            if selected {
                                ui.painter().rect_filled(rect, 0., ui::BLUE);
                            }
                            let area = egui::Rect::from_min_size(
                                rect.min + vec2(10., 6.),
                                vec2(rect.width() - 20., 72.),
                            );
                            let mut thumb = ui.new_child(egui::UiBuilder::new().max_rect(area));
                            thumb.set_clip_rect(ui.clip_rect().intersect(
                                presenter_render::fit_rect(
                                    area,
                                    layout.slide.width,
                                    layout.slide.height,
                                ),
                            ));
                            StageScreens {
                                workspace: &self.workspace,
                                connection: &conn,
                                planes: &mut self.stage_preview_planes,
                            }
                            .paint(
                                &mut self.renderer,
                                &mut thumb,
                                area,
                                layout,
                                &sample,
                                clock,
                            );
                            if selected {
                                ui.painter().rect_stroke(
                                    area,
                                    0.,
                                    Stroke::new(2., C::YELLOW),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            ui.painter()
                                .with_clip_rect(rect.intersect(ui.clip_rect()))
                                .text(
                                    rect.left_bottom() + vec2(3., -4.),
                                    Align2::LEFT_BOTTOM,
                                    format!("{}.   {}", i + 1, layout.name),
                                    egui::FontId::proportional(11.5),
                                    C::WHITE,
                                );
                            let r = r.on_hover_text(&layout.name);
                            if r.clicked() {
                                draft.selected = Some(layout.id.clone());
                                draft.object = None;
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr("Duplicate", "Дублировать")).clicked() {
                                    duplicate = Some(duplicate_layout(layout, tr("copy", "копия")));
                                    ui.close();
                                }
                                if ui.button(tr("Delete", "Удалить")).clicked() {
                                    delete = Some(layout.id.clone());
                                    ui.close();
                                }
                            });
                        }
                    });
                if let Some(layout) = duplicate {
                    draft.selected = Some(layout.id.clone());
                    draft.object = None;
                    draft.document.layouts.push(layout);
                }
                if let Some(id) = delete {
                    draft.remove_layout(&id);
                }
                ui.separator();
                ui.label(tr("Objects", "Объекты"));
                ui.separator();
                if let Some(layout) = draft
                    .document
                    .layouts
                    .iter()
                    .find(|l| Some(&l.id) == draft.selected.as_ref())
                {
                    let selection_key = ui.id().with("revealed-stage-object");
                    let reveal = ui.data_mut(|data| {
                        let previous = data.get_temp::<Option<String>>(selection_key);
                        data.insert_temp(selection_key, draft.object.clone());
                        previous.flatten() != draft.object
                    });
                    egui::ScrollArea::vertical()
                        .id_salt(("stage-editor-objects", &layout.id))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for object in layout.slide.objects.iter().rev() {
                                let selected = draft.object.as_ref() == Some(&object.id);
                                let (rect, response) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 19.),
                                    Sense::click(),
                                );
                                if selected && reveal {
                                    response.scroll_to_me(Some(Align::Center));
                                }
                                let text = if object.visible {
                                    C::from_gray(234)
                                } else {
                                    C::from_gray(139)
                                };
                                if selected || response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        2.,
                                        if selected { ui::BLUE } else { C::from_gray(60) },
                                    );
                                }
                                let icon = match object.content {
                                    _ if layout.bindings.iter().any(|b| {
                                        b.object_id == object.id
                                            && matches!(b.source, StageSource::ScreenPreview { .. })
                                    }) =>
                                    {
                                        Icon::Monitor
                                    }
                                    ObjectContent::Text { .. } => Icon::Text,
                                    ObjectContent::Shape { .. } => Icon::Theme,
                                    ObjectContent::Image { .. } => Icon::Media,
                                };
                                icon.paint(ui, rect.left_center() + vec2(12., 0.), 15., text);
                                let label = if object.name.is_empty() {
                                    tr("Untitled", "Без названия")
                                } else {
                                    &object.name
                                };
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    label.to_owned(),
                                    egui::FontId::proportional(12.),
                                    text,
                                );
                                job.wrap.max_width = (rect.width() - 31.).max(1.);
                                job.wrap.max_rows = 1;
                                job.wrap.overflow_character = Some('…');
                                let galley = ui.painter().layout_job(job);
                                ui.painter().galley(
                                    rect.left_center() + vec2(27., -galley.size().y * 0.5),
                                    galley,
                                    text,
                                );
                                if response.on_hover_text(label).clicked() {
                                    draft.object = Some(object.id.clone());
                                }
                            }
                        });
                }
            });
        egui::Panel::right("layout-inspector")
            .exact_size(286.)
            .frame(bg(C::from_gray(35)))
            .show(root, |ui| {
                egui::Panel::bottom("layout-buttons")
                    .exact_size(34.)
                    .show(ui, |ui| {
                        let dirty = draft.document != draft.baseline;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if dirty {
                                save |= ui.button(tr("Save", "Сохранить")).clicked();
                                cancel = ui.button(tr("Cancel", "Отмена")).clicked();
                            } else {
                                show = ui.button(tr("Show", "Показ")).clicked();
                            }
                            ui.menu_button(Icon::More.text(16.), |ui| {
                                if ui
                                    .add_enabled(
                                        !draft.undo.is_empty(),
                                        egui::Button::new(tr("Undo", "Отменить")),
                                    )
                                    .clicked()
                                {
                                    draft.undo_once();
                                    history = true;
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        !draft.redo.is_empty(),
                                        egui::Button::new(tr("Redo", "Повторить")),
                                    )
                                    .clicked()
                                {
                                    draft.redo_once();
                                    history = true;
                                    ui.close();
                                }
                                ui.separator();
                                if ui
                                    .add_enabled(
                                        conn.connected,
                                        egui::Button::new(tr(
                                            "Apply to Stage",
                                            "Применить на сцене",
                                        )),
                                    )
                                    .clicked()
                                {
                                    apply = true;
                                    ui.close();
                                }
                            })
                            .response
                            .on_hover_text(tr("Layout actions", "Действия со схемой"));
                        });
                    });
                if let Some(error) = &draft.error {
                    ui.colored_label(C::LIGHT_RED, error);
                }
                let Some(layout) = draft
                    .document
                    .layouts
                    .iter_mut()
                    .find(|l| Some(&l.id) == draft.selected.as_ref())
                else {
                    return;
                };
                ui.horizontal(|ui| {
                    let object = draft.object.is_some();
                    let width = if object {
                        (ui.available_width() - ui.spacing().item_spacing.x) * 0.5
                    } else {
                        ui.available_width()
                    };
                    if object
                        && ui
                            .add_sized(
                                [width, 24.],
                                egui::Button::new(tr("Layout", "Схема"))
                                    .fill(C::from_gray(55))
                                    .corner_radius(0.),
                            )
                            .clicked()
                    {
                        draft.object = None;
                    }
                    let title = if object {
                        tr("Object", "Объект")
                    } else {
                        tr("Layout", "Схема")
                    };
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 0., C::from_rgb(57, 111, 164));
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        title,
                        egui::FontId::proportional(12.),
                        C::WHITE,
                    );
                });
                egui::ScrollArea::vertical()
                    .id_salt(("stage-properties", &layout.id, &draft.object))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if draft.object.is_some() {
                            stage_object_inspector(
                                ui,
                                layout,
                                draft.object.as_deref(),
                                &conn.state,
                                ru,
                            );
                            return;
                        }
                        ui.horizontal(|ui| {
                            ui.label(tr("Name", "Название"));
                            ui.add(
                                egui::TextEdit::singleline(&mut layout.name)
                                    .desired_width(165.)
                                    .char_limit(120),
                            );
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(tr("Background", "Фон"));
                            ui.color_edit_button_srgba_unmultiplied(&mut layout.slide.background);
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(tr("Size", "Размер"));
                            ui.add(
                                egui::DragValue::new(&mut layout.slide.width)
                                    .range(1.0..=32768.0)
                                    .clamp_existing_to_range(false),
                            );
                            ui.label("×");
                            ui.add(
                                egui::DragValue::new(&mut layout.slide.height)
                                    .range(1.0..=32768.0)
                                    .clamp_existing_to_range(false),
                            );
                        });
                        for o in self
                            .workspace
                            .outputs
                            .iter()
                            .filter(|o| o.role == ScreenRole::Stage)
                        {
                            let mut assigned =
                                draft.document.assignments.get(&o.id) == Some(&layout.id);
                            if ui.checkbox(&mut assigned, &o.name).changed() {
                                if assigned {
                                    draft
                                        .document
                                        .assignments
                                        .insert(o.id.clone(), layout.id.clone());
                                } else {
                                    draft.document.assignments.remove(&o.id);
                                }
                            }
                        }
                    });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(C::from_rgb(100, 115, 128)))
            .show(root, |ui| {
                let outer = ui.max_rect();
                let Some(layout) = draft
                    .document
                    .layouts
                    .iter_mut()
                    .find(|l| Some(&l.id) == draft.selected.as_ref())
                else {
                    ui.centered_and_justified(|ui| {
                        if ui.button(tr("+ Add Layout", "+ Создать схему")).clicked() {
                            let l = current_next_layout();
                            draft.selected = Some(l.id.clone());
                            draft.document.layouts.push(l);
                        }
                    });
                    return;
                };
                let region = egui::Rect::from_min_max(
                    outer.min + vec2(32., 81.),
                    outer.max - vec2(16., 47.),
                );
                if !region.is_positive() {
                    return;
                }
                let response = ui.interact(
                    region.expand(8.),
                    ui.id().with("stage-canvas"),
                    Sense::click_and_drag(),
                );
                let canvas = stage_canvas(
                    ui,
                    &mut self.renderer,
                    layout,
                    &mut draft.object,
                    &mut draft.drag,
                    StageCanvas {
                        response,
                        region,
                        live: &sample,
                        clock,
                        ru,
                        desktop: true,
                        screens: Some(StageScreens {
                            workspace: &self.workspace,
                            connection: &conn,
                            planes: &mut self.stage_preview_planes,
                        }),
                    },
                );
                let scale = canvas.width() / layout.slide.width;
                rulers(ui, outer, canvas, scale);
                stage_toolbar(ui, outer, layout, &mut draft.object, &conn.state, ru);
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        outer.left_bottom() - vec2(0., 29.),
                        vec2(outer.width(), 29.),
                    ),
                    0.,
                    C::from_gray(35),
                );
                if demo_markers
                    && layout
                        .bindings
                        .iter()
                        .any(|b| matches!(b.source, StageSource::PlaybackMarker { .. }))
                {
                    ui.painter().text(
                        outer.left_bottom() + vec2(12., -6.),
                        Align2::LEFT_BOTTOM,
                        tr("Sample playback markers", "Пример маркеров воспроизведения"),
                        egui::FontId::proportional(12.),
                        C::LIGHT_GRAY,
                    );
                }
                ui.painter().text(
                    outer.right_bottom() - vec2(12., 6.),
                    Align2::RIGHT_BOTTOM,
                    format!("{:.2}%", scale * 100.),
                    egui::FontId::proportional(12.),
                    C::LIGHT_BLUE,
                );
            });
        if !history {
            draft.finish_edit(&ctx, before);
        }
        if save || apply {
            if current != draft.baseline {
                draft.error = Some(
                    tr(
                        "The Stage configuration changed. Reopen the editor.",
                        "Конфигурация сцены изменилась. Откройте редактор заново.",
                    )
                    .into(),
                );
            } else {
                match self.commit_stage_document(&draft.document, apply) {
                    Err(e) => draft.error = Some(e),
                    Ok(()) => {
                        draft.error = None;
                        draft.baseline = draft.document.clone();
                        cancel = save;
                    }
                }
            }
        }
        self.features.stage_selection = draft.selected.clone();
        self.features.stage_object = draft.object.clone();
        if show {
            self.switch_main_mode(&ctx, Mode::Show);
        }
        if cancel || !self.show_stage_editor {
            crate::editor::shapes::cancel(&ctx);
            self.show_stage_editor = false;
            ctx.data_mut(|d| d.remove::<StageDraft>(key));
        } else {
            ctx.data_mut(|d| d.insert_temp(key, draft));
        }
    }
}
