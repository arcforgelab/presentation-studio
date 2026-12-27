//! Screen, group and slide label colours share a single sRGB picker.
//! Alpha is independent of RGB, including fully transparent white.
use super::*;
use egui::ecolor::Hsva;

#[derive(Default, Clone)]
struct Picker {
    advanced: bool,
    model: usize,
    hue: f32,
    hex: String,
    last: Option<Color>,
}
fn hex_string([r, g, b, a]: Color) -> String {
    format!("#{a:02X}{r:02X}{g:02X}{b:02X}")
}
fn parse_hex(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    if !matches!(s.len(), 6 | 8) || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let [a, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([r, g, b, if s.len() == 6 { 255 } else { a }])
}
fn hsv(color: Color) -> Hsva {
    let [r, g, b, a] = color.map(|c| f32::from(c) / 255.);
    Hsva::from_rgba_unmultiplied(r, g, b, a)
}
fn rgba(c: Hsva) -> Color {
    c.to_rgba_unmultiplied().map(|n| (n * 255.).round() as u8)
}
fn hue_color(h: f32) -> Color32 {
    let [r, g, b, _] = rgba(Hsva::new(h.rem_euclid(1.), 1., 1., 1.));
    Color32::from_rgb(r, g, b)
}
fn standard(ui: &mut Ui, color: &mut Color) {
    let basics = [
        [255, 255, 255, 0],
        [255; 4],
        [128, 128, 128, 255],
        [0, 0, 0, 255],
        [255, 0, 0, 255],
        [0, 128, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
        [255, 165, 0, 255],
        [128, 0, 128, 255],
    ];
    ui.spacing_mut().interact_size.y = 16.;
    let count = 11;
    ui.spacing_mut().item_spacing = vec2(4., 4.);
    for (n, title) in ["Available Colors", "Standard Colors"]
        .into_iter()
        .enumerate()
    {
        let r = ui
            .allocate_exact_size(vec2(ui.available_width(), 19.), Sense::hover())
            .0;
        ui.painter().rect_filled(r, 0., Color32::from_gray(21));
        ui.painter().text(
            r.left_center() + vec2(3., 0.),
            Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(12.),
            Color32::LIGHT_GRAY,
        );
        for row in 0..if n == 0 { 13 } else { 1 } {
            ui.horizontal(|ui| {
                let total = if n != 0 {
                    basics.len()
                } else if row == 12 {
                    6
                } else {
                    count
                };
                let basic_colors = if n == 1 { &basics[..] } else { &[] };
                for (i, basic) in basic_colors
                    .iter()
                    .copied()
                    .map(Some)
                    .chain(std::iter::repeat(None))
                    .take(total)
                    .enumerate()
                {
                    let c = if let Some(color) = basic {
                        color
                    } else if row == 0 && i < 9 {
                        let v = (i as f32 / 8. * 255.).round() as u8;
                        [v, v, v, 255]
                    } else {
                        let idx = row * count + i - 9;
                        let hue = (idx / 11) as f32 / 12.;
                        let k = idx % 11;
                        let (s, v) = [
                            (0.35, 0.65),
                            (0.5, 0.94),
                            (0.68, 0.97),
                            (0.86, 0.80),
                            (0.66, 0.51),
                            (1., 1.),
                            (0.08, 1.),
                            (0.28, 1.),
                            (0.48, 1.),
                            (0.9, 0.63),
                            (1., 0.43),
                        ][k];
                        rgba(Hsva::new(hue, s, v, 1.))
                    };
                    let (r, hit) = ui.allocate_exact_size(Vec2::splat(16.), Sense::click());
                    if c[3] == 0 {
                        checker(ui, r);
                    } else {
                        ui.painter()
                            .rect_filled(r, 0., Color32::from_rgb(c[0], c[1], c[2]));
                    }
                    ui.painter().rect_stroke(
                        r,
                        0.,
                        Stroke::new(
                            1.,
                            if hit.hovered() {
                                Color32::WHITE
                            } else {
                                Color32::BLACK
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    if hit.on_hover_text(hex_string(c)).clicked() {
                        *color = c;
                        ui.close();
                    }
                }
            });
        }
    }
}
fn checker(ui: &Ui, r: BoxRect) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, 0., Color32::from_gray(246));
    for y in 0..(r.height() / 5.).ceil() as usize {
        for x in 0..(r.width() / 5.).ceil() as usize {
            if (x + y) % 2 == 0 {
                p.rect_filled(
                    BoxRect::from_min_size(
                        r.min + vec2(x as f32 * 5., y as f32 * 5.),
                        Vec2::splat(5.),
                    ),
                    0.,
                    Color32::from_gray(196),
                );
            }
        }
    }
}
fn gradient(ui: &Ui, r: BoxRect, colors: [Color32; 4]) {
    let mut m = egui::Mesh::default();
    for (p, c) in [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ]
    .into_iter()
    .zip(colors)
    {
        m.colored_vertex(p, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    ui.painter().add(m);
}

fn advanced(ui: &mut Ui, controller: &mut Picker, color: &mut Color) {
    let mut c = hsv(*color);
    if c.s > 0. {
        controller.hue = c.h;
    }
    c.h = controller.hue;
    let (outer, hit) = ui.allocate_exact_size(vec2(228., 206.), Sense::click_and_drag());
    let p = ui.painter();
    let center = outer.center();
    let r = BoxRect::from_center_size(center, Vec2::splat(112.));
    let polar = |h: f32, n: f32| center - egui::Vec2::angled(h * std::f32::consts::TAU) * n;
    let mut wheel = egui::Mesh::default();
    for i in 0..=96 {
        let h = i as f32 / 96.;
        let t = hue_color(h);
        wheel.colored_vertex(polar(h, 85.), t);
        wheel.colored_vertex(polar(h, 99.), t);
        if i > 0 {
            let k = i * 2;
            wheel.add_triangle(k - 2, k - 1, k);
            wheel.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(wheel);
    if let Some(pos) = hit.interact_pointer_pos()
        && (hit.dragged() || hit.clicked() || hit.is_pointer_button_down_on())
    {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
        if r.expand(3.).contains(origin) {
            c.s = ((pos.x - r.min.x) / r.width()).clamp(0., 1.);
            c.v = ((r.max.y - pos.y) / r.height()).clamp(0., 1.);
        } else if (origin - center).length() > 77. {
            c.h = ((center - pos).angle() / std::f32::consts::TAU).rem_euclid(1.);
            controller.hue = c.h;
        }
        *color = rgba(c);
    }
    let h = hue_color(c.h);
    gradient(ui, r, [Color32::WHITE, h, Color32::WHITE, h]);
    gradient(
        ui,
        r,
        [
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            Color32::BLACK,
            Color32::BLACK,
        ],
    );
    for pos in [polar(c.h, 92.), r.min + vec2(c.s, 1. - c.v) * r.size()] {
        p.circle_stroke(pos, 5., Stroke::new(3., Color32::BLACK));
        p.circle_stroke(pos, 5., Stroke::new(1.3, Color32::WHITE));
    }
    egui::Frame::new()
        .inner_margin(8)
        .fill(Color32::from_gray(41))
        .show(ui, |ui| {
            ui.set_width(211.);
            ui.spacing_mut().item_spacing = vec2(2., 2.);
            ui.horizontal(|ui| {
                ui.add_space(82.);
                for (i, label) in ["HSV", "HSL", "RGB"].iter().enumerate() {
                    ui.selectable_value(&mut controller.model, i, *label);
                }
            });
            let model = controller.model;
            let l = c.v * (1. - c.s / 2.);
            let ls = if l == 0. || l == 1. {
                0.
            } else {
                (c.v - l) / l.min(1. - l)
            };
            let mut a = match model {
                0 => [c.h * 360., c.s * 100., c.v * 100., c.a * 100.],
                1 => [c.h * 360., ls * 100., l * 100., c.a * 100.],
                _ => color.map(f32::from),
            };
            let fields = [
                ["H", "S", "V", "A"],
                ["H", "S", "L", "A"],
                ["R", "G", "B", "A"],
            ][model];
            let mut changed = false;
            for i in 0..4 {
                ui.horizontal(|ui| {
                    ui.add_sized([17., 18.], egui::Label::new(fields[i]));
                    let m = if model == 2 {
                        255.
                    } else if i == 0 {
                        360.
                    } else {
                        100.
                    };
                    let (r, hit) = ui.allocate_exact_size(vec2(139., 11.), Sense::click_and_drag());
                    if i == 3 {
                        checker(ui, r);
                    }
                    for seg in 0..24 {
                        let pos = seg as f32 / 24.;
                        let mut rgb = *color;
                        let shade = if model == 2 {
                            rgb[i] = (pos * 255.) as u8;
                            Color32::from_rgba_unmultiplied(
                                rgb[0],
                                rgb[1],
                                rgb[2],
                                if i == 3 { rgb[3] } else { 255 },
                            )
                        } else if i == 3 {
                            Color32::from_rgba_unmultiplied(
                                rgb[0],
                                rgb[1],
                                rgb[2],
                                (pos * 255.) as u8,
                            )
                        } else if i == 0 {
                            hue_color(pos)
                        } else {
                            rgb = rgba(Hsva::new(
                                c.h,
                                if i == 1 { pos } else { c.s },
                                if i == 2 { pos } else { c.v },
                                1.,
                            ));
                            Color32::from_rgb(rgb[0], rgb[1], rgb[2])
                        };
                        ui.painter().rect_filled(
                            BoxRect::from_min_size(
                                r.min + vec2(pos * r.width(), 0.),
                                vec2(r.width() / 24. + 0.5, 11.),
                            ),
                            0.,
                            shade,
                        );
                    }
                    if let Some(pt) = hit.interact_pointer_pos() {
                        a[i] = (((pt.x - r.left()) / r.width()).clamp(0., 1.) * m).round();
                        changed = true;
                    }
                    ui.painter().circle_stroke(
                        r.left_center() + vec2(a[i] / m * r.width(), 0.),
                        4.,
                        Stroke::new(2., Color32::WHITE),
                    );
                    changed |= ui
                        .add_sized(
                            [39., 18.],
                            egui::DragValue::new(&mut a[i])
                                .range(0.0..=m)
                                .fixed_decimals(0),
                        )
                        .changed();
                });
            }
            if changed {
                if model == 2 {
                    *color = a.map(|v| v.round() as u8);
                } else {
                    let [h, s, t, alpha] = a;
                    let (s, t) = (s / 100., t / 100.);
                    let (sat, value) = if model == 0 {
                        (s, t)
                    } else {
                        let v = t + s * t.min(1. - t);
                        (if v == 0. { 0. } else { 2. * (1. - t / v) }, v)
                    };
                    controller.hue = h / 360.;
                    *color = rgba(Hsva::new(controller.hue, sat, value, alpha / 100.));
                }
            }
        });
    let field = ui.add_sized(
        [227., 22.],
        egui::TextEdit::singleline(&mut controller.hex)
            .char_limit(9)
            .font(egui::TextStyle::Monospace),
    );
    if field.changed()
        && let Some(parsed) = parse_hex(&controller.hex)
    {
        *color = parsed;
    }
    if !field.has_focus() {
        controller.hex = hex_string(*color);
    }
}
pub(super) fn pick(ui: &mut Ui, color: &mut Color) {
    let (area, response) = ui.allocate_exact_size(vec2(50., 22.), Sense::click());
    let rect = BoxRect::from_min_size(area.min, vec2(33., 22.));
    if color[3] != 255 {
        checker(ui, rect);
    }
    ui.painter().rect_filled(
        rect,
        0.,
        Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]),
    );
    ui.painter().rect_filled(
        BoxRect::from_min_max(rect.right_top(), area.max),
        0.,
        Color32::from_gray(96),
    );
    Icon::ChevronDown.paint(ui, area.right_center() - vec2(8., 0.), 10., Color32::WHITE);
    let picker_id = response.id.with("picker");
    // A colour field inside a context menu must participate in its submenu
    // chain. A second root popup would evict the menu as soon as it opened.
    if egui::containers::menu::is_in_menu(ui) {
        use egui::containers::menu::{MenuConfig, SubMenu};
        SubMenu::new()
            .config(MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
            .show(ui, &response, |ui| {
                ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
                    palette_body(ui, picker_id, color);
                });
            });
        return;
    }
    egui::Popup::menu(&response)
        .width(241.)
        .layout(egui::Layout::top_down(Align::Min))
        .frame(
            egui::Frame::popup(ui.style())
                .corner_radius(1.)
                .fill(Color32::from_gray(68)),
        )
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| palette_body(ui, picker_id, color));
}

fn palette_body(ui: &mut Ui, picker_id: egui::Id, color: &mut Color) {
    let mut state = ui
        .data(|d| d.get_temp::<Picker>(picker_id))
        .unwrap_or_default();
    if state.last != Some(*color) {
        state.hex = hex_string(*color);
    }
    ui.set_width(228.);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.advanced, false, "Standard");
        ui.selectable_value(&mut state.advanced, true, "Advanced");
    });
    if state.advanced {
        advanced(ui, &mut state, color);
    } else {
        standard(ui, color);
    }
    state.last = Some(*color);
    ui.data_mut(|d| d.insert_temp(picker_id, state));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_precedes_the_three_rgb_channels_in_hex() {
        for x in [[255, 255, 255, 0], [52, 82, 211, 255], [0, 0, 0, 127]] {
            assert_eq!(parse_hex(&hex_string(x)), Some(x));
        }
        assert_eq!(parse_hex("2070A0"), Some([32, 112, 160, 255]));
        assert_eq!(parse_hex("#2z2"), None);
    }
}
