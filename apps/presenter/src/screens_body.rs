//! Logical screens, physical outputs and their calibration.
#[path = "screen_device.rs"]
mod device;
#[path = "screen_matrix.rs"]
pub(super) mod matrix;
use super::*;
use egui::{Align, Align2, FontId, Rect as Area, Sense, Stroke, StrokeKind, Ui, vec2};

const PRESETS: [(u32, u32, u32, &str); 9] = [
    (1280, 720, 59940, "720p59.94"),
    (1920, 1080, 30000, "1080p30"),
    (1920, 1080, 50000, "1080p50"),
    (1920, 1080, 59940, "1080p59.94"),
    (1920, 1080, 60000, "1080p60"),
    (3840, 2160, 25000, "4Kp25"),
    (3840, 2160, 30000, "4Kp30"),
    (3840, 2160, 50000, "4Kp50"),
    (3840, 2160, 60000, "4Kp60"),
];

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) enum ScreenTab {
    #[default]
    Hardware,
    Color,
    Corners,
    Alpha,
}

#[derive(Clone)]
pub(super) struct NewScreen {
    pub role: ScreenRole,
    name: String,
    width: u32,
    height: u32,
    rate: f32,
    ndi: bool,
    replace: bool,
    key: bool,
}

fn device_catalog(outputs: &[OutputConfig]) -> Vec<PhysicalDevice> {
    let mut catalog = Vec::new();
    for screen in outputs {
        for slot in 0..screen.device_count() {
            let item = matrix::port(screen, slot);
            for dev in item.fill.into_iter().chain(item.key) {
                if matches!(dev.target, OutputTarget::Placeholder | OutputTarget::Ndi)
                    && !catalog
                        .iter()
                        .any(|d: &PhysicalDevice| d.name == dev.name && d.target == dev.target)
                {
                    catalog.push(dev);
                }
            }
        }
    }
    catalog
}

pub(super) fn add_stage(
    ui: &mut Ui,
    displays: &DisplayStatus,
    ru: bool,
    draft: &mut ScreensDraft,
) -> bool {
    if draft.outputs.len() >= 16 {
        ui.weak(if ru {
            "Достигнут предел экранов"
        } else {
            "Screen limit reached"
        });
        return false;
    }
    ui.set_width(468.);
    let catalog = device_catalog(&draft.outputs);
    if let Some(mut output) = pick_output(
        ui,
        ScreenRole::Stage,
        displays,
        None,
        ru,
        &mut draft.custom,
        &catalog,
    ) {
        output.name = screen_name(&draft.outputs, ScreenRole::Stage, ru);
        draft.selected = Some(output.id.clone());
        draft.choice = Default::default();
        draft.tab = ScreenTab::Hardware;
        draft.outputs.push(output);
        return true;
    }
    false
}

fn screen_name(outputs: &[OutputConfig], role: ScreenRole, ru: bool) -> String {
    let label = match (role, ru) {
        (ScreenRole::Audience, true) => "Экран",
        (ScreenRole::Audience, false) => "Screen",
        (ScreenRole::Stage, true) => "Экран сцены",
        (ScreenRole::Stage, false) => "Stage Screen",
    };
    let mut name = label.to_owned();
    for i in 2..=18 {
        if !outputs.iter().any(|o| o.name == name) {
            break;
        }
        name = format!("{label} {i}");
    }
    name
}

fn pick_output(
    ui: &mut Ui,
    role: ScreenRole,
    displays: &DisplayStatus,
    existing: Option<&OutputConfig>,
    ru: bool,
    custom: &mut Option<NewScreen>,
    catalog: &[PhysicalDevice],
) -> Option<OutputConfig> {
    let tr = |en, rus| if ru { rus } else { en };
    let mut result = None;
    let defaults = |name: &str| {
        let mut output = OutputConfig::placeholder(name, role);
        output.routing.device_name = name.into();
        output
    };
    ui.set_min_width(405.);
    ui.label(RichText::new(tr("System", "Системный")).font(brand::font(14., true)));
    for (index, device) in displays.monitors.iter().enumerate() {
        let (row, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::click());
        if response.hovered() {
            ui.painter()
                .rect_filled(row, 0., Color32::from_rgb(79, 110, 142));
        }
        let active = existing.is_some_and(
            |o| matches!(&o.target,OutputTarget::System{monitor:Some(id),..}if id==&device.id),
        );
        if active {
            ui.painter().text(
                row.left_center() + vec2(11., 0.),
                Align2::CENTER_CENTER,
                "✓",
                FontId::proportional(16.),
                Color32::WHITE,
            );
        }
        let r = Area::from_center_size(row.left_center() + vec2(102., 0.), vec2(147., 64.));
        ui.painter().rect_filled(r, 0., Color32::from_gray(39));
        let tile_width = (r.width() / displays.monitors.len() as f32).min(110.);
        let thumb_height = (tile_width * 0.5625).min(61.);
        for n in 0..displays.monitors.len() {
            let tile = Area::from_min_size(
                egui::pos2(
                    r.left() + tile_width * n as f32,
                    r.center().y - thumb_height * 0.5,
                ),
                vec2(tile_width, thumb_height),
            );
            ui.painter().rect_filled(
                tile,
                0.,
                if index == n {
                    Color32::from_rgb(4, 126, 251)
                } else {
                    Color32::BLACK
                },
            );
        }
        let text = format!("{}\n{} × {}", device.name, device.width, device.height);
        ui.painter().with_clip_rect(row).text(
            row.left_center() + vec2(183., 0.),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(12.),
            Color32::WHITE,
        );
        if response.clicked() {
            let mut out = defaults(&device.name);
            out.width = device.width;
            out.height = device.height;
            out.target = OutputTarget::System {
                monitor: Some(device.id.clone()),
                fullscreen: true,
            };
            result = Some(out);
            ui.close();
        }
    }
    if ui.button(tr("Window", "Окно")).clicked() {
        let mut output = defaults(tr("Screen", "Экран"));
        output.target = OutputTarget::System {
            monitor: None,
            fullscreen: false,
        };
        result = Some(output);
        ui.close();
    }
    for ndi in [true, false] {
        let title = if ndi {
            "NDI"
        } else {
            tr("Placeholder", "Метка-заполнитель")
        };
        ui.label(RichText::new(title).font(brand::font(14., true)));
        for dev in catalog.iter().filter(|d| {
            if ndi {
                matches!(d.target, OutputTarget::Ndi)
            } else {
                matches!(d.target, OutputTarget::Placeholder)
            }
        }) {
            if ui
                .selectable_label(
                    existing.is_some_and(|o| o.routing.device_name == dev.name),
                    matrix::device_name(dev, displays, ru),
                )
                .clicked()
            {
                let mut out = defaults(&dev.name);
                let mut device = dev.clone();
                device.region = OutputRegion::Full;
                device.index = 0;
                device.calibration = Calibration {
                    refresh_millihertz: dev.calibration.refresh_millihertz,
                    ..Default::default()
                };
                out.set_primary(device);
                result = Some(out);
                ui.close();
            }
        }
        ui.menu_button(
            if ndi {
                tr("New NDI", "Новый NDI")
            } else {
                tr("New placeholder", "Новая метка-заполнитель")
            },
            |ui| {
                if ndi {
                    ui.small(tr(
                        "Configuration only. No sender installed.",
                        "Только настройка. Передатчик не установлен.",
                    ));
                }
                for (i, (width, height, rate, label)) in PRESETS.iter().enumerate() {
                    if !ndi && ![0, 1, 5].contains(&i) {
                        continue;
                    }
                    let name = if ndi {
                        (*label).to_owned()
                    } else {
                        format!("{width}  ×  {height}")
                    };
                    if ui.button(name).clicked() {
                        let mut output = defaults(title);
                        output.width = *width;
                        output.height = *height;
                        if ndi {
                            output.target = OutputTarget::Ndi;
                            output.calibration.refresh_millihertz = *rate;
                        }
                        result = Some(output);
                        ui.close();
                    }
                }
                ui.separator();
                if ui
                    .button(tr("Custom size…", "Пользовательский размер…"))
                    .clicked()
                {
                    *custom = Some(NewScreen {
                        role,
                        name: title.into(),
                        width: 1,
                        height: 1,
                        rate: 30.,
                        ndi,
                        replace: existing.is_some(),
                        key: false,
                    });
                    ui.close();
                }
            },
        );
    }
    result
}

fn correction(ui: &mut Ui, cal: &mut Calibration, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let [r, g, b] = &mut cal.rgb;
    for (title, value) in [
        (tr("Red", "Красный"), r),
        (tr("Green", "Зелёный"), g),
        (tr("Blue", "Синий"), b),
        (tr("Gamma", "Гамма-коррекция"), &mut cal.gamma),
        (tr("Black", "Чёрный"), &mut cal.black),
    ] {
        ui.horizontal(|ui| {
            ui.add_space(20.);
            ui.allocate_ui_with_layout(
                vec2(141., 24.),
                egui::Layout::right_to_left(Align::Center),
                |ui| {
                    ui.label(title);
                },
            );
            ui.spacing_mut().slider_width = 250.;
            let mut display = *value / 100.;
            let slider = ui.add(egui::Slider::new(&mut display, -1.0..=1.0).show_value(false));
            let field = ui.add_sized(
                [61., 22.],
                egui::DragValue::new(&mut display)
                    .range(-1.0..=1.)
                    .speed(0.1)
                    .custom_formatter(move |v, _| {
                        let s = format!("{v:.1}");
                        if ru { s.replace('.', ",") } else { s }
                    })
                    .custom_parser(|s| s.replace(',', ".").parse::<f64>().ok()),
            );
            if slider.changed() || field.changed() {
                *value = (display * 100.).clamp(-100., 100.);
            }
        });
    }
}

fn corners(ui: &mut Ui, cal: &mut Calibration, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    ui.checkbox(&mut cal.pin, tr("Enable", "Включить"));
    ui.add_space(5.);
    ui.vertical_centered(|ui| {
        ui.small(tr(
            "Positive values move away from the center.",
            "Положительные значения соответствуют удалению от центра экрана.",
        ))
    });
    ui.add_space(8.);
    ui.add_enabled_ui(cal.pin, |ui| {
        for y in 0..2 {
            ui.horizontal(|ui| {
                let w = ((ui.available_width() - 62.) / 4.).clamp(48., 69.);
                ui.add_space(((ui.available_width() - 4. * w - 36.) * 0.5).max(0.));
                for x in 0..2 {
                    for (j, value) in cal.offsets[2 * y + x].iter_mut().enumerate() {
                        ui.allocate_ui_with_layout(
                            vec2(w, 40.),
                            egui::Layout::top_down(Align::Center),
                            |ui| {
                                ui.add_sized(
                                    [w - 5., 21.],
                                    egui::DragValue::new(value).range(-16384..=16384),
                                );
                                ui.small(if j == 0 { "ΔX" } else { "ΔY" });
                            },
                        );
                    }
                    if x == 0 {
                        ui.add_space(16.);
                    }
                }
            });
        }
        if cal.pin {
            ui.vertical_centered(|ui| {
                if ui
                    .add_sized(
                        [100., 22.],
                        egui::Button::new(tr("Reset all", "Сбросить всё")),
                    )
                    .clicked()
                {
                    cal.offsets = [[0; 2]; 4];
                }
            });
        }
    });
}
pub(super) fn screens_body(
    ui: &mut Ui,
    draft: &mut ScreensDraft,
    layouts: &[StageLayout],
    displays: &DisplayStatus,
    ru: bool,
    height: f32,
) {
    let tr = |en, rus| if ru { rus } else { en };
    controls::set_widths(ui);
    let (body, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let side = Area::from_min_size(body.min, vec2(240., height));
    ui.painter().rect_filled(side, 0., Color32::from_gray(47));
    let left = |y: f32, h: f32| Area::from_min_size(side.min + vec2(0., y), vec2(side.width(), h));
    let half = (height - 81.) * 0.5;
    let catalog = device_catalog(&draft.outputs);
    let mut duplicate = None;
    let old_id = draft.selected.clone();
    let mut remove = None;
    for (i, role) in [ScreenRole::Audience, ScreenRole::Stage]
        .into_iter()
        .enumerate()
    {
        let head = left(i as f32 * half, 35.);
        ui.painter().rect_filled(head, 0., Color32::from_gray(35));
        let mut on = draft.outputs.iter().any(|o| o.role == role && o.enabled);
        let title = if role == ScreenRole::Audience {
            tr("Audience", "Зрительный зал")
        } else {
            tr("Stage", "Сцена")
        };
        let mut toggle = ui.new_child(egui::UiBuilder::new().id_salt(("toggle", i)).max_rect(
            Area::from_min_size(head.min + vec2(10., 8.), vec2(34., 22.)),
        ));
        if controls::switch(&mut toggle, &mut on, title).changed() {
            if !draft.outputs.iter().any(|o| o.role == role) {
                draft.add(role, ru);
            }
            for output in draft.outputs.iter_mut().filter(|o| o.role == role) {
                output.enabled = on && !output.routing.disabled;
                if output.enabled
                    && output.routing.device_name.is_empty()
                    && matches!(output.target, OutputTarget::Placeholder)
                {
                    output.target = OutputTarget::System {
                        monitor: None,
                        fullscreen: false,
                    };
                }
            }
        }
        ui.painter().text(
            head.left_center() + vec2(52., 0.),
            Align2::LEFT_CENTER,
            title,
            brand::font(17., true),
            Color32::from_gray(238),
        );
        let add = ui.interact(
            Area::from_center_size(head.right_center() - vec2(20., 0.), Vec2::splat(25.)),
            ui.id().with(("new-output", i)),
            Sense::click(),
        );
        Icon::Plus.paint(
            ui,
            add.rect.center(),
            19.,
            if add.hovered() { Color32::WHITE } else { MUTED },
        );
        egui::Popup::menu(&add)
            .layout(egui::Layout::top_down_justified(Align::Min))
            .frame(crate::ui::toolbar::menu::menu_frame_for(true))
            .width(411.)
            .show(|ui| {
                crate::ui::toolbar::menu::desktop_menu_style(ui);
                ui.set_width(411.);
                if draft.outputs.len() >= 16 {
                    ui.weak(tr("Screen limit reached", "Достигнут предел экранов"));
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(493.)
                    .show(ui, |ui| {
                        if let Some(mut output) =
                            pick_output(ui, role, displays, None, ru, &mut draft.custom, &catalog)
                        {
                            output.name = screen_name(&draft.outputs, role, ru);
                            draft.selected = Some(output.id.clone());
                            draft.outputs.push(output);
                        }
                        if role == ScreenRole::Stage {
                            return;
                        }
                        for (name, mode) in [
                            (tr("Grouped…", "В группе…"), SplitMode::Grouped),
                            (
                                tr("Edge blend…", "С наложением краёв…"),
                                SplitMode::EdgeBlend,
                            ),
                        ] {
                            if ui.button(name).clicked() {
                                draft.add(role, ru);
                                if let Some(active) = draft.outputs.last_mut() {
                                    active.configure_grid(mode, 1, 2);
                                }
                                ui.close();
                            }
                        }
                    });
            });
        let list = Area::from_min_size(head.left_bottom(), vec2(side.width(), half - 35.));
        let mut pane = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(list)
                .id_salt(("role-list", i)),
        );
        pane.set_clip_rect(list.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .max_height(list.height())
            .auto_shrink([false, false])
            .show(&mut pane, |ui| {
                for output in draft.outputs.iter_mut().filter(|o| o.role == role) {
                    let (rect, r) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click());
                    if r.clicked() || r.secondary_clicked() {
                        draft.selected = Some(output.id.clone());
                    }
                    if r.double_clicked() {
                        draft.choice.rename = Some((output.id.clone(), output.name.clone(), true));
                    }
                    let selected = draft.selected.as_ref() == Some(&output.id);
                    if selected || r.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            2.,
                            Color32::from_gray(if selected { 89 } else { 66 }),
                        );
                    }
                    let c = if output.routing.disabled {
                        Color32::from_gray(123)
                    } else {
                        Color32::from_gray(232)
                    };
                    let mut done = false;
                    if let Some((id, name, focus)) = &mut draft.choice.rename
                        && id == &output.id
                    {
                        let edit = ui.put(
                            Area::from_min_size(
                                rect.min + vec2(5., 3.),
                                vec2(rect.width() - 12., 22.),
                            ),
                            egui::TextEdit::singleline(name)
                                .char_limit(180)
                                .id_salt(("logical-name", &output.id)),
                        );
                        if *focus {
                            crate::ui::creation::select_name(ui.ctx(), &edit, name);
                            *focus = false;
                        } else if ui
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                        {
                            done = true;
                        } else if edit.lost_focus() {
                            if !name.trim().is_empty() {
                                output.name = name.trim().to_owned();
                            }
                            done = true;
                        }
                    } else {
                        ui.painter()
                            .with_clip_rect(rect.intersect(ui.clip_rect()))
                            .text(
                                rect.min + vec2(7., 6.),
                                Align2::LEFT_TOP,
                                &output.name,
                                brand::font(14., true),
                                c,
                            );
                    }
                    if done {
                        draft.choice.rename = None;
                    }
                    let [w, h] = output.logical_size();
                    ui.painter().text(
                        rect.min + vec2(7., 26.),
                        Align2::LEFT_TOP,
                        format!("{w} x {h}"),
                        FontId::proportional(12.),
                        if output.routing.disabled {
                            Color32::from_gray(98)
                        } else {
                            MUTED
                        },
                    );
                    let keys = selected
                        && draft.choice.rename.is_none()
                        && !ui.ctx().egui_wants_keyboard_input()
                        && !egui::Popup::is_any_open(ui.ctx());
                    if keys
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
                    {
                        remove = Some(output.id.clone());
                    }
                    if keys
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D))
                    {
                        duplicate = Some(output.id.clone());
                    }
                    egui::Popup::context_menu(&r)
                        .frame(crate::ui::toolbar::menu::menu_frame_for(true))
                        .width(221.)
                        .show(|ui| {
                            crate::ui::toolbar::menu::desktop_menu_style(ui);
                            ui.set_width(222.);
                            let row = crate::ui::toolbar::popovers::row;
                            if row(ui, tr("Rename", "Переименовать"), "", false, true).clicked()
                            {
                                draft.choice.rename =
                                    Some((output.id.clone(), output.name.clone(), true));
                                ui.close();
                            }
                            let title = if output.routing.disabled {
                                tr("Enable", "Включить")
                            } else {
                                tr("Disable", "Отключено")
                            };
                            if row(ui, title, "", false, true).clicked() {
                                output.routing.disabled = !output.routing.disabled;
                                output.enabled = !output.routing.disabled && on;
                                ui.close();
                            }
                            if row(ui, tr("Delete", "Удалить"), "Delete", false, true).clicked()
                            {
                                remove = Some(output.id.clone());
                                ui.close();
                            }
                            crate::ui::toolbar::menu::desktop_menu_divider(ui);
                        });
                }
            });
    }
    if let Some(id) = remove {
        draft.selected = Some(id);
        draft.remove_selected();
    }
    if draft.selected != old_id {
        draft.choice.slot = 0;
        draft.choice.seam = None;
    }
    let mut foot = ui.new_child(egui::UiBuilder::new().max_rect(left(height - 81., 81.)));
    row(&mut foot, 40., |ui| {
        setting(
            ui,
            tr("Identify screens", "Определить экраны"),
            |ui| controls::switch(ui, &mut draft.identify, "Identify screens"),
        );
    });
    foot.add_space(7.);
    foot.vertical_centered(|ui| {
        draft.patterns = ui
            .add_sized(
                [199., 23.],
                egui::Button::new(tr("Test Patterns", "Тестовые паттерны")),
            )
            .clicked();
    });
    let right = Area::from_min_max(side.right_top() + vec2(1., 0.), body.max);
    ui.painter().rect_filled(right, 0., Color32::from_gray(47));
    let Some(output) = draft
        .outputs
        .iter_mut()
        .find(|o| Some(&o.id) == draft.selected.as_ref())
    else {
        ui.painter().text(
            right.center(),
            Align2::CENTER_CENTER,
            tr(
                "Add a screen to configure output.",
                "Добавьте экран для настройки вывода.",
            ),
            FontId::proportional(14.),
            MUTED,
        );
        return;
    };
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    inner.set_clip_rect(right.intersect(ui.clip_rect()));
    inner.spacing_mut().item_spacing.y = 0.;
    let ui = &mut inner;
    let (head, _) = ui.allocate_exact_size(vec2(right.width(), 44.), Sense::hover());
    let primary = Area::from_min_max(head.min + vec2(10., 3.), head.center_bottom());
    ui.painter().with_clip_rect(primary).text(
        primary.min,
        Align2::LEFT_TOP,
        &output.name,
        brand::font(17., true),
        Color32::WHITE,
    );
    ui.painter().text(
        primary.min + vec2(0., 21.),
        Align2::LEFT_TOP,
        {
            let [w, h] = output.logical_size();
            format!("{w} x {h}")
        },
        FontId::proportional(11.5),
        Color32::WHITE,
    );
    ui.interact(primary, ui.id().with("screen-heading"), Sense::click())
        .context_menu(|ui| {
            ui.menu_button(tr("Layers", "Слои"), |ui| {
                for layer in Layer::ALL {
                    ui.checkbox(
                        output.layers.entry(layer).or_insert(true),
                        layer_label(layer, ru),
                    );
                }
            });
            if output.role == ScreenRole::Stage {
                ui.menu_button(tr("Stage layout", "Макет сцены"), |ui| {
                    if ui
                        .selectable_label(!draft.assignments.contains_key(&output.id), "Default")
                        .clicked()
                    {
                        draft.assignments.remove(&output.id);
                        ui.close();
                    }
                    for layout in layouts {
                        if ui
                            .selectable_label(
                                draft.assignments.get(&output.id) == Some(&layout.id),
                                &layout.name,
                            )
                            .clicked()
                        {
                            draft
                                .assignments
                                .insert(output.id.clone(), layout.id.clone());
                            ui.close();
                        }
                    }
                });
            }
            if ui.button(tr("Duplicate", "Дублировать")).clicked() {
                duplicate = Some(output.id.clone());
                ui.close();
            }
        });
    let mut menu = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Area::from_min_max(
                head.center_top(),
                head.max - vec2(7., 0.),
            ))
            .layout(egui::Layout::right_to_left(Align::Center)),
    );
    let mut background = output.calibration.background.unwrap_or([255, 255, 255, 0]);
    controls::swatch_picker(&mut menu, &mut background);
    let mut enabled = output.calibration.background.is_some();
    if menu
        .checkbox(&mut enabled, tr("Screen color", "Цвет экрана"))
        .changed()
        || background != output.calibration.background.unwrap_or([255, 255, 255, 0])
    {
        output.calibration.background =
            if enabled || output.calibration.background.is_none() && background[3] > 0 {
                Some(background)
            } else {
                None
            };
        output
            .layers
            .insert(Layer::ScreenColor, output.calibration.background.is_some());
    }
    egui::Frame::new()
        .fill(Color32::from_gray(36))
        .inner_margin(egui::Margin::symmetric(9, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                matrix::grid_controls(ui, output, &mut draft.choice, ru);
            });
        });
    // Layers and stage layouts are accessible from the screen context menu.
    let preview_height = (height - 420.).clamp(92., 222.);
    matrix::draw_preview(ui, output, displays, &mut draft.choice, ru, preview_height);
    let slot = draft.choice.slot;
    let mut port = matrix::port(output, slot);
    let was_port = port.clone();
    let port_name = |p: &ScreenPort| {
        p.fill
            .as_ref()
            .map(|d| matrix::device_name(d, displays, ru))
            .unwrap_or_else(|| tr("Not configured", "Не настроено").into())
    };
    let seam = draft
        .choice
        .seam
        .filter(|i| *i < output.routing.edges.len());
    let title = if let Some(i) = seam {
        format!(
            "{} + {}",
            port_name(&matrix::port(output, i)),
            port_name(&matrix::port(output, i + 1))
        )
    } else {
        port_name(&port)
    };
    ui.add_space(9.);
    ui.horizontal(|ui| {
        ui.add_space(9.);
        ui.add(egui::Label::new(egui::RichText::new(title).size(13.5)).truncate());
    });
    ui.add_space(5.);
    if output.role == ScreenRole::Stage {
        draft.tab = ScreenTab::Hardware;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.;
        ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_gray(108);
        ui.visuals_mut().selection.bg_fill = Color32::from_rgb(59, 112, 165);
        if seam.is_some() {
            ui.add_space(((ui.available_width() - 111.) / 2.).max(0.));
            if ui
                .add_sized(
                    [111., 21.],
                    egui::Button::new(tr("Edge Blend", "Наложение краев")).selected(true),
                )
                .clicked()
            {
                draft.choice.seam = None;
            }
            return;
        }
        let audience = output.role == ScreenRole::Audience;
        ui.add_space(((ui.available_width() - if audience { 377. } else { 95. }) * 0.5).max(0.));
        for (tab, name, w) in [
            (ScreenTab::Hardware, tr("Hardware", "Оборудование"), 95.),
            (ScreenTab::Color, tr("Color", "Цвет"), 78.),
            (
                ScreenTab::Corners,
                tr("Corner Pin", "Прикрепление угла"),
                120.,
            ),
            (ScreenTab::Alpha, tr("Alpha Key", "Альфа-канал"), 81.),
        ] {
            if ui
                .add_sized(
                    [w, 21.],
                    egui::Button::new(name)
                        .selected(draft.tab == tab)
                        .corner_radius(0.),
                )
                .clicked()
            {
                draft.tab = tab;
            }
            if !audience {
                break;
            }
        }
    });
    let area = Area::from_min_max(ui.cursor().min + vec2(19., 0.), right.max - vec2(20., 40.));
    ui.painter().rect_filled(area, 0., Color32::from_gray(66));
    ui.painter().rect_stroke(
        area,
        0.,
        Stroke::new(1., Color32::from_gray(106)),
        StrokeKind::Inside,
    );
    let child = area.shrink(12.);
    let mut tab = ui.new_child(egui::UiBuilder::new().max_rect(child).id_salt((
        "screen-options",
        &output.id,
        slot,
    )));
    tab.set_clip_rect(child.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().max_height(child.height()).auto_shrink([false,false]).show(&mut tab,|ui|{
        ui.set_width(child.width());
        if let Some(i)=seam {
            let max=output.tile_size()[0]/2;
            matrix::edit_blend(ui,&mut output.routing.edges[i],max,ru);
            return
        }
        let cal=port.fill.as_mut().map_or(&mut port.pending,|d| &mut d.calibration);
        match draft.tab{
            ScreenTab::Hardware=>device::hardware(ui,&mut port.fill,output.role,displays,ru,&mut draft.custom,&catalog,false),
            ScreenTab::Color=>correction(ui,cal,ru),
            ScreenTab::Corners=>corners(ui,cal,ru),
            ScreenTab::Alpha=>{
                ui.add_space(9.);
                ui.horizontal(|ui|{
                    ui.add_space(93.);
                    ui.label(tr("Alpha type:","Тип альфа-канала:"));
                    let modes=[(AlphaMode::None,tr("None","Нет")),(AlphaMode::Premultiplied,tr("Premultiplied","Предумноженный")),(AlphaMode::Straight,tr("Straight","Прямой"))];
                    egui::ComboBox::from_id_salt("alpha-mode").selected_text(modes.iter().find(|m|m.0==cal.alpha).unwrap().1).width(249.).show_ui(ui,|ui|{
                        for (mode,title) in modes{ui.selectable_value(&mut cal.alpha,mode,title);}
                    });
                    ui.with_layout(egui::Layout::right_to_left(Align::Center),|ui|{
                        ui.add_sized([22.,22.],egui::Label::new("?")).on_hover_text(tr("The key device displays opacity in grayscale.","На выходе ключа непрозрачность отображается в градациях серого."));
                    });
                });
                if cal.alpha!=AlphaMode::None{
                    ui.add_space(10.);ui.separator();ui.add_space(10.);
                    device::hardware(ui,&mut port.key,output.role,displays,ru,&mut draft.custom,&catalog,true);
                    if let Some(custom)=&mut draft.custom{custom.key=true;}
                }
            }
        }
    });
    if port != was_port {
        if was_port.fill.is_none()
            && let Some(dev) = &mut port.fill
        {
            let rate = dev.calibration.refresh_millihertz;
            dev.calibration = was_port.pending;
            dev.calibration.refresh_millihertz = rate;
        }
        if port.fill.is_none()
            && let Some(old) = &was_port.fill
        {
            if slot == 0 {
                output.enabled = false;
                port.fill = Some(PhysicalDevice {
                    name: tr("Placeholder", "Метка-заполнитель").into(),
                    size: old.size,
                    ..Default::default()
                });
            } else {
                port.pending = old.calibration;
            }
        }
        matrix::set_port(output, slot, port);
    }
    let help = Area::from_center_size(right.right_bottom() - vec2(27., 20.), Vec2::splat(22.));
    ui.put(help, egui::Button::new("?").corner_radius(11.))
        .on_hover_text(tr(
            "Select an output tile or a shared edge to edit it.",
            "Выберите выход на схеме или область наложения для редактирования.",
        ));
    if let Some(id) = duplicate {
        draft.selected = Some(id);
        draft.duplicate_selected(ru);
        draft.choice = Default::default();
    }
}
pub(super) fn custom_dialog(ctx: &egui::Context, draft: &mut ScreensDraft, ru: bool) {
    let tr = |en, rus| if ru { rus } else { en };
    let Some(mut custom) = draft.custom.take() else {
        return;
    };
    let mut open = true;
    let mut cancel = false;
    let mut apply = false;
    egui::Window::new(if custom.ndi {
        tr("New NDI output", "Новый выход NDI")
    } else {
        tr("New placeholder output", "Новый выход метки-заполнителя")
    })
    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
    .open(&mut open)
    .resizable(false)
    .collapsible(false)
    .show(ctx, |ui| {
        ui.set_width(365.);
        setting(ui, tr("Name", "Название"), |ui| {
            ui.add_sized([259., 22.], egui::TextEdit::singleline(&mut custom.name))
        });
        ui.horizontal(|ui| {
            ui.label(tr("Width", "Ширина"));
            ui.add(egui::DragValue::new(&mut custom.width).range(1..=16384));
            ui.label(tr("Height", "Высота"));
            ui.add(egui::DragValue::new(&mut custom.height).range(1..=16384));
        });
        if custom.ndi {
            ui.add(
                egui::DragValue::new(&mut custom.rate)
                    .range(1.0..=240.)
                    .suffix(" fps"),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            apply = ui
                .add_enabled(!custom.name.trim().is_empty(), egui::Button::new("OK"))
                .clicked();
            cancel = ui.button(tr("Cancel", "Отмена")).clicked();
        });
    });
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if apply || (!custom.name.trim().is_empty() && ctx.input(|i| i.key_pressed(egui::Key::Enter))) {
        let mut output = OutputConfig::placeholder(custom.name.trim(), custom.role);
        output.width = custom.width;
        output.height = custom.height;
        if custom.ndi {
            output.target = OutputTarget::Ndi;
            output.calibration.refresh_millihertz = (custom.rate * 1000.).round() as u32;
        }
        output.routing.device_name = output.name.clone();
        if custom.replace {
            if let Some(previous) = draft
                .outputs
                .iter_mut()
                .find(|p| Some(&p.id) == draft.selected.as_ref())
            {
                let slot = draft.choice.slot;
                let mut port = matrix::port(previous, slot);
                let mut dev = output.primary();
                if custom.key {
                    port.key = Some(dev);
                } else {
                    let rate = dev.calibration.refresh_millihertz;
                    dev.calibration = port.fill.map_or(port.pending, |d| d.calibration);
                    dev.calibration.refresh_millihertz = rate;
                    dev.adjust(OutputRegion::Full, 0);
                    port.fill = Some(dev);
                }
                matrix::set_port(previous, slot, port);
            }
        } else if draft.outputs.len() < 16 {
            output.name = screen_name(&draft.outputs, output.role, ru);
            draft.selected = Some(output.id.clone());
            draft.choice = Default::default();
            draft.tab = ScreenTab::Hardware;
            draft.outputs.push(output);
        }
    } else if open && !cancel && !esc {
        draft.custom = Some(custom);
    }
}
