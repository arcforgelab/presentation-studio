//! Ekkya identity. Motion and geometry are drawn locally, without a web view.
use egui::{Color32 as C, FontFamily, FontId, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};

pub fn install(fonts: &mut egui::FontDefinitions) {
    for (key, bytes) in [
        (
            "ek-latin",
            include_bytes!("../assets/inter/latin-440.ttf").as_slice(),
        ),
        (
            "ek-cyrillic",
            include_bytes!("../assets/inter/cyrillic-440.ttf").as_slice(),
        ),
        (
            "ek-latin-bold",
            include_bytes!("../assets/inter/latin-670.ttf").as_slice(),
        ),
        (
            "ek-cyrillic-bold",
            include_bytes!("../assets/inter/cyrillic-670.ttf").as_slice(),
        ),
        (
            "ek-heavy",
            include_bytes!("../assets/inter/latin-760.ttf").as_slice(),
        ),
    ] {
        fonts.font_data.insert(
            key.into(),
            std::sync::Arc::new(egui::FontData::from_static(bytes)),
        );
    }
    for (name, keys) in [
        (
            "ekkya",
            vec!["ek-latin", "ek-cyrillic", "studio-ui", "studio-fallback"],
        ),
        (
            "ekkya-bold",
            vec![
                "ek-latin-bold",
                "ek-cyrillic-bold",
                "studio-ui-bold",
                "studio-fallback",
            ],
        ),
        (
            "ekkya-heavy",
            vec![
                "ek-heavy",
                "ek-cyrillic-bold",
                "studio-ui-bold",
                "studio-fallback",
            ],
        ),
    ] {
        fonts.families.insert(
            FontFamily::Name(name.into()),
            keys.into_iter().map(String::from).collect(),
        );
    }
}
pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(
        size,
        FontFamily::Name(if bold { "ekkya-bold" } else { "ekkya" }.into()),
    )
}
pub fn text(
    ui: &Ui,
    at: Pos2,
    anchor: egui::Align2,
    title: &str,
    size: f32,
    bold: bool,
    color: C,
) -> Rect {
    let mut job =
        egui::text::LayoutJob::simple_singleline(title.to_owned(), font(size, bold), color);
    job.sections[0].format.extra_letter_spacing = if size >= 21. {
        -0.035 * size
    } else {
        -0.012 * size
    };
    let galley = ui.painter().layout_job(job);
    let rect = anchor.anchor_size(at, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect
}
fn blended(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0., 1.);
    let out = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    C::from_rgb(out(a.r(), b.r()), out(a.g(), b.g()), out(a.b(), b.b()))
}

pub fn mark(ui: &Ui, rect: Rect, time: Option<f32>) {
    let painter = ui.painter();
    let size = rect.width().min(rect.height());
    let rect = Rect::from_center_size(rect.center(), Vec2::splat(size));
    let radius = size * 0.29;
    if time.is_some() {
        for i in 1..=17 {
            let grow = i as f32 * size * 0.025;
            painter.rect_filled(
                rect.expand(grow),
                radius + grow,
                C::from_rgba_unmultiplied(116, 89, 255, 4),
            );
        }
    }
    let steps = (size * 0.7).clamp(10., 105.) as usize;
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let f = i as f32 / steps as f32;
        let y = f * size;
        let z = (radius - y).max(y + radius - size).max(0.);
        let dx = radius - (radius * radius - z * z).max(0.).sqrt();
        for (x, factor) in [(dx, 0.), (size - dx, 1.)] {
            let t = (f + factor * 0.24) / 1.24;
            let color = if t < 0.40 {
                blended(
                    C::from_rgb(145, 125, 255),
                    C::from_rgb(105, 83, 243),
                    t / 0.4,
                )
            } else {
                blended(
                    C::from_rgb(105, 83, 243),
                    C::from_rgb(73, 51, 206),
                    (t - 0.4) / 0.6,
                )
            };
            mesh.colored_vertex(rect.min + vec2(x, y), color);
        }
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    painter.add(mesh);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new((size * 0.012).max(0.7), C::from_white_alpha(51)),
        egui::StrokeKind::Inside,
    );
    for (i, h) in [0.21, 0.50, 0.71, 0.42, 0.62, 0.23].into_iter().enumerate() {
        let phase = time.map_or(1., |t| {
            let x = (t / 1.46 - i as f32 * 0.065).rem_euclid(1.);
            if x < 0.64 {
                1. - 0.36 * ((x * std::f32::consts::PI / 0.64).sin()).powi(2) * (x * 7.).sin()
            } else {
                1.
            }
        });
        let center = rect.center() + vec2((i as f32 - 2.5) * size * 0.136, 0.);
        painter.rect_filled(
            Rect::from_center_size(center, vec2(size * 0.078, h * phase * size)),
            size * 0.04,
            C::WHITE,
        );
    }
}
pub fn lockup(ui: &Ui, center: Pos2, size: f32) {
    let mut job = egui::text::LayoutJob::default();
    for (part, family, color, spacing) in [
        ("Ekkya", "ekkya-heavy", C::WHITE, -0.056),
        (" Studio", "ekkya", C::from_rgb(232, 227, 255), -0.045),
    ] {
        job.append(
            part,
            0.,
            egui::TextFormat {
                font_id: FontId::new(size, FontFamily::Name(family.into())),
                color,
                extra_letter_spacing: size * spacing,
                ..Default::default()
            },
        );
    }
    let g = ui.painter().layout_job(job);
    ui.painter().galley(center - g.size() * 0.5, g, C::WHITE);
}

pub fn background(ui: &Ui, rect: Rect, splash: bool) {
    let mut mesh = egui::Mesh::default();
    let cols = 48;
    let rows = 32;
    for row in 0..=rows {
        let y = row as f32 / rows as f32;
        for col in 0..=cols {
            let x = col as f32 / cols as f32;
            let glow = |cx: f32, cy: f32, rx: f32, ry: f32| {
                (-((x - cx) / rx).powi(2) - ((y - cy) / ry).powi(2)).exp()
            };
            let color = if splash {
                let c = blended(C::from_rgb(16, 9, 48), C::from_rgb(31, 18, 87), y);
                let c = blended(
                    c,
                    C::from_rgb(69, 48, 170),
                    0.52 * glow(0.48, 0.41, 0.40, 0.56),
                );
                let c = blended(
                    c,
                    C::from_rgb(104, 55, 211),
                    0.29 * glow(0.04, 0.83, 0.46, 0.38),
                );
                blended(
                    c,
                    C::from_rgb(195, 93, 151),
                    0.24 * glow(1.01, 0.8, 0.34, 0.35),
                )
            } else {
                let c = blended(
                    C::from_rgb(26, 26, 29),
                    C::from_rgb(91, 65, 218),
                    0.96 * glow(1.04, -0.045, 0.218, 0.2),
                );
                let c = blended(
                    c,
                    C::from_rgb(248, 157, 184),
                    0.42 * glow(1.06, -0.05, 0.13, 0.13),
                );
                blended(
                    c,
                    C::from_rgb(87, 62, 199),
                    0.52 * glow(0.10, 0.98, 0.39, 0.15),
                )
            };
            let pos = pos2(
                rect.left() + x * rect.width(),
                rect.top() + y * rect.height(),
            );
            mesh.colored_vertex(pos, color);
            if col > 0 && row > 0 {
                let n = row * (cols + 1) + col;
                mesh.add_triangle(n - cols - 2, n - cols - 1, n);
                mesh.add_triangle(n - cols - 2, n, n - 1);
            }
        }
    }
    ui.painter().add(mesh);
}

fn curve(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let u = 1. - t;
    u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d
}
pub fn waves(ui: &Ui, rect: Rect, time: f32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    for family in 0..2 {
        let mut mesh = egui::Mesh::default();
        for row in 0..20 {
            let r = row as f32;
            let y = if family == 0 {
                [
                    52. + 8. * r,
                    -80. + 11. * r,
                    365. - 3. * r,
                    230. + 3. * r,
                    95. + 9. * r,
                    111. + 5. * r,
                    256. - 3. * r,
                ]
            } else {
                [
                    152. + 4. * r,
                    72. + 5. * r,
                    339. - 4. * r,
                    289. + 2. * r,
                    239. + 8. * r,
                    42. + 8. * r,
                    8. + 8. * r,
                ]
            };
            let x = if family == 0 {
                [-40., 260., 398., 762., 1126., 1150., 1480.]
            } else {
                [-40., 260., 408., 728., 1048., 1080., 1480.]
            };
            let mut previous = Pos2::ZERO;
            for i in 0..=144 {
                let k = if i <= 72 { 0 } else { 3 };
                let t = (i % 72) as f32 / 72.;
                let t = if i == 72 || i == 144 { 1. } else { t };
                let px = curve(x[k], x[k + 1], x[k + 2], x[k + 3], t) / 1440.;
                let py = (40. + curve(y[k], y[k + 1], y[k + 2], y[k + 3], t)) / 440.;
                let center = pos2(
                    rect.left() + px * rect.width(),
                    rect.top()
                        + py * rect.height()
                        + (time * 1.4 + px * 5. + family as f32 * 2.2).sin() * 3.,
                );
                let color = if family == 0 {
                    blended(C::from_rgb(133, 107, 255), C::from_rgb(215, 184, 255), px)
                } else {
                    blended(
                        C::from_rgb(115, 74, 242),
                        C::from_rgb(255, 169, 191),
                        ((px - 0.38) * 2.).clamp(0., 1.),
                    )
                };
                let alpha = if row == 0 {
                    245
                } else {
                    (135. - r * 5.4) as u8
                };
                let idx = mesh.vertices.len() as u32;
                for side in [-1., 1.] {
                    mesh.colored_vertex(
                        center + vec2(0., side * if row == 0 { 0.9 } else { 0.37 }),
                        C::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
                    );
                }
                if i > 0 {
                    mesh.add_triangle(idx - 2, idx - 1, idx);
                    mesh.add_triangle(idx, idx - 1, idx + 1);
                    if row == 0 {
                        painter.line_segment(
                            [previous, center],
                            Stroke::new(
                                7.,
                                C::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 18),
                            ),
                        );
                    }
                }
                previous = center;
            }
        }
        painter.add(mesh);
    }
}
pub fn splash(ui: &Ui, area: Rect, time: f32) {
    background(ui, area, true);
    let scale = (area.width() / 800.).min(area.height() / 500.);
    let center = area.center();
    waves(
        ui,
        Rect::from_min_size(
            pos2(area.left(), area.top() + area.height() * 0.65),
            vec2(area.width(), area.height() * 0.32),
        ),
        time,
    );
    mark(
        ui,
        Rect::from_center_size(center - vec2(0., 85. * scale), Vec2::splat(159. * scale)),
        Some(time),
    );
    lockup(ui, center + vec2(0., 58. * scale), 66. * scale);
    text(
        ui,
        center + vec2(0., 216. * scale),
        egui::Align2::CENTER_CENTER,
        env!("CARGO_PKG_VERSION"),
        12. * scale,
        false,
        C::from_rgb(211, 205, 247),
    );
}
