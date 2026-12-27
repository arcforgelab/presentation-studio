use super::*;
use egui::{Align, Align2, FontId, Layout, Ui, vec2};

fn animation_picker(ui: &mut Ui, b: &mut Option<ObjectBuild>, n: u32, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    let label = b.as_ref().map_or_else(
        || tr("Add Build", "Добавить построение").to_string(),
        |v| {
            format!(
                "{}  ·  {:.1}s",
                if v.duration_ms > 0 {
                    tr("Dissolve", "Наплыв")
                } else {
                    tr("Cut", "Стык")
                },
                v.duration_ms as f32 / 1000.
            )
        },
    );
    let hit = ui.add_sized([ui.available_width(), 23.], egui::Button::new(&label));
    egui::Popup::from_toggle_button_response(&hit)
        .align(egui::RectAlign::BOTTOM_END)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(537.)
        .frame(
            egui::Frame::popup(ui.style())
                .fill(Color32::from_gray(47))
                .inner_margin(10),
        )
        .show(|ui| {
            ui.set_width(524.);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(252.);
                    ui.weak(tr("Transitions", "Переходы"));
                    ui.horizontal(|ui| {
                        for (name, delay) in
                            [(tr("Cut", "Стык"), 0), (tr("Dissolve", "Наплыв"), 600)]
                        {
                            ui.vertical(|ui| {
                                ui.set_width(119.);
                                let (area, r) =
                                    ui.allocate_exact_size(vec2(119., 67.), Sense::click());
                                let chosen = b
                                    .as_ref()
                                    .is_some_and(|v| (delay == 0) == (v.duration_ms == 0));
                                ui.painter()
                                    .rect_filled(area, 1., Color32::from_rgb(45, 74, 124));
                                let alpha = if r.hovered() {
                                    (ui.input(|i| i.time) * 1.8).fract() as f32
                                } else {
                                    0.78
                                };
                                ui.painter().text(
                                    area.center(),
                                    Align2::CENTER_CENTER,
                                    "Aa",
                                    FontId::proportional(26.),
                                    Color32::WHITE.gamma_multiply(if delay == 0 {
                                        if alpha < 0.5 { 0. } else { 1. }
                                    } else {
                                        alpha
                                    }),
                                );
                                if chosen || r.hovered() {
                                    ui.painter().rect_stroke(
                                        area,
                                        0.,
                                        Stroke::new(2., ui::BLUE),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                ui.vertical_centered(|ui| {
                                    ui.small(name);
                                });
                                if r.clicked() {
                                    let build = b.get_or_insert_with(|| ObjectBuild::new(n));
                                    build.duration_ms = delay;
                                }
                            });
                        }
                    });
                    ui.separator();
                    if ui
                        .add_enabled(
                            b.is_some(),
                            egui::Button::new(tr("Remove build", "Убрать построение")),
                        )
                        .clicked()
                    {
                        *b = None;
                        ui.close();
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(252.);
                    let mut duration = b.as_ref().map_or(600, |v| v.duration_ms);
                    let (r, _) = ui.allocate_exact_size(vec2(245., 138.), Sense::hover());
                    ui.painter().rect_filled(r, 0., Color32::BLACK);
                    let cycle = (duration as f64 / 1000.).max(0.01);
                    let tick = ui.input(|i| i.time) % (cycle + 0.5);
                    let alpha = if duration == 0 {
                        1.
                    } else {
                        (tick / cycle).min(1.) as f32
                    };
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        tr("Preview", "Пример"),
                        FontId::proportional(26.),
                        Color32::WHITE.gamma_multiply(alpha),
                    );
                    ui.ctx().request_repaint_after(Duration::from_millis(30));
                    ui.separator();
                    ui.label(tr("Duration", "Продолжительность"));
                    let mut value = (duration as f32) / 1000.;
                    if ui
                        .add(
                            egui::Slider::new(&mut value, 0.0..=60.0)
                                .step_by(0.05)
                                .suffix("s"),
                        )
                        .changed()
                    {
                        duration = (value * 1000.).round() as u32;
                        b.get_or_insert_with(|| ObjectBuild::new(n)).duration_ms = duration;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr("Reset", "Сбросить")).clicked() {
                            b.get_or_insert_with(|| ObjectBuild::new(n)).duration_ms = 600;
                        }
                        if ui.button(tr("Apply", "Применить")).clicked() {
                            b.get_or_insert_with(|| ObjectBuild::new(n));
                            ui.close();
                        }
                    });
                });
            });
        });
}
impl App {
    pub(super) fn build_panel(&mut self, ui: &mut Ui, slide: &mut Slide, index: Option<usize>) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        if let Some(index) = index {
            let n = slide
                .ordered_builds()
                .last()
                .map_or(0, |(_, _, b)| b.order.saturating_add(1));
            let object = &mut slide.objects[index];
            ui.add_enabled_ui(!object.appearance.locked, |ui| {
                for (key, b) in [
                    (tr("Build In", "Появление"), &mut object.builds.entrance),
                    (tr("Build Out", "Исчезновение"), &mut object.builds.exit),
                ] {
                    ui.push_id(key, |ui| {
                        ui.label(key);
                        animation_picker(ui, b, n, ru);
                        let mut remove = false;
                        if let Some(build) = b.as_mut() {
                            ui.horizontal(|ui| {
                                ui.label(tr("Start", "Начало"));
                                let items = [
                                    (StartBuild::OnClick, tr("On click", "По щелчку")),
                                    (
                                        StartBuild::WithPrevious,
                                        tr("With previous", "С предыдущим"),
                                    ),
                                    (
                                        StartBuild::AfterPrevious,
                                        tr("After previous", "После перехода"),
                                    ),
                                    (StartBuild::WithSlide, tr("With slide", "Со слайдом")),
                                ];
                                let title = items
                                    .iter()
                                    .find(|(kind, _)| *kind == build.start)
                                    .unwrap()
                                    .1;
                                egui::ComboBox::from_id_salt("start")
                                    .width(170.)
                                    .selected_text(title)
                                    .show_ui(ui, |ui| {
                                        for (kind, name) in items {
                                            ui.selectable_value(&mut build.start, kind, name);
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label(tr("Delay", "Задержка"));
                                let mut seconds = build.delay_ms as f32 / 1000.;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut seconds)
                                            .speed(0.05)
                                            .range(0.0..=86400.)
                                            .suffix("s"),
                                    )
                                    .changed()
                                {
                                    build.delay_ms = (seconds * 1000.).round() as u32;
                                }
                                if ui.button(tr("Remove", "Убрать")).clicked() {
                                    remove = true;
                                }
                            });
                        }
                        if remove {
                            *b = None;
                        }
                        ui.separator();
                    });
                }
            });
        } else {
            let canvas = ui
                .allocate_exact_size(vec2(ui.available_width(), 139.), Sense::hover())
                .0;
            ui.painter().rect_filled(canvas, 0., Color32::BLACK);
            ui::paint_thumbnail(&mut self.renderer, ui, canvas, slide, &Default::default());
            desktop::transition_widget(ui, &mut slide.transition_ms, ru);
        }
        ui.add_space(15.);
        ui.separator();
        ui.strong(tr("Build Order", "Порядок построения"));
        let mut change = None;
        let builds = slide.ordered_builds();
        for (n, (idx, enter, build)) in builds.iter().enumerate() {
            let o = &slide.objects[*idx];
            let typ = if *enter {
                tr("in", "появление")
            } else {
                tr("out", "исчезновение")
            };
            let name = if build.duration_ms == 0 {
                "Cut"
            } else {
                "Dissolve"
            };
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 57.).max(90.);
                let text = format!("{}  {} ({typ})  {name}", n + 1, o.name);
                if ui
                    .add_sized(
                        [w, 26.],
                        egui::Button::selectable(index == Some(*idx), &text).truncate(),
                    )
                    .on_hover_text(text)
                    .clicked()
                {
                    self.editor_select_index(ui.ctx(), Some(*idx), false);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(n + 1 < builds.len(), egui::Button::new("↓"))
                        .clicked()
                    {
                        change = Some((n, n + 1));
                    }
                    if ui.add_enabled(n > 0, egui::Button::new("↑")).clicked() {
                        change = Some((n, n - 1));
                    }
                });
            });
        }
        if let Some((a, b)) = change {
            let mut ids: Vec<_> = builds
                .iter()
                .map(|(_, _, build)| build.id.clone())
                .collect();
            ids.swap(a, b);
            for object in &mut slide.objects {
                for build in object
                    .builds
                    .entrance
                    .iter_mut()
                    .chain(&mut object.builds.exit)
                {
                    if let Some(i) = ids.iter().position(|key| key == &build.id) {
                        build.order = i as u32;
                    }
                }
            }
        }
    }
}
