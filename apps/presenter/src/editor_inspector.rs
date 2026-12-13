//! Independently drawn editor controls, following the supplied inspector's grouping.
use egui::{Color32, Sense, Stroke, Vec2};
use presenter_core::{ObjectContent, ObjectFill, Rect, SlideObject};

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

/// Resize along the object's own axes. The opposite corner remains fixed on the
/// slide, including for rotated objects; Shift keeps the existing aspect ratio.
pub(super) fn resize_corner(
    rect: Rect,
    rotation: f32,
    corner: usize,
    delta: Vec2,
    locked: bool,
) -> Rect {
    if delta == Vec2::ZERO {
        return rect;
    }
    let (x_sign, y_sign) = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][corner];
    let radians = rotation.to_radians();
    let local_delta = rotate(delta, -radians);
    let requested_width = rect.width + x_sign * local_delta.x;
    let requested_height = rect.height + y_sign * local_delta.y;
    let mut width = requested_width.clamp(1.0, 32768.0);
    let mut height = requested_height.clamp(1.0, 32768.0);
    if locked && rect.width > 0.0 && rect.height > 0.0 {
        let width_anchor = (f64::from(local_delta.x) / f64::from(rect.width)).abs()
            >= (f64::from(local_delta.y) / f64::from(rect.height)).abs();
        let requested = if width_anchor {
            requested_width
        } else {
            requested_height
        };
        (width, height) = proportional_size(rect, requested, width_anchor);
    }
    let anchor = rotated_corners(rect, rotation)[(corner + 2) % 4];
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

fn alignment_button(ui: &mut egui::Ui, alignment: Alignment, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(29.0, 25.0), Sense::click());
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
    let tr = |en, ru| if russian { ru } else { en };
    let before = object.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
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
            if alignment_button(ui, alignment, tr(en, ru)).clicked() {
                align(&mut object.rect, alignment, slide_width, slide_height);
            }
        }
    });
    ui.separator();
    let lock_id = ui.id().with((&object.id, "aspect-lock"));
    let mut locked = ui.data_mut(|data| data.get_temp::<bool>(lock_id).unwrap_or(false));
    let previous = object.rect;
    egui::Grid::new("object_geometry")
        .num_columns(3)
        .spacing([7.0, 8.0])
        .show(ui, |ui| {
            ui.label(tr("Position", "Положение"));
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
            ui.label(tr("Transform", "Поворот"));
            ui.add_sized(
                [70.0, 24.0],
                egui::DragValue::new(&mut object.rotation)
                    .range(-360.0..=360.0)
                    .clamp_existing_to_range(false)
                    .speed(0.5)
                    .suffix("°"),
            );
            ui.toggle_value(&mut locked, "W:H").on_hover_text(tr(
                "Keep width and height proportional",
                "Сохранять соотношение ширины и высоты",
            ));
            ui.end_row();
        });
    ui.data_mut(|data| data.insert_temp(lock_id, locked));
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

pub(crate) fn appearance(ui: &mut egui::Ui, object: &mut SlideObject, russian: bool) -> bool {
    let tr = |en, ru| if russian { ru } else { en };
    let before = object.clone();
    match &mut object.content {
        ObjectContent::Shape {
            fill,
            stroke,
            stroke_width,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.label(tr("Fill", "Заливка"));
                ui.color_edit_button_srgba_unmultiplied(fill);
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr("Stroke", "Обводка"));
                ui.color_edit_button_srgba_unmultiplied(stroke);
                ui.add(
                    egui::DragValue::new(stroke_width)
                        .range(0.0..=32768.0)
                        .suffix(" px"),
                );
            });
        }
        ObjectContent::Image { path, opacity } => {
            ui.label(tr("Image", "Изображение"));
            ui.add(egui::Label::new(path.as_str()).truncate())
                .on_hover_text(path.as_str());
            ui.add(egui::Slider::new(opacity, 0.0..=1.0).text(tr("Opacity", "Непрозрачность")));
        }
        ObjectContent::Text { .. } => {}
    }
    if !matches!(object.content, ObjectContent::Shape { .. }) || object.fill.is_some() {
        ui.separator();
        let mut enabled = object.fill.is_some();
        if ui
            .checkbox(&mut enabled, tr("Background fill", "Фоновая заливка"))
            .changed()
        {
            object.fill = enabled.then_some(ObjectFill::Solid {
                color: [0, 0, 0, 255],
            });
        }
        match &mut object.fill {
            Some(ObjectFill::Solid { color }) => {
                ui.color_edit_button_srgba_unmultiplied(color);
            }
            Some(ObjectFill::Image { path, opacity }) => {
                ui.add(egui::Label::new(path.as_str()).truncate())
                    .on_hover_text(path.as_str());
                ui.add(
                    egui::Slider::new(opacity, 0.0..=1.0)
                        .text(tr("Fill opacity", "Непрозрачность заливки")),
                );
            }
            None => {}
        }
    }
    *object != before
}

#[cfg(test)]
mod tests {
    use super::*;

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
