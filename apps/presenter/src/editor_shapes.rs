//! Shared vector tools for slides, themes and stage layouts. Until completion
//! a path is transient: it has no document ID, undo entry or show side effects.
use super::*;
use egui::{Align2, Context, FontId, Key, PointerButton, Pos2, Ui, vec2};

pub(crate) fn name(shape: &ShapeKind, ru: bool) -> &'static str {
    use ShapeKind::*;
    let (english, russian) = match shape {
        Rectangle => ("Rectangle", "Прямоугольник"),
        RoundedRectangle { .. } => ("Rounded rectangle", "Скруглённый прямоугольник"),
        Ellipse => ("Ellipse", "Эллипс"),
        Line => ("Line", "Линия"),
        Triangle => ("Triangle", "Треугольник"),
        RightTriangle => ("Right triangle", "Прямоугольный треугольник"),
        Diamond => ("Diamond", "Ромб"),
        Polygon { .. } => ("Polygon", "Многоугольник"),
        Star { .. } => ("Star", "Звезда"),
        Arrow => ("Arrow", "Стрелка"),
        DoubleArrow => ("Double arrow", "Двойная стрелка"),
        Custom { .. } => ("Custom shape", "Произвольная фигура"),
    };
    if ru { russian } else { english }
}

pub(crate) enum Insert {
    Shape(ShapeKind),
    Draw,
}

pub(crate) fn picker(ui: &mut Ui, ru: bool) -> Option<Insert> {
    use ShapeKind::*;
    let variants = [
        Rectangle,
        RoundedRectangle { radius: 15 },
        Ellipse,
        Triangle,
        RightTriangle,
        Diamond,
        Polygon { sides: 6 },
        Star {
            points: 5,
            depth: 42,
        },
        DoubleArrow,
        Arrow,
        Line,
    ];
    ui.set_width(if ru { 237. } else { 180. });
    let mut selected = None;
    ui.spacing_mut().item_spacing.y = 0.;
    for shape in variants {
        let (rect, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::click());
        let label = name(&shape, ru);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        if hit.hovered() || hit.has_focus() {
            ui.painter()
                .rect_filled(rect, 0., Color32::from_rgb(76, 105, 134));
        }
        let origin = rect.left_center() + vec2(8., -6.);
        let points = shape
            .path(14., 12.)
            .into_iter()
            .map(|[x, y]| origin + vec2(x, y))
            .collect();
        let stroke = Stroke::new(1.25, Color32::WHITE);
        ui.painter().add(if shape.closed() {
            egui::Shape::closed_line(points, stroke)
        } else {
            egui::Shape::line(points, stroke)
        });
        ui.painter().text(
            rect.left_center() + vec2(32., 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.),
            Color32::WHITE,
        );
        if hit.clicked() {
            selected = Some(Insert::Shape(shape));
        }
    }
    ui.separator();
    if ui
        .add_sized(
            [ui.available_width(), 22.],
            egui::Button::new(if ru {
                "Произвольная фигура…"
            } else {
                "Custom shape…"
            }),
        )
        .clicked()
    {
        selected = Some(Insert::Draw);
    }
    if selected.is_some() {
        ui.close();
    }
    selected
}

pub(crate) fn parameters(ui: &mut Ui, shape: &mut ShapeKind, ru: bool) {
    let tr = |a, b| if ru { b } else { a };
    let field = |ui: &mut Ui,
                 label: &str,
                 value: &mut u8,
                 range: std::ops::RangeInclusive<u8>,
                 percentage: bool| {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_sized(
                    [64., 21.],
                    egui::DragValue::new(value)
                        .range(range)
                        .speed(0.25)
                        .suffix(if percentage { " %" } else { "" }),
                );
            });
        });
    };
    match shape {
        ShapeKind::RoundedRectangle { radius } => {
            field(ui, tr("Corner radius", "Скругление"), radius, 0..=50, true)
        }
        ShapeKind::Polygon { sides } => {
            field(ui, tr("Sides", "Число сторон"), sides, 3..=64, false)
        }
        ShapeKind::Star { points, depth } => {
            field(ui, tr("Points", "Число лучей"), points, 3..=64, false);
            field(
                ui,
                tr("Inner radius", "Внутренний радиус"),
                depth,
                1..=99,
                true,
            );
        }
        ShapeKind::Custom { points, closed } => {
            ui.add_enabled_ui(points.len() > 2 && points.first() != points.last(), |ui| {
                ui.checkbox(closed, tr("Close path", "Замкнуть контур"));
            });
        }
        _ => return,
    }
    ui.separator();
}

#[derive(Clone)]
struct Drawing {
    slide: String,
    stage: bool,
    points: Vec<Pos2>,
    freehand: bool,
}
fn key() -> egui::Id {
    egui::Id::new("custom-shape-pen")
}

pub(crate) fn active(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<Drawing>(key()).is_some())
}
pub(crate) fn cancel(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Drawing>(key()));
}
pub(crate) fn start(ctx: &Context, slide: &Slide, stage: bool) {
    if active(ctx) {
        cancel(ctx);
        return;
    }
    ctx.memory_mut(|m| m.stop_text_input());
    ctx.data_mut(|data| {
        data.insert_temp(
            key(),
            Drawing {
                slide: slide.id.clone(),
                stage,
                points: Vec::new(),
                freehand: false,
            },
        )
    });
    ctx.request_repaint();
}

fn object(points: &[Pos2], closed: bool, ru: bool) -> Option<SlideObject> {
    if points.len() < 2 || points.len() > MAX_PATH_VERTICES {
        return None;
    }
    let mut bounds = egui::Rect::from_points(points);
    if !bounds.is_finite() || bounds.size().max_elem() < 0.5 {
        return None;
    }
    // A vertical or horizontal line still has a selectable box.
    bounds = egui::Rect::from_center_size(bounds.center(), bounds.size().max(Vec2::splat(1.)));
    let mut vertices: Vec<_> = points
        .iter()
        .map(|p| {
            let v = (*p - bounds.min) / bounds.size();
            [max_scale(v.x), max_scale(v.y)]
        })
        .collect();
    vertices.dedup();
    if closed && vertices.first() == vertices.last() {
        vertices.pop();
    }
    let closed = closed && vertices.len() >= 3;
    let shape = ShapeKind::Custom {
        points: vertices,
        closed,
    };
    shape.validate().ok()?;
    Some(SlideObject {
        id: new_id(),
        name: name(&shape, ru).into(),
        visible: true,
        rotation: 0.,
        builds: Default::default(),
        appearance: Default::default(),
        fill: None,
        rect: presenter_core::Rect {
            x: bounds.left(),
            y: bounds.top(),
            width: bounds.width(),
            height: bounds.height(),
        },
        content: ObjectContent::Shape {
            shape,
            fill: [30, 144, 255, 255],
            stroke: [255; 4],
            stroke_width: if closed { 0. } else { 4. },
        },
    })
}

fn max_scale(v: f32) -> u16 {
    (v.clamp(0., 1.) * f32::from(VERTEX_SCALE)).round() as u16
}

pub(crate) enum Pen {
    Inactive,
    Drawing,
    Finished(Box<SlideObject>),
}

/// Draw a click-to-click polyline or a continuous freehand stroke. The
/// temporary vertices stay in slide space if the editor viewport changes.
pub(crate) fn canvas(
    ui: &Ui,
    slide: &Slide,
    canvas: egui::Rect,
    response: &egui::Response,
    stage: bool,
    ru: bool,
) -> Pen {
    let ctx = ui.ctx();
    let Some(mut drawing) = ctx.data(|d| d.get_temp::<Drawing>(key())) else {
        return Pen::Inactive;
    };
    if drawing.stage != stage || drawing.slide != slide.id {
        cancel(ctx);
        return Pen::Inactive;
    }
    let scale = canvas.width() / slide.width;
    if !scale.is_finite() || scale <= 0. {
        return Pen::Drawing;
    }
    let (escape, enter, back, shift, primary, focus) = ui.input(|i| {
        (
            i.key_pressed(Key::Escape),
            i.key_pressed(Key::Enter),
            i.key_pressed(Key::Backspace)
                || i.key_pressed(Key::Delete)
                || (i.modifiers.command && i.key_pressed(Key::Z)),
            i.modifiers.shift,
            i.pointer.primary_down(),
            i.focused,
        )
    });
    if escape || response.secondary_clicked() || !focus {
        cancel(ctx);
        ctx.request_repaint();
        return Pen::Drawing;
    }
    if back {
        drawing.points.pop();
    }
    let screen = |p: Pos2| canvas.min + p.to_vec2() * scale;
    let point = |p: Pos2| ((canvas.clamp(p) - canvas.min) / scale).to_pos2();
    let pointer = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos());
    let mut finish = enter;
    let mut close = false;
    if response.hovered() && pointer.is_some_and(|p| canvas.contains(p)) {
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    let dragging = response.dragged_by(PointerButton::Primary);
    if drawing.points.is_empty()
        && dragging
        && let Some(origin) = ui
            .input(|i| i.pointer.press_origin())
            .filter(|&pos| canvas.contains(pos))
    {
        drawing.points.push(point(origin));
        drawing.freehand = true;
    }
    let points = &mut drawing.points;
    let mut candidate = None;
    if let Some(pos) = pointer.filter(|&pos| canvas.contains(pos) || drawing.freehand) {
        let mut v = point(pos);
        if shift
            && !drawing.freehand
            && let Some(last) = points.last()
        {
            let vec = v - *last;
            let step = std::f32::consts::FRAC_PI_4;
            let angle = (vec.angle() / step).round() * step;
            v = point(screen(*last + Vec2::angled(angle) * vec.length()));
        }
        let near_origin = points.len() >= 3 && screen(points[0]).distance(pos) < 7.;
        candidate = Some(if near_origin { points[0] } else { v });
        if response.clicked() || (drawing.freehand && (dragging || response.drag_stopped())) {
            close = near_origin && (!drawing.freehand || response.drag_stopped());
            let tolerance = if drawing.freehand { 2.0 } else { 1.5 };
            if !close
                && points.len() < MAX_PATH_VERTICES
                && points
                    .last()
                    .is_none_or(|&p| screen(p).distance(screen(v)) >= tolerance)
            {
                points.push(v);
            }
            finish |= close || response.double_clicked() || points.len() == MAX_PATH_VERTICES;
        }
    }
    finish |= drawing.freehand && !primary;
    if finish {
        let result = object(points, close, ru);
        cancel(ctx);
        ctx.request_repaint();
        return result.map_or(Pen::Drawing, |object| Pen::Finished(Box::new(object)));
    }
    let painter = ui
        .painter()
        .with_clip_rect(canvas.intersect(ui.clip_rect()));
    let blue = Color32::from_rgb(54, 159, 255);
    let mut line: Vec<_> = points.iter().copied().map(screen).collect();
    if let Some(p) = candidate {
        line.push(screen(p));
    }
    if line.len() > 1 {
        painter.add(egui::Shape::line(line, Stroke::new(2., blue)));
    }
    if !drawing.freehand {
        for (i, p) in points.iter().enumerate() {
            let center = screen(*p);
            painter.circle_filled(center, if i == 0 { 4. } else { 3. }, Color32::WHITE);
            painter.circle_stroke(center, if i == 0 { 4. } else { 3. }, Stroke::new(1.4, blue));
        }
    }
    if points.is_empty() {
        let caption = if ru {
            "Щелчок — вершина   ·   Потяните, чтобы рисовать   ·   Enter — завершить   ·   Esc — отменить"
        } else {
            "Click to add a point   ·   Drag to draw   ·   Enter to finish   ·   Esc to cancel"
        };
        let p = canvas.center_bottom() - vec2(0., 19.);
        let galley =
            painter.layout_no_wrap(caption.into(), FontId::proportional(11.), Color32::WHITE);
        if galley.size().x < canvas.width() - 16. {
            let area = egui::Rect::from_center_size(p, galley.size() + vec2(12., 6.));
            painter.rect_filled(area, 3., Color32::from_black_alpha(168));
            painter.galley(p - galley.size() * 0.5, galley, Color32::WHITE);
        }
    }
    ctx.data_mut(|d| d.insert_temp(key(), drawing));
    Pen::Drawing
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_are_relative_close_once_and_keep_single_axis_lines_selectable() {
        let p = |x, y| egui::pos2(x, y);
        let shape = object(
            &[p(10., 10.), p(110., 10.), p(60., 60.), p(10., 10.)],
            true,
            true,
        )
        .unwrap();
        let ObjectContent::Shape { shape: kind, .. } = shape.content else {
            panic!()
        };
        assert_eq!(
            kind,
            ShapeKind::Custom {
                points: vec![[0, 0], [10000, 0], [5000, 10000]],
                closed: true
            }
        );
        let vertical = object(&[p(9., 10.), p(9., 40.)], false, false).unwrap();
        assert_eq!(vertical.rect.width, 1.);
        assert_eq!(vertical.rect.height, 30.);
        assert!(object(&[p(3., 4.), p(3., 4.)], false, true).is_none());
    }
}
