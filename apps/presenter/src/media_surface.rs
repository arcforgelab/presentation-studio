//! Geometry shared with the GPU output. The inspector, thumbnails and operator
//! view use ordinary egui textures, including when run without a GPU renderer.
use egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use image::{RgbaImage, imageops};
use presenter_core::{MediaEffects, MediaLayout, MediaPresentation, MediaScale};
use std::sync::Arc;

pub(crate) struct Pixels {
    pub image: ColorImage,
    blur: Option<ColorImage>,
}

fn colour(input: &RgbaImage, effects: MediaEffects) -> std::borrow::Cow<'_, RgbaImage> {
    if effects == MediaEffects::default() {
        return std::borrow::Cow::Borrowed(input);
    }
    let mut out = input.clone();
    for pixel in out.pixels_mut() {
        let [r, g, b, _] = pixel.0;
        pixel.0[..3].copy_from_slice(&effects.apply([r, g, b]));
    }
    std::borrow::Cow::Owned(out)
}

fn colour_image(input: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied(
        [input.width() as usize, input.height() as usize],
        input.as_raw(),
    )
}

impl Pixels {
    pub fn new(input: &RgbaImage, effects: MediaEffects, blur: bool) -> Self {
        let image = colour(input, effects);
        let blur = blur.then(|| {
            // A soft, downsampled background keeps the 60 Hz control surface
            // responsive even when the frame underneath is UHD.
            let k = (128. / image.width() as f32)
                .min(96. / image.height() as f32)
                .min(1.);
            let w = (image.width() as f32 * k).round().max(1.) as u32;
            let h = (image.height() as f32 * k).round().max(1.) as u32;
            let small = imageops::resize(&*image, w, h, imageops::FilterType::Nearest);
            colour_image(&imageops::fast_blur(
                &small,
                (w.min(h) as f32 * 0.025).max(1.),
            ))
        });
        Self {
            image: colour_image(&image),
            blur,
        }
    }
}

#[derive(Default)]
pub(crate) struct Texture {
    image: Option<TextureHandle>,
    blur: Option<TextureHandle>,
}

fn upload(ctx: &egui::Context, target: &mut Option<TextureHandle>, pixels: ColorImage) {
    if let Some(texture) = target {
        texture.set(pixels, TextureOptions::LINEAR);
    } else {
        *target = Some(ctx.load_texture("studio-media", pixels, TextureOptions::LINEAR));
    }
}

fn draw(ui: &Ui, rect: Rect, texture: &TextureHandle, layout: MediaLayout) {
    let [l, t, r, b] = layout.rect;
    let image = Rect::from_min_max(rect.min + vec2(l, t), rect.min + vec2(r, b));
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for (pos, [u, v]) in [
        image.left_top(),
        image.right_top(),
        image.right_bottom(),
        image.left_bottom(),
    ]
    .into_iter()
    .zip(layout.uv)
    {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: pos2(u, v),
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .add(mesh);
}

impl Texture {
    pub fn set(&mut self, ctx: &egui::Context, pixels: Pixels) {
        upload(ctx, &mut self.image, pixels.image);
        if let Some(blur) = pixels.blur {
            upload(ctx, &mut self.blur, blur);
        } else {
            self.blur = None;
        }
    }

    pub fn paint(&self, ui: &Ui, rect: Rect, presentation: MediaPresentation, radius: f32) -> bool {
        let Some(image) = &self.image else {
            return false;
        };
        if !rect.is_positive() || !ui.is_rect_visible(rect) {
            return false;
        }
        let size = image.size().map(|n| n as u32);
        let target = [rect.width(), rect.height()];
        let mut settings = presentation;
        let layout = settings.layout(size, target);
        if settings.scale == MediaScale::Blur
            && let Some(blur) = &self.blur
        {
            settings.scale = MediaScale::Fill;
            draw(ui, rect, blur, settings.layout(size, target));
        }
        if radius > 0. && layout.uv == [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            let [l, t, r, b] = layout.rect;
            egui::Image::new(image).corner_radius(radius).paint_at(
                ui,
                Rect::from_min_max(rect.min + vec2(l, t), rect.min + vec2(r, b)),
            );
        } else {
            draw(ui, rect, image, layout);
        }
        true
    }
}

/// A still frame is reused when only the geometry or a parent window changes.
#[derive(Default)]
pub(crate) struct Surface {
    source: Option<Arc<RgbaImage>>,
    effects: MediaEffects,
    blurred: bool,
    texture: Texture,
}
impl Surface {
    pub fn paint(
        &mut self,
        ui: &Ui,
        rect: Rect,
        source: Option<&Arc<RgbaImage>>,
        settings: MediaPresentation,
    ) {
        let Some(image) = source else {
            *self = Self::default();
            return;
        };
        if !rect.is_positive() || !ui.is_rect_visible(rect) {
            return;
        }
        let blur = settings.scale == MediaScale::Blur;
        if self
            .source
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, image))
            || self.effects != settings.effects
            || self.blurred != blur
        {
            self.texture
                .set(ui.ctx(), Pixels::new(image, settings.effects, blur));
            self.source = Some(image.clone());
            self.effects = settings.effects;
            self.blurred = blur;
        }
        self.texture.paint(ui, rect, settings, 0.);
    }
}

/// Keep at most one outgoing operator frame. Pixels and geometry travel
/// together even when the preview HTTP reader is behind the selection.
#[derive(Default)]
pub(crate) struct LiveSurface {
    current: Option<crate::client::PreviewFrame>,
    surface: Surface,
    outgoing: Option<Fade>,
}
struct Fade {
    frame: crate::client::PreviewFrame,
    texture: Surface,
    start: f64,
    duration: f64,
}
impl LiveSurface {
    pub fn select(
        &mut self,
        next: Option<&crate::client::PreviewFrame>,
        default_ms: u32,
        now: f64,
    ) {
        let Some(next) = next else {
            *self = Self::default();
            return;
        };
        if let Some(old) = &self.current
            && Arc::ptr_eq(&old.image, &next.image)
        {
            return;
        }
        if let Some(old) = self.current.replace(next.clone())
            && (old.stream != next.stream || old.owner != next.owner)
        {
            let ms = next
                .presentation
                .transition_ms
                .unwrap_or(default_ms)
                .min(60_000);
            self.outgoing = if ms > 0 && old.owner == next.owner {
                Some(Fade {
                    frame: old,
                    texture: std::mem::take(&mut self.surface),
                    start: now,
                    duration: f64::from(ms) / 1000.,
                })
            } else {
                None
            };
        }
    }
    pub fn paint(&mut self, ui: &mut egui::Ui, rect: Rect, foreground: bool) {
        let Some(now) = &self.current else {
            return;
        };
        let clock = ui.input(|i| i.time);
        let ratio = self.outgoing.as_ref().map_or(1., |old| {
            ((clock - old.start) / old.duration).clamp(0., 1.) as f32
        });
        if ratio >= 1. {
            self.outgoing = None;
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let opacity = ui.opacity();
        if let Some(old) = &mut self.outgoing
            && old.frame.presentation.foreground == foreground
        {
            // egui uses source-over. An opaque incoming frame already attenuates
            // the old one. Fade a departing plane separately across slide layers.
            let mut alpha = 1.;
            if now.presentation.foreground != foreground || now.image.get_pixel(0, 0).0[3] == 0 {
                alpha -= ratio;
            }
            ui.set_opacity(opacity * alpha);
            old.texture
                .paint(ui, rect, Some(&old.frame.image), old.frame.presentation);
        }
        if now.presentation.foreground == foreground {
            ui.set_opacity(opacity * ratio);
            self.surface
                .paint(ui, rect, Some(&now.image), now.presentation);
        }
        ui.set_opacity(opacity);
    }
}

/// Render only the visible area. In particular, filling a landscape frame
/// from a portrait source never allocates the off-screen part of the image.
pub(crate) fn overlay(output: &mut RgbaImage, source: &RgbaImage, settings: MediaPresentation) {
    let size = [source.width(), source.height()];
    let target = [output.width() as f32, output.height() as f32];
    if size.contains(&0) || target.contains(&0.) {
        return;
    }
    let render = |layout: MediaLayout| {
        let [l, t, r, b] = layout.rect;
        let w = (r.round() - l.round()).max(1.) as u32;
        let h = (b.round() - t.round()).max(1.) as u32;
        let [tl, tr, _, bl] = layout.uv;
        let crop = MediaPresentation {
            scale: MediaScale::Stretch,
            crop: settings.crop,
            ..Default::default()
        }
        .layout(size, target);
        let sample = |axis: usize, x: f32, y: f32| {
            let lo = crop.uv[0][axis];
            let hi = crop.uv[2][axis];
            let inset = (0.5 / size[axis] as f32).min((hi - lo) * 0.5);
            (tl[axis] + (tr[axis] - tl[axis]) * x + (bl[axis] - tl[axis]) * y)
                .clamp((lo + inset).min(hi - inset), hi - inset)
        };
        let mut frame = RgbaImage::from_fn(w, h, |x, y| {
            let x = (x as f32 + 0.5) / w as f32;
            let y = (y as f32 + 0.5) / h as f32;
            imageops::sample_bilinear(source, sample(0, x, y), sample(1, x, y))
                .unwrap_or(image::Rgba([0; 4]))
        });
        if settings.effects != MediaEffects::default() {
            for pixel in frame.pixels_mut() {
                let [r, g, b, _] = pixel.0;
                pixel.0[..3].copy_from_slice(&settings.effects.apply([r, g, b]));
            }
        }
        frame
    };
    if settings.scale == MediaScale::Blur {
        let fill = MediaPresentation {
            scale: MediaScale::Fill,
            ..settings
        };
        let image = render(fill.layout(size, target));
        let blurred = imageops::fast_blur(&image, (target[0].min(target[1]) * 0.015).max(1.));
        imageops::overlay(output, &blurred, 0, 0);
    }
    let layout = settings.layout(size, target);
    imageops::overlay(
        output,
        &render(layout),
        layout.rect[0].round() as i64,
        layout.rect[1].round() as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::*;
    #[test]
    fn a_transition_belongs_to_a_decoder_not_each_video_frame() {
        let frame = |stream, owner, foreground| crate::client::PreviewFrame {
            stream,
            owner,
            image: Arc::new(RgbaImage::new(3, 3)),
            presentation: MediaPresentation {
                foreground,
                ..Default::default()
            },
        };
        let mut surface = LiveSurface::default();
        surface.select(Some(&frame(1, 42, false)), 500, 1.);
        surface.select(Some(&frame(2, 42, true)), 500, 2.);
        surface.select(Some(&frame(2, 42, true)), 500, 2.25);
        let old = surface.outgoing.as_ref().unwrap();
        assert_eq!(old.start, 2.);
        assert!(!old.frame.presentation.foreground);
        surface.select(Some(&frame(2, 43, false)), 500, 3.);
        assert!(surface.outgoing.is_none());
        surface.select(None, 500, 4.);
        assert!(surface.current.is_none());
    }
    #[test]
    fn exported_frame_respects_rotation_crop_alignment_and_colour() {
        let src = RgbaImage::from_fn(3, 1, |x, _| image::Rgba([(x * 60) as u8, 15, 111, 255]));
        let mut out = RgbaImage::new(3, 2);
        let mut p = MediaPresentation {
            align: MediaAlignment::Right,
            rotation: MediaRotation::R90,
            crop: Some(MediaCrop {
                left: 1,
                ..Default::default()
            }),
            effects: MediaEffects {
                invert: true,
                ..Default::default()
            },
            ..Default::default()
        };
        overlay(&mut out, &src, p);
        assert_eq!(out.get_pixel(0, 0).0[3], 0);
        assert_eq!(out.get_pixel(2, 0).0, [195, 240, 144, 255]);
        assert_eq!(out.get_pixel(2, 1).0, [135, 240, 144, 255]);
        p.flip_y = true;
        overlay(&mut out, &src, p);
        assert_eq!(out.get_pixel(2, 1).0, [195, 240, 144, 255]);
    }
    #[test]
    fn blur_fills_bars_but_keeps_the_fitted_frame_sharp() {
        let src = RgbaImage::from_fn(8, 8, |x, _| {
            image::Rgba([if x < 4 { 255 } else { 0 }, 0, 0, 255])
        });
        let mut out = RgbaImage::new(8, 16);
        overlay(
            &mut out,
            &src,
            MediaPresentation {
                scale: MediaScale::Blur,
                ..Default::default()
            },
        );
        assert_eq!(out.get_pixel(3, 4).0, [255, 0, 0, 255]);
        assert!(out.get_pixel(3, 1).0[0] < 255);
        assert!(out.get_pixel(4, 1).0[0] > 0);
    }
}
