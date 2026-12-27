//! Device editor reused for the fill and for the optional key of each output.
use super::*;

pub(super) fn pick_destination(
    ui: &mut Ui,
    current: &mut Option<PhysicalDevice>,
    role: ScreenRole,
    displays: &DisplayStatus,
    ru: bool,
    custom: &mut Option<NewScreen>,
    catalog: &[PhysicalDevice],
) {
    let title = current
        .as_ref()
        .map(|d| matrix::device_name(d, displays, ru))
        .unwrap_or_else(|| {
            if ru {
                "Не настроено"
            } else {
                "Not configured"
            }
            .into()
        });
    let button = ui.add_sized(
        [ui.available_width(), 23.],
        egui::Button::new(&title).truncate().right_text("▾"),
    );
    let mut existing = OutputConfig::placeholder("", role);
    if let Some(value) = current.as_ref() {
        existing.set_primary(value.clone());
    }
    let mut clear = false;
    let next = egui::Popup::menu(&button)
        .layout(egui::Layout::top_down_justified(Align::Min))
        .frame(crate::ui::toolbar::menu::menu_frame_for(true))
        .width(411.)
        .show(|ui| {
            crate::ui::toolbar::menu::desktop_menu_style(ui);
            ui.set_width(411.);
            egui::ScrollArea::vertical()
                .id_salt("monitors")
                .max_height(469.)
                .show(ui, |ui| {
                    let result =
                        pick_output(ui, role, displays, Some(&existing), ru, custom, catalog);
                    if current.is_some()
                        && ui
                            .button(if ru {
                                "Отключить выход"
                            } else {
                                "Disconnect output"
                            })
                            .clicked()
                    {
                        clear = true;
                        ui.close();
                    }
                    result
                })
                .inner
        })
        .and_then(|r| r.inner);
    if clear {
        *current = None;
    }
    if let Some(output) = next {
        let mut next = output.primary();
        if let Some(old) = current.as_ref() {
            let rate = next.calibration.refresh_millihertz;
            next.calibration = old.calibration;
            next.calibration.refresh_millihertz = rate;
            next.region = old.region;
            next.index = old.index;
            next.resize(next.size[0], next.size[1]);
        }
        *current = Some(next);
    }
}

fn region(ui: &mut Ui, device: &mut PhysicalDevice, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let names = [
        (OutputRegion::Full, tr("Full", "Полный")),
        (OutputRegion::TwoWide, "2 x 1"),
        (OutputRegion::Quadrants, "2 x 2"),
        (OutputRegion::ThreeWide, "3 x 1"),
        (OutputRegion::Custom, tr("Custom", "Пользовательский")),
    ];
    let mut region = device.region;
    egui::ComboBox::from_id_salt("device-region")
        .selected_text(names.iter().find(|p| p.0 == region).unwrap().1)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (value, label) in names {
                if matches!(value, OutputRegion::TwoWide | OutputRegion::Custom) {
                    ui.separator();
                }
                ui.selectable_value(&mut region, value, label);
            }
        });
    if device.region != region {
        device.adjust(region, 0);
    }
    if region == OutputRegion::Full {
        return;
    }
    ui.add_space(7.);
    egui::Frame::new()
        .stroke(Stroke::new(1., Color32::from_gray(102)))
        .corner_radius(4.)
        .inner_margin(7)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if region == OutputRegion::Custom {
                let [width, height] = device.size;
                let [mut x, mut y, mut w, mut h] =
                    device.calibration.target.unwrap_or([0, 0, width, height]);
                for row in 0..2 {
                    ui.horizontal(|ui| {
                        ui.add_space(23.);
                        let fields = if row == 0 {
                            [(&mut x, width - 1, "X"), (&mut y, height - 1, "Y")]
                        } else {
                            [
                                (&mut w, width - x, tr("Width", "Ширина")),
                                (&mut h, height - y, tr("Height", "Высота")),
                            ]
                        };
                        for (n, max, label) in fields {
                            ui.allocate_ui_with_layout(
                                vec2(96., 43.),
                                egui::Layout::top_down(Align::Center),
                                |ui| {
                                    ui.add_sized(
                                        [59., 22.],
                                        egui::DragValue::new(n).range(row..=max.max(row)),
                                    );
                                    ui.small(label);
                                },
                            );
                        }
                    });
                }
                device.calibration.target = Some([x, y, w, h]);
            } else {
                let [cols, rows] = region.grid();
                let (r, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), rows as f32 * 24.),
                    Sense::hover(),
                );
                ui.painter().text(
                    r.left_top() + vec2(0., 3.),
                    Align2::LEFT_TOP,
                    tr("Alignment", "Выравнивание"),
                    FontId::proportional(12.),
                    Color32::WHITE,
                );
                for y in 0..rows {
                    for x in 0..cols {
                        let idx = (y * cols + x) as u8;
                        let b = Area::from_min_size(
                            r.right_top() + vec2(-24. * (cols - x) as f32, y as f32 * 24.),
                            Vec2::splat(18.),
                        );
                        let hit = ui.interact(b, ui.id().with(("alignment", idx)), Sense::click());
                        ui.painter().rect(
                            b,
                            3.,
                            Color32::from_gray(if idx == device.index {
                                215
                            } else if hit.hovered() {
                                113
                            } else {
                                73
                            }),
                            Stroke::new(1., Color32::BLACK),
                            StrokeKind::Inside,
                        );
                        if hit.clicked() {
                            device.adjust(region, idx);
                        }
                    }
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn hardware(
    ui: &mut Ui,
    device: &mut Option<PhysicalDevice>,
    role: ScreenRole,
    displays: &DisplayStatus,
    ru: bool,
    custom: &mut Option<NewScreen>,
    catalog: &[PhysicalDevice],
    key: bool,
) {
    let tr = |en, rus| if ru { rus } else { en };
    ui.columns(2, |col| {
        col[0].label(tr("Output", "Выход"));
        pick_destination(&mut col[0], device, role, displays, ru, custom, catalog);
        col[1].label(tr("Output target", "Цель вывода"));
        let Some(device) = device.as_mut() else {
            col[1].add_enabled_ui(false, |ui| {
                egui::ComboBox::from_id_salt("off")
                    .width(ui.available_width())
                    .selected_text(tr("Full", "Полный"))
                    .show_ui(ui, |_| {});
            });
            return;
        };
        region(&mut col[1], device, ru);
        col[0].add_space(8.);
        let hardware = matches!(
            device.target,
            OutputTarget::System {
                monitor: Some(_),
                ..
            }
        );
        egui::Frame::new()
            .stroke(Stroke::new(1., Color32::from_gray(102)))
            .inner_margin(9)
            .corner_radius(4.)
            .show(&mut col[0], |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().interact_size.y = 21.;
                if hardware {
                    for (title, name) in [
                        (
                            tr("Name", "Название"),
                            matrix::device_name(device, displays, ru),
                        ),
                        (
                            tr("Size", "Размер"),
                            format!("{} x {}", device.size[0], device.size[1]),
                        ),
                    ] {
                        ui.horizontal(|ui| {
                            ui.add_sized([58., 23.], egui::Label::new(title));
                            ui.add(egui::Label::new(name).truncate());
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.add_sized([58., 23.], egui::Label::new(tr("Format", "Формат")));
                        egui::ComboBox::from_id_salt("color-format")
                            .selected_text("SDR")
                            .width(145.)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(true, "SDR").clicked() {
                                    ui.close();
                                }
                                ui.add_enabled(false, egui::Button::new("HDR - Rec. 2100 PQ"))
                                    .on_disabled_hover_text(tr(
                                        "Requires an HDR output adapter",
                                        "Нужен вывод HDR",
                                    ));
                            });
                        ui.label("?");
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add_sized([56., 22.], egui::Label::new(tr("Name", "Название")));
                        ui.add_sized(
                            [ui.available_width().min(172.), 22.],
                            egui::TextEdit::singleline(&mut device.name)
                                .hint_text(tr("Placeholder", "Метка-заполнитель"))
                                .char_limit(145),
                        );
                    });
                    ui.add_space(6.);
                    let mut size = device.size;
                    ui.horizontal(|ui| {
                        ui.add_sized([56., 21.], egui::Label::new(tr("Size", "Размер")));
                        for (v, title) in size
                            .iter_mut()
                            .zip([tr("Width", "Ширина"), tr("Height", "Высота")])
                        {
                            ui.allocate_ui_with_layout(
                                vec2(79., 42.),
                                egui::Layout::top_down(Align::Center),
                                |ui| {
                                    ui.add_sized(
                                        [76., 22.],
                                        egui::DragValue::new(v).range(1..=16384),
                                    );
                                    ui.small(title);
                                },
                            );
                        }
                    });
                    if device.size != size {
                        device.resize(size[0], size[1]);
                    }
                }
            });
        if !key && matches!(device.target, OutputTarget::System { .. }) {
            col[0].add_space(10.);
            egui::Frame::new()
                .stroke(Stroke::new(1., Color32::from_gray(105)))
                .inner_margin(5)
                .corner_radius(4.)
                .show(&mut col[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(tr("Video delay", "Задержка видео"));
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(tr("frames", "кадры"));
                            ui.add_sized(
                                [58., 22.],
                                egui::DragValue::new(&mut device.calibration.delay_frames)
                                    .range(0..=30),
                            );
                        });
                    });
                });
        }
        if let OutputTarget::System {
            monitor: None,
            fullscreen,
        } = &mut device.target
        {
            col[1].checkbox(fullscreen, tr("Fullscreen", "На весь экран"));
        }
        if matches!(device.target, OutputTarget::Ndi) {
            col[1].weak(format!(
                "{:.2} fps",
                device.calibration.refresh_millihertz as f64 / 1000.
            ));
            muted(
                &mut col[1],
                tr("NDI sender unavailable.", "Передатчик NDI недоступен."),
            );
        }
    });
}
