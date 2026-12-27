//! Device selection and edge editing are local to the configuration window.
//! Only values affecting output are written into the workspace.
use super::*;

#[derive(Clone, Default)]
pub(in crate::ui::settings) struct Selection {
    pub slot: usize,
    pub seam: Option<usize>,
    pub rename: Option<(String, String, bool)>,
}
pub(super) fn device_name(device: &PhysicalDevice, displays: &DisplayStatus, ru: bool) -> String {
    match &device.target {
        OutputTarget::Placeholder if !device.name.is_empty() => device.name.clone(),
        OutputTarget::Placeholder => if ru {
            "Метка-заполнитель"
        } else {
            "Placeholder"
        }
        .into(),
        OutputTarget::System { monitor: None, .. } => if ru { "Окно" } else { "Window" }.into(),
        OutputTarget::System {
            monitor: Some(id), ..
        } => displays
            .monitors
            .iter()
            .find(|m| &m.id == id)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| format!("{id} · {}", if ru { "Отключён" } else { "Offline" })),
        OutputTarget::Ndi => {
            if device.name.is_empty() {
                "NDI".to_string()
            } else {
                device.name.clone()
            }
        }
        OutputTarget::Blackmagic => "Blackmagic SDI".into(),
        OutputTarget::Syphon => "Syphon".into(),
    }
}

pub(super) fn port(screen: &OutputConfig, i: usize) -> ScreenPort {
    if i == 0 {
        ScreenPort {
            fill: Some(screen.primary()),
            key: screen.routing.key.clone(),
            ..Default::default()
        }
    } else {
        screen.routing.extra.get(i - 1).cloned().unwrap_or_default()
    }
}
pub(super) fn set_port(screen: &mut OutputConfig, i: usize, port: ScreenPort) {
    if i == 0 {
        if let Some(device) = port.fill {
            screen.set_primary(device);
        }
        screen.routing.key = port.key;
    } else if let Some(slot) = screen.routing.extra.get_mut(i - 1) {
        *slot = port;
    }
}

pub(super) fn grid_controls(ui: &mut Ui, o: &mut OutputConfig, selected: &mut Selection, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let modes = [
        (SplitMode::Single, tr("Single", "Одиночный")),
        (SplitMode::Mirror, tr("Mirror", "Зеркальный")),
        (SplitMode::Grouped, tr("Grouped", "В группе")),
        (SplitMode::EdgeBlend, tr("Edge Blend", "С наложением краев")),
    ];
    let mut mode = o.calibration.mode;
    ui.add_enabled_ui(o.role == ScreenRole::Audience, |ui| {
        egui::ComboBox::from_id_salt("screen-mode")
            .width(if mode == SplitMode::EdgeBlend {
                143.
            } else {
                100.
            })
            .selected_text(modes.iter().find(|p| p.0 == mode).unwrap().1)
            .show_ui(ui, |ui| {
                for (value, label) in modes {
                    ui.selectable_value(&mut mode, value, label);
                }
            });
    });
    let count = o.device_count();
    let (mut rows, mut cols) = (o.routing.rows as usize, o.routing.columns as usize);
    if mode != o.calibration.mode {
        rows = 1;
        cols = if mode == SplitMode::Single {
            1
        } else {
            count.max(2)
        };
    }
    if mode != SplitMode::Single {
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.add_sized(
                [60., 21.],
                egui::DragValue::new(&mut cols)
                    .range(1..=(MAX_SCREEN_DEVICES / rows.max(1)).max(1)),
            );
            ui.label(match mode {
                SplitMode::Mirror => tr("Outputs", "Выходов"),
                SplitMode::Grouped => tr("Columns", "Столбцов"),
                _ => tr("Number of devices", "Количество устройств"),
            });
            if mode == SplitMode::Grouped {
                ui.add_space(12.);
                ui.add_sized(
                    [60., 21.],
                    egui::DragValue::new(&mut rows)
                        .range(1..=(MAX_SCREEN_DEVICES / cols.max(1)).max(1)),
                );
                ui.label(tr("Rows", "Рядов"));
            }
        });
    }
    if mode != o.calibration.mode
        || rows != o.routing.rows as usize
        || cols != o.routing.columns as usize
    {
        o.configure_grid(mode, rows, cols);
        selected.slot = 0;
        selected.seam = None;
    }
}

fn label(ui: &Ui, r: Area, title: &str) {
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .text(
            r.center_top() + vec2(0., 11.),
            Align2::CENTER_TOP,
            title,
            FontId::proportional(13.),
            Color32::from_gray(235),
        );
}
fn region_badge(ui: &Ui, r: Area, d: &PhysicalDevice) {
    if let Some([x, y, w, h]) = d.calibration.target {
        let bar = Area::from_center_size(
            r.center_bottom() - vec2(0., r.height() * 0.21),
            r.size() * 0.30,
        );
        let hw = vec2(d.size[0] as f32, d.size[1] as f32);
        let device = presenter_render::fit_rect(bar, hw.x, hw.y);
        let inner = Area::from_min_size(
            device.min + vec2(x as f32 / hw.x, y as f32 / hw.y) * device.size(),
            vec2(w as f32 / hw.x, h as f32 / hw.y) * device.size(),
        );
        ui.painter()
            .rect_filled(inner.intersect(device), 0., Color32::from_gray(213));
        for outline in [device, inner.intersect(device)] {
            ui.painter().rect_stroke(
                outline,
                0.,
                Stroke::new(1., Color32::BLACK),
                StrokeKind::Inside,
            );
        }
    }
}
pub(super) fn draw_preview(
    ui: &mut Ui,
    screen: &OutputConfig,
    displays: &DisplayStatus,
    select: &mut Selection,
    ru: bool,
    height: f32,
) {
    let tr = |e, r| if ru { r } else { e };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, 0., Color32::from_gray(30));
    let count = screen.device_count();
    select.slot = select.slot.min(count - 1);
    let mirrored = screen.calibration.mode == SplitMode::Mirror;
    let [tw, th] = screen.tile_size().map(|n| n.max(1) as f32);
    let [w, h] = screen.logical_size().map(|n| n.max(1) as f32);
    let margin = rect.shrink(16.);
    let gap = if mirrored {
        (margin.width() / (count * 3) as f32).min(42.)
    } else {
        0.
    };
    let scale = if mirrored {
        ((margin.width() - gap * (count - 1) as f32) / (count as f32 * tw))
            .min(margin.height() / th)
    } else {
        (margin.width() / w).min(margin.height() / h)
    };
    let tile = vec2(tw, th) * scale;
    let all = if mirrored {
        vec2(tile.x * count as f32 + gap * (count - 1) as f32, tile.y)
    } else {
        vec2(w, h) * scale
    };
    let layout = Area::from_center_size(rect.center(), all);
    let mut outlines = vec![];
    let mut seams = vec![];
    for idx in 0..count {
        let shift = if mirrored {
            vec2((tile.x + gap) * idx as f32, 0.)
        } else {
            let [x, y, _, _] = screen.projection_for(idx, false).source;
            vec2(x as f32, y as f32) * scale
        };
        let r = Area::from_min_size(layout.min + shift, tile);
        let hit = ui.interact(r, ui.id().with(("device", idx)), Sense::click());
        if hit.clicked() {
            select.slot = idx;
            select.seam = None;
        }
        let port = port(screen, idx);
        let device = port.fill.as_ref();
        let name = |d: Option<&PhysicalDevice>| {
            d.map(|dev| device_name(dev, displays, ru))
                .unwrap_or_else(|| tr("Not configured", "Не настроено").into())
        };
        ui.painter().rect_filled(r, 0., Color32::from_gray(66));
        let alpha = device.map_or(port.pending.alpha, |d| d.calibration.alpha);
        let main = if alpha != AlphaMode::None {
            let a = Area::from_min_max(r.min, r.center_bottom());
            let k = Area::from_min_max(r.center_top(), r.max);
            if port.key.is_none() {
                crate::ui::checkerboard(ui, k);
            }
            label(
                ui,
                a,
                &format!("{}\n{}", tr("Fill:", "Заполнение:"), name(device)),
            );
            label(
                ui,
                k,
                &format!("{}\n{}", tr("Key:", "Ключ:"), name(port.key.as_ref())),
            );
            if let Some(d) = &port.key {
                region_badge(ui, k, d);
            }
            a
        } else {
            label(ui, r, &name(device));
            r
        };
        if let Some(d) = device {
            region_badge(ui, main, d);
        }
        if idx != 0
            && screen.calibration.mode == SplitMode::EdgeBlend
            && let Some(e) = screen.routing.edges.get(idx - 1)
        {
            let width = (e.width as f32 * scale).max(3.);
            let seam = Area::from_min_size(r.min, vec2(width, tile.y));
            for j in 0..32 {
                let v = (1. - (j as f32 / 15.5 - 1.).abs()) * 128.;
                ui.painter().rect_filled(
                    Area::from_min_size(
                        seam.min + vec2(width * j as f32 / 32., 0.),
                        vec2(width / 32. + 0.25, tile.y),
                    ),
                    0.,
                    Color32::from_white_alpha(v as u8),
                );
            }
            seams.push((idx - 1, seam));
        }
        outlines.push(r);
    }
    for (n, seam) in &seams {
        if ui
            .interact(*seam, ui.id().with(("seam", n)), Sense::click())
            .clicked()
        {
            select.seam = Some(*n);
        }
    }
    for r in &outlines {
        ui.painter().rect_stroke(
            *r,
            0.,
            Stroke::new(1.7, Color32::from_gray(213)),
            StrokeKind::Inside,
        );
    }
    if count > 1 {
        let active = select
            .seam
            .and_then(|i| seams.get(i).map(|p| p.1))
            .unwrap_or(outlines[select.slot]);
        ui.painter().rect_stroke(
            active,
            0.,
            Stroke::new(2., Color32::from_rgb(25, 112, 192)),
            StrokeKind::Inside,
        );
    }
}

pub(super) fn edit_blend(ui: &mut Ui, edge: &mut Edge, max: u32, ru: bool) {
    let tr = |e, r| if ru { r } else { e };
    ui.spacing_mut().item_spacing = vec2(4., 2.);
    ui.add_space(26.);
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() / 2. - 123.).max(0.));
        ui.label(tr("Width", "Ширина"));
        ui.spacing_mut().slider_width = 56.;
        ui.add(egui::Slider::new(&mut edge.width, 0..=max).show_value(false));
        ui.add_sized(
            [60., 22.],
            egui::DragValue::new(&mut edge.width).range(0..=max),
        );
    });
    ui.horizontal(|ui| {
        ui.add_space((ui.available_width() / 2. - 58.).max(0.));
        ui.add_sized(
            [142., 21.],
            egui::Label::new(tr("Left screen", "Левый экран")),
        );
        ui.label(tr("Right screen", "Правый экран"));
    });
    for (i, title) in [
        tr("Curve", "Кривая"),
        tr("Radius", "Радиус"),
        tr("Gamma correction", "Гамма-коррекция"),
        tr("Intensity", "Интенсивность"),
        tr("Black level", "Уровень черного"),
    ]
    .into_iter()
    .enumerate()
    {
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() / 2. - 244.).max(0.));
            ui.allocate_ui_with_layout(
                vec2(122., 22.),
                egui::Layout::right_to_left(Align::Center),
                |ui| {
                    ui.label(title);
                },
            );
            for side in [&mut edge.left, &mut edge.right] {
                ui.allocate_ui_with_layout(
                    vec2(151., 22.),
                    egui::Layout::left_to_right(Align::Center),
                    |ui| {
                        if i == 0 {
                            for curve in
                                [BlendCurve::Linear, BlendCurve::Cubic, BlendCurve::Quadratic]
                            {
                                let (r, hit) =
                                    ui.allocate_exact_size(vec2(23., 20.), Sense::click());
                                ui.painter().rect_filled(
                                    r,
                                    0.,
                                    if side.curve == curve {
                                        crate::ui::BLUE
                                    } else {
                                        Color32::from_gray(96)
                                    },
                                );
                                let coords = (0..=15)
                                    .map(|x| {
                                        let f = x as f32 / 15.;
                                        let pow = match curve {
                                            BlendCurve::Linear => 1,
                                            BlendCurve::Cubic => 3,
                                            BlendCurve::Quadratic => 2,
                                        };
                                        r.left_top() + vec2(4. + 14. * f, 3. + 14. * f.powi(pow))
                                    })
                                    .collect();
                                ui.painter().line(coords, Stroke::new(1.6, Color32::WHITE));
                                if hit.clicked() {
                                    side.curve = curve;
                                }
                            }
                            ui.add(
                                egui::Label::new(match side.curve {
                                    BlendCurve::Linear => tr("Linear", "Линейная"),
                                    BlendCurve::Cubic => tr("Cubic", "Кубическая"),
                                    BlendCurve::Quadratic => tr("Quadratic", "Квадратная"),
                                })
                                .truncate(),
                            );
                        } else {
                            let value = match i {
                                1 => &mut side.radius,
                                2 => &mut side.gamma,
                                3 => &mut side.intensity,
                                _ => &mut side.black,
                            };
                            ui.spacing_mut().slider_width = 56.;
                            ui.add(egui::Slider::new(value, 0.0..=1.0).show_value(false));
                            ui.add_sized(
                                [61., 21.],
                                egui::DragValue::new(value)
                                    .speed(0.01)
                                    .range(0.0..=1.0)
                                    .max_decimals(3),
                            );
                        }
                    },
                );
            }
        });
    }
}
