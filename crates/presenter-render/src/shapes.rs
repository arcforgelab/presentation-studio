//! Rasterise each editable outline in object space. Rotation, reflection and
//! per-frame opacity belong to the compositor, not the cached source image.
use image::{Pixel, Rgba, RgbaImage};
use presenter_core::{Color, ObjectContent, ShapeKind, SlideObject};
use std::{
    collections::{VecDeque, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    sync::Arc,
};
use swash::zeno::{Cap, Command, Fill, Join, Mask, PathBuilder, Stroke};

const MAX_SIDE: u32 = 8192;
const MAX_PIXELS: u32 = 8 * 1024 * 1024;
const CACHE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Cache {
    entries: VecDeque<(u64, Arc<RgbaImage>)>,
    bytes: usize,
}

impl Cache {
    pub fn image(&mut self, spec: &Raster<'_>) -> Arc<RgbaImage> {
        if let Some(index) = self.entries.iter().position(|entry| entry.0 == spec.key) {
            let item = self.entries.remove(index).unwrap();
            let image = item.1.clone();
            self.entries.push_back(item);
            return image;
        }
        let image = Arc::new(spec.render());
        let size = image.as_raw().len();
        while self.entries.len() >= 256 || self.bytes + size > CACHE_BYTES {
            let Some((_, old)) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= old.as_raw().len();
        }
        self.bytes += size;
        self.entries.push_back((spec.key, image.clone()));
        image
    }
}

pub(super) struct Raster<'a> {
    pub key: u64,
    shape: &'a ShapeKind,
    fill: Color,
    stroke: Color,
    stroke_width: f32,
    bounds: [f32; 2],
    pixels: [u32; 2],
}

fn dimensions(width: f32, height: f32, scale: f32, limit: u32) -> [u32; 2] {
    let side = limit.clamp(1, MAX_SIDE);
    let scale = scale
        .min(side as f32 / width.max(height))
        .min((MAX_PIXELS as f32 / (width * height)).sqrt());
    let dimension = |v: f32| (v * scale).ceil().clamp(1., side as f32) as u32;
    let w = dimension(width);
    // Account for rounding up both sides of a fractional raster.
    [w, dimension(height).min(MAX_PIXELS / w)]
}

impl<'a> Raster<'a> {
    pub fn new(object: &'a SlideObject, scale: f32, max_side: u32) -> Option<Self> {
        let ObjectContent::Shape {
            shape,
            fill,
            stroke,
            stroke_width,
        } = &object.content
        else {
            return None;
        };
        if !shape.is_extended() || shape.validate().is_err() || !scale.is_finite() || scale <= 0. {
            return None;
        }
        let fill = if shape.closed() { *fill } else { [0; 4] };
        let stroke_width = if stroke[3] == 0 || !stroke_width.is_finite() {
            0.
        } else {
            stroke_width.clamp(0., 32768.)
        };
        if fill[3] == 0 && stroke_width == 0. {
            return None;
        }
        let bounds = [object.rect.width, object.rect.height];
        let pixels = dimensions(
            bounds[0] + stroke_width,
            bounds[1] + stroke_width,
            scale,
            max_side,
        );
        let mut key = DefaultHasher::new();
        (
            "outline",
            shape,
            fill,
            stroke,
            stroke_width.to_bits(),
            bounds.map(f32::to_bits),
            pixels,
        )
            .hash(&mut key);
        Some(Self {
            key: key.finish(),
            shape,
            fill,
            stroke: *stroke,
            stroke_width,
            bounds,
            pixels,
        })
    }

    pub fn padding(&self) -> f32 {
        self.stroke_width * 0.5
    }

    fn render(&self) -> RgbaImage {
        let [w, h] = self.pixels;
        let [width, height] = self.bounds;
        // Divide before scaling so even subnormal document sizes cannot
        // generate infinite coordinates in the fixed-point rasterizer.
        let sx = |x: f32| x / (width + self.stroke_width) * w as f32;
        let sy = |y: f32| y / (height + self.stroke_width) * h as f32;
        let mut path = Vec::<Command>::new();
        for [x, y] in self.shape.path(width, height) {
            let point = [sx(x + self.padding()), sy(y + self.padding())];
            if path.is_empty() {
                path.move_to(point);
            } else {
                path.line_to(point);
            }
        }
        if self.shape.closed() {
            path.close();
        }
        let mut image = RgbaImage::new(w, h);
        let mut mask = vec![0u8; (w * h) as usize];
        if self.fill[3] > 0 {
            Mask::new(&path)
                .size(w, h)
                .style(Fill::EvenOdd)
                .render_into(&mut mask, None);
            for (pixel, &coverage) in image.pixels_mut().zip(&mask) {
                if coverage != 0 {
                    *pixel = covered(self.fill, coverage);
                }
            }
        }
        if self.stroke_width > 0. {
            mask.fill(0);
            Mask::new(&path)
                .size(w, h)
                .style(
                    Stroke::new(sx(self.stroke_width).min(sy(self.stroke_width)))
                        .join(Join::Round)
                        .cap(Cap::Round),
                )
                .render_into(&mut mask, None);
            for (pixel, coverage) in image.pixels_mut().zip(mask) {
                if coverage != 0 {
                    pixel.blend(&covered(self.stroke, coverage));
                }
            }
        }
        image
    }
}

fn covered(mut color: Color, coverage: u8) -> Rgba<u8> {
    color[3] = ((u16::from(color[3]) * u16::from(coverage) + 127) / 255) as u8;
    Rgba(color)
}

// Match the GPU's linear filtering in premultiplied space. This keeps the
// antialiased perimeter smooth when a still export rotates the object.
pub(super) fn sample(image: &RgbaImage, u: f32, v: f32) -> Rgba<u8> {
    let x = (u * image.width() as f32 - 0.5).clamp(0., (image.width() - 1) as f32);
    let y = (v * image.height() as f32 - 0.5).clamp(0., (image.height() - 1) as f32);
    let (x0, y0) = (x as u32, y as u32);
    let (tx, ty) = (x.fract(), y.fract());
    if tx == 0. && ty == 0. {
        return *image.get_pixel(x0, y0);
    }
    let x1 = (x0 + 1).min(image.width() - 1);
    let y1 = (y0 + 1).min(image.height() - 1);
    let mut rgb = [0.; 3];
    let mut alpha = 0.;
    for (x, y, weight) in [
        (x0, y0, (1. - tx) * (1. - ty)),
        (x1, y0, tx * (1. - ty)),
        (x0, y1, (1. - tx) * ty),
        (x1, y1, tx * ty),
    ] {
        let p = image.get_pixel(x, y);
        let a = weight * f32::from(p[3]);
        alpha += a;
        for i in 0..3 {
            rgb[i] += a * f32::from(p[i]);
        }
    }
    if alpha < 0.5 {
        return Rgba([0; 4]);
    }
    let [r, g, b] = rgb.map(|c| (c / alpha).round() as u8);
    Rgba([r, g, b, alpha.round() as u8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Renderer;
    use egui::{Context, Pos2, Rect, Vec2};
    use presenter_core::{Rect as ObjectRect, Slide};

    fn slide(shape: ShapeKind) -> Slide {
        let mut slide = Slide::text("Shapes", "", "");
        slide.width = 100.;
        slide.height = 100.;
        slide.background = [0; 4];
        let object = &mut slide.objects[0];
        object.rect = ObjectRect {
            x: 0.,
            y: 0.,
            width: 100.,
            height: 100.,
        };
        object.content = ObjectContent::Shape {
            shape,
            fill: [240, 32, 10, 255],
            stroke: [0; 4],
            stroke_width: 0.,
        };
        slide
    }

    fn gpu(ctx: &Context, renderer: &mut Renderer, slide: &Slide) -> egui::FullOutput {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.));
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ui| {
                renderer.paint_slide(ui, rect, slide, &Default::default());
            },
        )
    }

    fn custom(closed: bool) -> ShapeKind {
        ShapeKind::Custom {
            points: vec![[0, 0], [10000, 0], [10000, 10000]],
            closed,
        }
    }

    #[test]
    fn all_extended_presets_share_antialiased_coverage_in_export_and_gpu_upload() {
        let ctx = Context::default();
        let mut renderer = Renderer::default();
        for shape in [
            ShapeKind::RoundedRectangle { radius: 30 },
            ShapeKind::Triangle,
            ShapeKind::RightTriangle,
            ShapeKind::Diamond,
            ShapeKind::Star {
                points: 5,
                depth: 42,
            },
            ShapeKind::Polygon { sides: 7 },
            ShapeKind::Arrow,
            ShapeKind::DoubleArrow,
            custom(true),
        ] {
            let slide = slide(shape.clone());
            let cpu = renderer.export_slide(&slide, 100, 100).unwrap();
            let mut output = gpu(&ctx, &mut renderer, &slide);
            let texture = output
                .textures_delta
                .set
                .values()
                .flatten()
                .find_map(|delta| match &delta.image {
                    egui::ImageData::Color(image) if image.size == [100, 100] => Some(image),
                    _ => None,
                })
                .expect("extended shape texture");
            assert!(
                texture
                    .pixels
                    .iter()
                    .zip(cpu.pixels())
                    .all(|(gpu, cpu)| gpu.a().abs_diff(cpu[3]) <= 1),
                "{shape:?}"
            );
            assert!(cpu.pixels().any(|pixel| pixel[3] == 255), "{shape:?}");
            assert!(cpu.pixels().any(|pixel| pixel[3] == 0), "{shape:?}");
            if !matches!(shape, ShapeKind::Arrow | ShapeKind::DoubleArrow) {
                assert!(
                    cpu.pixels().any(|pixel| (1..255).contains(&pixel[3])),
                    "{shape:?}"
                );
            }
            if matches!(shape, ShapeKind::Star { .. }) {
                assert_eq!(cpu.get_pixel(50, 50)[3], 255);
                assert_eq!(
                    cpu.get_pixel(25, 25)[3],
                    0,
                    "a notch inside the convex hull must stay empty"
                );
                assert_eq!(cpu.get_pixel(50, 95)[3], 0);
            }
            output.textures_delta.clear();
        }
    }

    #[test]
    fn open_paths_have_no_fill_or_closing_edge_and_strokes_extend_on_both_sides() {
        let mut scene = slide(custom(false));
        let object = &mut scene.objects[0];
        object.rect = ObjectRect {
            x: 15.,
            y: 15.,
            width: 70.,
            height: 70.,
        };
        object.content = ObjectContent::Shape {
            shape: custom(false),
            fill: [255, 0, 0, 128],
            stroke: [0, 255, 0, 128],
            stroke_width: 8.,
        };
        let mut renderer = Renderer::default();
        let open = renderer.export_slide(&scene, 100, 100).unwrap();
        assert_eq!(open.get_pixel(45, 35)[3], 0);
        assert_eq!(open.get_pixel(50, 50)[3], 0);
        for y in 11..19 {
            assert_eq!(open.get_pixel(45, y).0, [0, 255, 0, 128]);
        }
        assert_eq!(open.get_pixel(45, 10)[3], 0);
        assert_eq!(open.get_pixel(45, 19)[3], 0);
        assert_eq!(open.get_pixel(88, 40)[3], 128);
        let ctx = Context::default();
        let mut preview = gpu(&ctx, &mut renderer, &scene);
        let open_texture = preview
            .textures_delta
            .set
            .values()
            .flatten()
            .find_map(|delta| match &delta.image {
                egui::ImageData::Color(image) if image.size == [78, 78] => Some(image),
                _ => None,
            })
            .unwrap();
        assert_eq!(open_texture[(39, 39)].a(), 0);
        assert_eq!(open_texture[(34, 24)].a(), 0);
        assert_eq!(open_texture[(34, 2)].a(), 128);
        preview.textures_delta.clear();
        let ObjectContent::Shape { shape, .. } = &mut scene.objects[0].content else {
            unreachable!()
        };
        *shape = custom(true);
        let closed = renderer.export_slide(&scene, 100, 100).unwrap();
        assert_eq!(closed.get_pixel(45, 35).0, [255, 0, 0, 128]);
        let overlap = closed.get_pixel(45, 16);
        assert!(overlap[3].abs_diff(192) <= 1);
        assert!(overlap[0].abs_diff(85) <= 1 && overlap[1].abs_diff(170) <= 1);
        assert_eq!(closed.get_pixel(45, 12).0, [0, 255, 0, 128]);
        let mut output = gpu(&ctx, &mut renderer, &scene);
        assert!(
            !output.textures_delta.set.is_empty(),
            "closing the path must invalidate its texture"
        );
        let mesh = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .unwrap();
        assert_eq!(mesh.vertices[0].pos, egui::pos2(11., 11.));
        assert_eq!(mesh.vertices[2].pos, egui::pos2(89., 89.));
        output.textures_delta.clear();
    }

    #[test]
    fn flips_rotation_and_opacity_reuse_the_raster_and_gpu_mesh_uvs() {
        let mut scene = slide(ShapeKind::RightTriangle);
        let mut renderer = Renderer::default();
        let ctx = Context::default();
        let mut first = gpu(&ctx, &mut renderer, &scene);
        let cached = renderer.shape_rasters.entries.front().unwrap().1.clone();
        let original = renderer.export_slide(&scene, 100, 100).unwrap();
        assert_eq!(original.get_pixel(10, 75)[3], 255);
        assert_eq!(original.get_pixel(75, 10)[3], 0);
        scene.objects[0].appearance.flip_horizontal = true;
        let flipped = renderer.export_slide(&scene, 100, 100).unwrap();
        assert_eq!(flipped.get_pixel(89, 75)[3], 255);
        assert_eq!(flipped.get_pixel(10, 75)[3], 0);
        scene.objects[0].rotation = 90.;
        scene.objects[0].appearance.opacity = 0.5;
        let rotated = renderer.export_slide(&scene, 100, 100).unwrap();
        assert_eq!(rotated.get_pixel(24, 89)[3], 128);
        assert_eq!(rotated.get_pixel(24, 10)[3], 0);
        let mut second = gpu(&ctx, &mut renderer, &scene);
        assert!(second.textures_delta.set.is_empty());
        assert_eq!(renderer.shape_rasters.entries.len(), 1);
        assert!(Arc::ptr_eq(&cached, &renderer.shape_rasters.entries[0].1));
        let mesh = second
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .unwrap();
        assert!(mesh.vertices[0].pos.distance(egui::pos2(100., 0.)) < 0.01);
        assert_eq!(mesh.vertices[0].uv, egui::pos2(1., 0.));
        assert!(mesh.vertices[0].color.a().abs_diff(128) <= 1);
        scene.objects[0].appearance.flip_vertical = true;
        let mut third = gpu(&ctx, &mut renderer, &scene);
        assert!(third.textures_delta.set.is_empty());
        assert!(third.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Mesh(mesh) if mesh.vertices[0].uv == egui::pos2(1., 1.))));
        let mirrored = renderer.export_slide(&scene, 100, 100).unwrap();
        assert_eq!(mirrored.get_pixel(75, 89)[3], 128);
        assert_eq!(mirrored.get_pixel(75, 10)[3], 0);
        third.textures_delta.clear();
        first.textures_delta.clear();
        second.textures_delta.clear();
        renderer.clear_cache();
        assert!(renderer.shape_rasters.entries.is_empty());
        assert_eq!(renderer.shape_rasters.bytes, 0);
    }

    #[test]
    fn legacy_shapes_still_use_native_painting_without_a_raster() {
        let ctx = Context::default();
        let mut renderer = Renderer::default();
        for shape in [ShapeKind::Rectangle, ShapeKind::Line, ShapeKind::Ellipse] {
            let mut scene = slide(shape);
            let ObjectContent::Shape {
                stroke,
                stroke_width,
                ..
            } = &mut scene.objects[0].content
            else {
                unreachable!()
            };
            *stroke_width = 2.;
            *stroke = [0, 30, 255, 255];
            let mut output = gpu(&ctx, &mut renderer, &scene);
            assert!(!output.shapes.is_empty());
            assert!(renderer.shape_rasters.entries.is_empty() && renderer.textures.is_empty());
            let image = renderer.export_slide(&scene, 100, 100).unwrap();
            assert_eq!(image.get_pixel(50, 50)[3], 255);
            assert!(renderer.shape_rasters.entries.is_empty());
            output.textures_delta.clear();
        }
    }

    #[test]
    fn giant_objects_respect_texture_side_and_area_before_allocation() {
        for (w, h, limit) in [
            (65536., 65536., MAX_SIDE),
            (32768., 1., 4096),
            (1., 32768., 512),
            (20000., 14000., 8192),
        ] {
            let [width, height] = dimensions(w, h, 8., limit);
            assert!((1..=limit).contains(&width) && (1..=limit).contains(&height));
            assert!(width * height <= MAX_PIXELS);
        }
        let invalid = slide(ShapeKind::Custom {
            points: vec![[0, 0]; 1025],
            closed: true,
        });
        assert!(Raster::new(&invalid.objects[0], 1., MAX_SIDE).is_none());
    }
}
