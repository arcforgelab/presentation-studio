//! Independently drawn editor controls, following the supplied inspector's grouping.
use egui::{Color32, Sense, Stroke, Vec2};
use presenter_core::{Color, ObjectContent, ObjectFill, Rect, SlideObject};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Tab {
    Shape,
    #[default]
    Text,
}

pub(crate) fn rotated_corners(rect: Rect, rotation: f32) -> [egui::Pos2; 4] {
    let center = egui::pos2(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let radians = rotation.to_radians();
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| {
        center
            + rotate(
                Vec2::new(x * rect.width / 2.0, y * rect.height / 2.0),
                radians,
            )
    })
}

fn rotate(vector: Vec2, radians: f32) -> Vec2 {
    let (sin, cos) = radians.sin_cos();
    Vec2::new(
        vector.x * cos - vector.y * sin,
        vector.x * sin + vector.y * cos,
    )
}

pub(crate) fn copy_modifier(modifiers: egui::Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.alt
    } else {
        modifiers.ctrl
    }
}

pub(crate) fn rotate_modifier(modifiers: egui::Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.mac_cmd
    } else {
        modifiers.alt
    }
}

/// Keep the original rectangle until release. A late pointer event or moving
/// back towards a minimum size must not accumulate rounding or clamping error.
#[derive(Clone, Copy)]
pub(crate) struct HandleDrag {
    bounds: Rect,
    rotation: f32,
    handle: usize,
    from_center: bool,
    rotate: bool,
}

impl HandleDrag {
    pub(crate) fn new(
        object: &SlideObject,
        handle: usize,
        modifiers: egui::Modifiers,
        can_rotate: bool,
    ) -> Self {
        Self {
            bounds: object.rect,
            rotation: object.rotation,
            handle,
            from_center: copy_modifier(modifiers),
            rotate: can_rotate && rotate_modifier(modifiers),
        }
    }
    pub(crate) fn apply(self, object: &mut SlideObject, delta: Vec2, shift: bool) {
        if self.rotate {
            let r = self.bounds;
            let center = egui::pos2(r.x + r.width * 0.5, r.y + r.height * 0.5);
            let corners = rotated_corners(r, self.rotation);
            let origin = if self.handle < 4 {
                corners[self.handle]
            } else {
                corners[self.handle - 4].lerp(corners[(self.handle - 3) % 4], 0.5)
            };
            let start = origin - center;
            let end = start + delta;
            if end.length_sq() < 0.001 || start.length_sq() < 0.001 {
                return;
            }
            let angle = self.rotation + (end.angle() - start.angle()).to_degrees();
            object.rotation = (if shift {
                (angle / 15.).round() * 15.
            } else {
                angle
            })
            .rem_euclid(360.);
        } else {
            let mut rect = resize_corner(
                self.bounds,
                self.rotation,
                self.handle,
                if self.from_center { delta * 2. } else { delta },
                object.appearance.aspect_locked || shift,
            );
            if self.from_center {
                rect.x = self.bounds.x + (self.bounds.width - rect.width) * 0.5;
                rect.y = self.bounds.y + (self.bounds.height - rect.height) * 0.5;
            }
            object.rect = rect;
        }
    }
}

/// Resize along the object's own axes. The opposite corner remains fixed on the
/// slide, including for rotated objects; Shift keeps the existing aspect ratio.
pub(crate) fn resize_corner(
    rect: Rect,
    rotation: f32,
    corner: usize,
    delta: Vec2,
    locked: bool,
) -> Rect {
    if delta == Vec2::ZERO {
        return rect;
    }
    let (x_sign, y_sign) = [
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (0., -1.),
        (1., 0.),
        (0., 1.),
        (-1., 0.),
    ][corner];
    let radians = rotation.to_radians();
    let local_delta = rotate(delta, -radians);
    let requested_width = rect.width + x_sign * local_delta.x;
    let requested_height = rect.height + y_sign * local_delta.y;
    // An edge handle moves one axis only. A native line can have zero
    // thickness, so applying the interactive minimum to both would distort it.
    let mut width = if x_sign == 0. {
        rect.width
    } else {
        requested_width.clamp(1.0, 32768.0)
    };
    let mut height = if y_sign == 0. {
        rect.height
    } else {
        requested_height.clamp(1.0, 32768.0)
    };
    if locked && rect.width > 0.0 && rect.height > 0.0 {
        let width_anchor = y_sign == 0.
            || x_sign != 0.
                && (f64::from(local_delta.x) / f64::from(rect.width)).abs()
                    >= (f64::from(local_delta.y) / f64::from(rect.height)).abs();
        let requested = if width_anchor {
            requested_width
        } else {
            requested_height
        };
        (width, height) = proportional_size(rect, requested, width_anchor);
    }
    let anchor = egui::pos2(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
        - rotate(
            Vec2::new(x_sign * rect.width * 0.5, y_sign * rect.height * 0.5),
            radians,
        );
    let center = anchor
        + rotate(
            Vec2::new(x_sign * width / 2.0, y_sign * height / 2.0),
            radians,
        );
    Rect {
        x: center.x - width / 2.0,
        y: center.y - height / 2.0,
        width,
        height,
    }
}

#[derive(Clone, Copy)]
enum Alignment {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

fn align(rect: &mut Rect, alignment: Alignment, slide_width: f32, slide_height: f32) {
    match alignment {
        Alignment::Left => rect.x = 0.0,
        Alignment::Center => rect.x = (slide_width - rect.width) / 2.0,
        Alignment::Right => rect.x = slide_width - rect.width,
        Alignment::Top => rect.y = 0.0,
        Alignment::Middle => rect.y = (slide_height - rect.height) / 2.0,
        Alignment::Bottom => rect.y = slide_height - rect.height,
    }
}

fn alignment_button(
    ui: &mut egui::Ui,
    width: f32,
    alignment: Alignment,
    label: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 25.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 3.0, Color32::from_white_alpha(24));
    }
    let center = rect.center();
    let stroke = Stroke::new(1.3, Color32::from_gray(205));
    let vertical = matches!(
        alignment,
        Alignment::Top | Alignment::Middle | Alignment::Bottom
    );
    let offset = match alignment {
        Alignment::Left | Alignment::Top => -7.0,
        Alignment::Center | Alignment::Middle => 0.0,
        Alignment::Right | Alignment::Bottom => 7.0,
    };
    let line = if vertical {
        [
            center + Vec2::new(-9.0, offset),
            center + Vec2::new(9.0, offset),
        ]
    } else {
        [
            center + Vec2::new(offset, -9.0),
            center + Vec2::new(offset, 9.0),
        ]
    };
    ui.painter().line_segment(line, stroke);
    for (cross, length) in [(-4.0, 8.0), (4.0, 12.0)] {
        let start = match alignment {
            Alignment::Left | Alignment::Top => offset + 2.0,
            Alignment::Center | Alignment::Middle => -length / 2.0,
            Alignment::Right | Alignment::Bottom => offset - length - 2.0,
        };
        let object = if vertical {
            egui::Rect::from_min_size(
                center + Vec2::new(cross - 1.5, start),
                Vec2::new(3.0, length),
            )
        } else {
            egui::Rect::from_min_size(
                center + Vec2::new(start, cross - 1.5),
                Vec2::new(length, 3.0),
            )
        };
        ui.painter().rect_filled(object, 0.0, stroke.color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_text(label)
}

pub(crate) fn geometry(
    ui: &mut egui::Ui,
    object: &mut SlideObject,
    slide_width: f32,
    slide_height: f32,
    russian: bool,
) -> bool {
    geometry_with_rotation(ui, object, slide_width, slide_height, russian, true)
}

pub(crate) fn geometry_with_rotation(
    ui: &mut egui::Ui,
    object: &mut SlideObject,
    slide_width: f32,
    slide_height: f32,
    russian: bool,
    rotation_enabled: bool,
) -> bool {
    let tr = |en, ru| if russian { ru } else { en };
    let before = object.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let width = ((ui.available_width() - 5. * ui.spacing().item_spacing.x) / 6.).floor();
        for (alignment, en, ru) in [
            (
                Alignment::Left,
                "Align left to slide",
                "По левому краю слайда",
            ),
            (
                Alignment::Center,
                "Center horizontally on slide",
                "По горизонтальному центру слайда",
            ),
            (
                Alignment::Right,
                "Align right to slide",
                "По правому краю слайда",
            ),
            (
                Alignment::Top,
                "Align top to slide",
                "По верхнему краю слайда",
            ),
            (
                Alignment::Middle,
                "Center vertically on slide",
                "По вертикальному центру слайда",
            ),
            (
                Alignment::Bottom,
                "Align bottom to slide",
                "По нижнему краю слайда",
            ),
        ] {
            if alignment_button(ui, width, alignment, tr(en, ru)).clicked() {
                align(&mut object.rect, alignment, slide_width, slide_height);
            }
        }
    });
    ui.separator();
    let mut locked = object.appearance.aspect_locked;
    let previous = object.rect;
    egui::Grid::new("object_geometry")
        .num_columns(3)
        .spacing([7.0, 8.0])
        .show(ui, |ui| {
            ui.label(tr("Position", "Позиция"));
            coordinate(ui, &mut object.rect.x, "X", false);
            coordinate(ui, &mut object.rect.y, "Y", false);
            ui.end_row();
            ui.label(tr("Size", "Размер"));
            let width_changed = coordinate(ui, &mut object.rect.width, tr("Width", "Ширина"), true);
            let height_changed =
                coordinate(ui, &mut object.rect.height, tr("Height", "Высота"), true);
            resize_locked(
                &mut object.rect,
                previous,
                locked,
                width_changed,
                height_changed,
            );
            ui.end_row();
            ui.label(tr("Rotation", "Поворот"));
            if rotation_enabled {
                ui.add_sized(
                    [70.0, 24.0],
                    egui::DragValue::new(&mut object.rotation)
                        .range(-360.0..=360.0)
                        .clamp_existing_to_range(false)
                        .speed(0.5)
                        .suffix("°"),
                );
            } else {
                ui.add_enabled(false, egui::Button::new("0°").min_size(Vec2::new(70., 24.)))
                    .on_disabled_hover_text(tr(
                        "Previews cannot be rotated",
                        "Предпросмотр не поддерживает поворот",
                    ));
            }
            ui.toggle_value(&mut locked, tr("W:H", "Ш:В"))
                .on_hover_text(tr(
                    "Keep width and height proportional",
                    "Сохранять соотношение ширины и высоты",
                ));
            ui.end_row();
        });
    object.appearance.aspect_locked = locked;
    *object != before
}

fn coordinate(ui: &mut egui::Ui, value: &mut f32, label: &str, positive: bool) -> bool {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let response = ui.add_sized(
            [70.0, 24.0],
            egui::DragValue::new(value)
                .range(if positive {
                    0.0..=32768.0
                } else {
                    -32768.0..=32768.0
                })
                .clamp_existing_to_range(false)
                .speed(1.0)
                .max_decimals(1),
        );
        ui.small(label);
        response.changed()
    })
    .inner
}

fn resize_locked(
    rect: &mut Rect,
    previous: Rect,
    locked: bool,
    width_changed: bool,
    height_changed: bool,
) {
    if !locked || previous.width <= 0.0 || previous.height <= 0.0 {
        return;
    }
    // If both controls change during one frame the width is the deterministic anchor.
    if width_changed {
        (rect.width, rect.height) = proportional_size(previous, rect.width, true);
    } else if height_changed {
        (rect.width, rect.height) = proportional_size(previous, rect.height, false);
    }
}

/// Bound the scale, rather than the ratio or the small side. A one-pixel minimum
/// on both sides cannot represent valid thin native objects and can invert clamp
/// bounds. f64 also avoids overflow when dividing two positive subpixel f32 sides.
fn proportional_size(previous: Rect, requested: f32, width_anchor: bool) -> (f32, f32) {
    let width = f64::from(previous.width);
    let height = f64::from(previous.height);
    let largest = width.max(height);
    let smallest_positive_side = f64::from(f32::from_bits(1));
    let minimum_scale = (1.0 / largest)
        .min(1.0)
        .max(smallest_positive_side / width.min(height));
    let maximum_scale = 32768.0 / largest;
    let anchor = if width_anchor { width } else { height };
    let scale = (f64::from(requested) / anchor).clamp(minimum_scale, maximum_scale);
    (
        (width * scale).clamp(0.0, 32768.0) as f32,
        (height * scale).clamp(0.0, 32768.0) as f32,
    )
}

// egui converts through premultiplied RGBA even when the picker is closed.
// A transparent native color may still contain RGB needed when enabled again.
fn swatch(ui: &mut egui::Ui, color: &mut Color) {
    let mut draft = *color;
    if ui
        .color_edit_button_srgba_unmultiplied(&mut draft)
        .changed()
    {
        *color = draft;
    }
}

fn outline(ui: &mut egui::Ui, label: &str, width: &mut f32, color: &mut Color, max: f32) {
    let key = ui.id().with("outline-width");
    ui.horizontal(|ui| {
        let mut enabled = *width > 0.;
        if ui.checkbox(&mut enabled, label).changed() {
            if enabled {
                *width = ui.data(|data| data.get_temp(key)).unwrap_or(2.);
                if color[3] == 0 {
                    color[3] = 255;
                }
            } else {
                ui.data_mut(|data| data.insert_temp(key, *width));
                *width = 0.;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                swatch(ui, color);
                ui.add(
                    egui::DragValue::new(width)
                        .range(0.0..=max)
                        .clamp_existing_to_range(false)
                        .speed(0.25)
                        .max_decimals(2)
                        .suffix(" px"),
                );
            });
        });
    });
}

pub(super) fn opacity_control(ui: &mut egui::Ui, opacity: &mut f32, label: &str) {
    ui.horizontal(|ui| {
        if !label.is_empty() {
            ui.label(label);
        }
        // Leave room for the numeric value, including a three-digit percent.
        ui.spacing_mut().slider_width = (ui.available_width() - 66.).max(36.);
        let mut percent = *opacity * 100.;
        if ui
            .add(
                egui::Slider::new(&mut percent, 0.0..=100.)
                    .clamping(egui::SliderClamping::Edits)
                    .suffix("%")
                    .max_decimals(1),
            )
            .changed()
        {
            *opacity = percent / 100.;
        }
    });
}

fn image_properties(ui: &mut egui::Ui, path: &str, opacity: &mut f32, label: &str) {
    ui.add(egui::Label::new(path).truncate())
        .on_hover_text(path);
    ui.label(label);
    opacity_control(ui, opacity, "");
}

pub(crate) fn appearance(ui: &mut egui::Ui, object: &mut SlideObject, russian: bool) -> bool {
    let tr = |en, ru| if russian { ru } else { en };
    let before = object.clone();
    ui.push_id(("object-appearance", &object.id), |ui| {
        // Keep the complete disabled fill in this editor session, including
        // the image path and opacity. None is the document's disabled state.
        let key = ui.id().with("background");
        let shape = matches!(object.content, ObjectContent::Shape { .. });
        if !shape
            || object.fill.is_some()
            || ui.data(|data| data.get_temp::<ObjectFill>(key).is_some())
        {
            ui.horizontal(|ui| {
                let mut enabled = object.fill.is_some();
                let label = if shape || matches!(object.content, ObjectContent::Image { .. }) {
                    tr("Background fill", "Фоновая заливка")
                } else {
                    tr("Fill", "Заливка")
                };
                if ui.checkbox(&mut enabled, label).changed() {
                    if let Some(fill) = object.fill.take() {
                        ui.data_mut(|data| data.insert_temp(key, fill));
                    } else {
                        object.fill = Some(ui.data(|data| data.get_temp(key)).unwrap_or(
                            ObjectFill::Solid {
                                color: [0, 0, 0, 255],
                            },
                        ));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match &mut object.fill {
                        Some(ObjectFill::Solid { color }) => swatch(ui, color),
                        None => {
                            let mut last = match ui.data(|data| data.get_temp(key)) {
                                Some(ObjectFill::Solid { color }) => color,
                                Some(ObjectFill::Image { .. }) => return,
                                None => [0, 0, 0, 255],
                            };
                            ui.add_enabled_ui(false, |ui| swatch(ui, &mut last));
                        }
                        _ => {}
                    }
                });
            });
            if let Some(ObjectFill::Image { path, opacity }) = &mut object.fill {
                image_properties(
                    ui,
                    path,
                    opacity,
                    tr("Fill opacity", "Непрозрачность заливки"),
                );
            }
            ui.separator();
        }
        match &mut object.content {
            ObjectContent::Shape {
                shape,
                fill,
                stroke,
                stroke_width,
            } => {
                let was_closed = shape.closed();
                super::shapes::parameters(ui, shape, russian);
                if was_closed && !shape.closed() && (*stroke_width == 0. || stroke[3] == 0) {
                    // Opening a filled path would otherwise make it disappear.
                    *stroke_width = (*stroke_width).max(2.);
                    *stroke = if fill[3] > 0 { *fill } else { [255; 4] };
                }
                if shape.closed() {
                    let alpha_key = ui.id().with("shape-alpha");
                    ui.horizontal(|ui| {
                        let mut enabled = fill[3] != 0;
                        if ui.checkbox(&mut enabled, tr("Fill", "Заливка")).changed() {
                            if enabled {
                                fill[3] = ui.data(|data| data.get_temp(alpha_key)).unwrap_or(255);
                            } else {
                                ui.data_mut(|data| data.insert_temp(alpha_key, fill[3]));
                                fill[3] = 0;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(enabled, |ui| swatch(ui, fill));
                        });
                    });
                    ui.separator();
                }
                outline(ui, tr("Stroke", "Контур"), stroke_width, stroke, 32768.);
            }
            ObjectContent::Image { path, opacity } => {
                image_properties(
                    ui,
                    path,
                    opacity,
                    tr("Image opacity", "Непрозрачность изображения"),
                );
            }
            ObjectContent::Text { text } => {
                let fx = &mut text.effects;
                outline(
                    ui,
                    tr("Text outline", "Контур текста"),
                    &mut fx.outline_width,
                    &mut fx.outline_color,
                    96.,
                );
                ui.separator();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut fx.shadow, tr("Text shadow", "Тень текста"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(fx.shadow, |ui| swatch(ui, &mut fx.shadow_color));
                    });
                });
            }
        }
    });
    *object != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::ShapeKind;

    fn frame(
        ctx: &egui::Context,
        width: f32,
        events: Vec<egui::Event>,
        mut draw: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 900.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let right = ui.available_rect_before_wrap().right();
                draw(ui);
                assert!(
                    ui.min_rect().right() <= right + 1.,
                    "inspector overflow {:?} > {right}",
                    ui.min_rect()
                );
            },
        );
        output.textures_delta.clear();
        output
    }

    fn caption(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"))
    }

    fn toggle(ctx: &egui::Context, object: &mut SlideObject, label: &str) {
        let mut draw = |ui: &mut egui::Ui| {
            appearance(ui, object, true);
        };
        let pos = caption(&frame(ctx, 229., vec![], &mut draw), label);
        for pressed in [true, false] {
            frame(
                ctx,
                229.,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                &mut draw,
            );
        }
    }

    #[test]
    fn desktop_tabs_follow_selection_without_editing_the_slide() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::App::open(&ctx, dir.path().to_owned(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        app.workspace.language = "ru".into();
        let p = &mut app.workspace.presentations[app.selected_presentation];
        p.category.clear();
        let slide = &mut p.slides[app.selected_slide];
        *slide = presenter_core::Slide::text("Slide", "Test", "");
        let mut shape = slide.objects[0].clone();
        shape.renew_id();
        shape.appearance.opacity = 0.35625;
        shape.content = ObjectContent::Shape {
            shape: ShapeKind::Rectangle,
            fill: [99, 42, 24, 0],
            stroke: [255; 4],
            stroke_width: 0.,
        };
        slide.objects.push(shape);
        let original = slide.clone();
        for width in [282., 246.] {
            for selected in [None, Some(0), Some(1), None] {
                app.selected_object = selected;
                let output = frame(&ctx, width, vec![], |ui| app.desktop_inspector(ui));
                let tabs = if selected.is_some() {
                    ["Фигура", "Текст", "Построение"]
                } else {
                    ["Презентация", "Слайд", "Построение"]
                };
                for (n, label) in tabs.into_iter().enumerate() {
                    let pos = caption(&output, label);
                    assert!(
                        (pos.x - (n as f32 + 0.5) * width / 3.).abs() <= 2.,
                        "{label} at {pos:?}"
                    );
                }
                assert_eq!(app.slide(), Some(&original));
            }
        }
        assert!(app.undo.is_empty());
    }

    #[test]
    fn shape_switches_restore_original_alpha_and_stroke() {
        let ctx = egui::Context::default();
        let mut object = presenter_core::Slide::text("Slide", "Test", "")
            .objects
            .remove(0);
        object.content = ObjectContent::Shape {
            shape: ShapeKind::Ellipse,
            fill: [129, 25, 77, 143],
            stroke: [25, 17, 91, 255],
            stroke_width: 3.75,
        };
        let original = object.clone();
        toggle(&ctx, &mut object, "Заливка");
        toggle(&ctx, &mut object, "Контур");
        assert!(matches!(
            object.content,
            ObjectContent::Shape {
                fill: [129, 25, 77, 0],
                stroke_width: 0.,
                ..
            }
        ));
        toggle(&ctx, &mut object, "Заливка");
        toggle(&ctx, &mut object, "Контур");
        assert_eq!(object, original);
    }

    #[test]
    fn image_fill_toggle_remembers_the_right_object_and_text_effects_are_editable() {
        let ctx = egui::Context::default();
        let mut a = presenter_core::Slide::text("Slide", "Test", "")
            .objects
            .remove(0);
        let mut b = a.clone();
        b.renew_id();
        a.fill = Some(ObjectFill::Image {
            path: "a/long/path/that/should/be/truncated/in/the/inspector/image.png".into(),
            opacity: 0.3725,
        });
        b.fill = Some(ObjectFill::Solid {
            color: [12, 27, 91, 0],
        });
        let original = (a.clone(), b.clone());
        for object in [&mut a, &mut b] {
            toggle(&ctx, object, "Заливка");
            assert!(object.fill.is_none());
        }
        toggle(&ctx, &mut a, "Заливка");
        toggle(&ctx, &mut b, "Заливка");
        assert_eq!((&a, &b), (&original.0, &original.1));
        toggle(&ctx, &mut a, "Контур текста");
        toggle(&ctx, &mut a, "Тень текста");
        assert!(
            matches!(&a.content, ObjectContent::Text { text } if text.effects.outline_width > 0. && text.effects.shadow)
        );
    }

    #[test]
    fn side_handles_preserve_thin_lines_on_the_other_axis() {
        for thin in [0., 0.125] {
            for side in 4..8 {
                let vertical = side % 2 == 0;
                let r = Rect {
                    x: 10.,
                    y: 20.,
                    width: if vertical { thin } else { 100. },
                    height: if vertical { 100. } else { thin },
                };
                let result = resize_corner(r, 33., side, Vec2::new(5., 8.), false);
                assert_eq!(
                    if vertical {
                        result.width
                    } else {
                        result.height
                    },
                    thin
                );
                let opposite = (side - 4 + 2) % 4;
                let anchor = |rect| {
                    let points = rotated_corners(rect, 33.);
                    points[opposite].lerp(points[(opposite + 1) % 4], 0.5)
                };
                assert!((anchor(r) - anchor(result)).length() < 0.001);
            }
        }
    }

    #[test]
    fn align_to_slide_uses_document_coordinates_and_keeps_size() {
        let original = Rect {
            x: 42.0,
            y: 73.0,
            width: 800.0,
            height: 260.0,
        };
        for (action, expected_x, expected_y) in [
            (Alignment::Left, 0.0, 73.0),
            (Alignment::Center, 560.0, 73.0),
            (Alignment::Right, 1120.0, 73.0),
            (Alignment::Top, 42.0, 0.0),
            (Alignment::Middle, 42.0, 410.0),
            (Alignment::Bottom, 42.0, 820.0),
        ] {
            let mut rect = original;
            align(&mut rect, action, 1920.0, 1080.0);
            assert_eq!(
                (rect.x, rect.y, rect.width, rect.height),
                (expected_x, expected_y, 800.0, 260.0)
            );
        }
    }

    #[test]
    fn handle_modifiers_scale_around_center_or_rotate_without_changing_bounds() {
        let mut o = presenter_core::Slide::text("", "", "").objects.remove(0);
        o.rect = Rect {
            x: 20.,
            y: 30.,
            width: 100.,
            height: 100.,
        };
        let copy = if cfg!(target_os = "macos") {
            egui::Modifiers::ALT
        } else {
            egui::Modifiers::CTRL
        };
        let turn = if cfg!(target_os = "macos") {
            egui::Modifiers {
                mac_cmd: true,
                ..Default::default()
            }
        } else {
            egui::Modifiers::ALT
        };
        let size = HandleDrag::new(&o, 2, copy, true);
        size.apply(&mut o, Vec2::new(15., 25.), false);
        assert_eq!(
            o.rect,
            Rect {
                x: 5.,
                y: 5.,
                width: 130.,
                height: 150.
            }
        );
        size.apply(&mut o, Vec2::new(5., 5.), true);
        assert_eq!(
            o.rect,
            Rect {
                x: 15.,
                y: 25.,
                width: 110.,
                height: 110.
            }
        );
        let before = o.rect;
        let rotate = HandleDrag::new(&o, 5, turn, true);
        rotate.apply(&mut o, Vec2::new(-55., 55.), true);
        assert_eq!(o.rect, before);
        assert_eq!(o.rotation, 90.);
        let guarded = HandleDrag::new(&o, 2, turn, false);
        guarded.apply(&mut o, Vec2::new(-22., 33.), false);
        assert_eq!(o.rotation, 90.);
        assert_ne!(o.rect, before);
    }
    #[test]
    fn rotated_corner_resize_preserves_opposite_anchor_and_shift_ratio() {
        let original = Rect {
            x: 200.0,
            y: 300.0,
            width: 800.0,
            height: 400.0,
        };
        for rotation in [0.0, 31.0, 90.0, -127.0] {
            for corner in 0..4 {
                let anchor = rotated_corners(original, rotation)[(corner + 2) % 4];
                let resized =
                    resize_corner(original, rotation, corner, Vec2::new(75.0, -42.0), false);
                let after = rotated_corners(resized, rotation)[(corner + 2) % 4];
                assert!(
                    (after - anchor).length() < 0.001,
                    "The opposite corner moved at {rotation}°"
                );
                let locked =
                    resize_corner(original, rotation, corner, Vec2::new(75.0, -42.0), true);
                assert!((locked.width / locked.height - 2.0).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn aspect_lock_maintains_ratio_for_either_dimension_and_boundaries() {
        let original = Rect {
            x: 12.0,
            y: 34.0,
            width: 800.0,
            height: 400.0,
        };
        let mut rect = Rect {
            width: 1000.0,
            ..original
        };
        resize_locked(&mut rect, original, true, true, false);
        assert_eq!((rect.width, rect.height), (1000.0, 500.0));
        rect.height = 32000.0;
        resize_locked(&mut rect, original, true, false, true);
        assert_eq!((rect.width, rect.height), (32768.0, 16384.0));
        assert_eq!((rect.x, rect.y), (12.0, 34.0));
        rect.width = 700.0;
        resize_locked(&mut rect, original, false, true, false);
        assert_eq!(rect.height, 16384.0);
    }

    #[test]
    fn extreme_native_aspects_resize_safely_without_distorting_the_ratio() {
        for (width, height) in [
            (0.000_001, 1000.0),
            (1000.0, 0.000_001),
            (0.0, 1000.0),
            (1000.0, 0.0),
            (0.0, 0.0),
            (1.0e-20, 1.0e-20),
            (f32::from_bits(1), 32768.0),
            (32768.0, f32::from_bits(1)),
        ] {
            let original = Rect {
                x: 200.0,
                y: 300.0,
                width,
                height,
            };
            let check = |resized: Rect| {
                for value in [resized.x, resized.y, resized.width, resized.height] {
                    assert!(value.is_finite(), "Invalid resized geometry: {resized:?}");
                }
                assert!((0.0..=32768.0).contains(&resized.width));
                assert!((0.0..=32768.0).contains(&resized.height));
                if width > 0.0 && height > 0.0 {
                    let before = f64::from(width) / f64::from(height);
                    let after = f64::from(resized.width) / f64::from(resized.height);
                    assert!(
                        (after / before - 1.0).abs() < 0.000_01,
                        "Aspect changed from {width}/{height} to {resized:?}"
                    );
                }
            };
            // Both local-axis branches, including a request beyond the largest size.
            for corner in 0..4 {
                for delta in [
                    Vec2::new(100.0, 0.0),
                    Vec2::new(0.0, 100.0),
                    Vec2::new(-40000.0, 0.0),
                    Vec2::new(0.0, -40000.0),
                ] {
                    check(resize_corner(original, 0.0, corner, delta, true));
                }
            }
            for width_anchor in [true, false] {
                let mut edited = original;
                if width_anchor {
                    edited.width = 100.0;
                } else {
                    edited.height = 100.0;
                }
                resize_locked(&mut edited, original, true, width_anchor, !width_anchor);
                check(edited);
            }
        }
    }

    #[test]
    fn no_resize_preserves_zero_and_subpixel_native_geometry_exactly() {
        for (width, height) in [
            (0.0, 0.0),
            (0.0, 1000.0),
            (1.0e-20, 1.0e-20),
            (0.000_001, 1000.0),
            (1000.0, 0.000_001),
        ] {
            let original = Rect {
                x: -85000.0,
                y: 98000.0,
                width,
                height,
            };
            let mut untouched = original;
            resize_locked(&mut untouched, original, true, false, false);
            assert_eq!(untouched, original);
            for corner in 0..4 {
                assert_eq!(
                    resize_corner(original, 31.0, corner, Vec2::ZERO, true),
                    original
                );
            }
        }
    }

    #[test]
    fn geometry_controls_fit_the_minimum_inspector_width_in_both_languages() {
        for russian in [false, true] {
            let context = egui::Context::default();
            let mut object = presenter_core::Slide::text("Slide", "Text", "")
                .objects
                .remove(0);
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(250.0, 650.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let right = ui.available_rect_before_wrap().right();
                    geometry(ui, &mut object, 1920.0, 1080.0, russian);
                    assert!(
                        ui.min_rect().right() <= right + 1.0,
                        "Inspector geometry extends beyond its minimum width: {:?} > {right}",
                        ui.min_rect()
                    );
                },
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn opening_shape_inspector_preserves_valid_imported_values_outside_editing_ranges() {
        let context = egui::Context::default();
        let mut object = presenter_core::Slide::text("Slide", "Text", "")
            .objects
            .remove(0);
        object.rect = Rect {
            x: -85000.0,
            y: 98000.0,
            width: 0.25,
            height: 0.0,
        };
        object.rotation = 721.5;
        object.content = ObjectContent::Shape {
            shape: presenter_core::ShapeKind::Line,
            fill: [255; 4],
            stroke: [255; 4],
            stroke_width: 450.0,
        };
        let before = object.clone();
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            assert!(!geometry(ui, &mut object, 1920.0, 1080.0, false));
            assert!(!appearance(ui, &mut object, false));
        });
        output.textures_delta.clear();
        assert_eq!(
            object, before,
            "Looking at an imported object must not silently change its data"
        );
    }
}
