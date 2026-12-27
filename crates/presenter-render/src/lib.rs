//! Shared document-coordinate renderer for thumbnails, editing, Audience and Stage.
//! Parley performs all slide text shaping and line breaking. egui supplies the GPU
//! texture/geometry transport, never its own text layout for slide content.
mod patterns;
mod shapes;
mod text;
mod text_editor;
mod text_effects;
pub use text_editor::{
    RichTextEditError, RichTextHistory, TextStylePatch, apply_rich_text_style,
    char_selection_to_byte_range, edit_rich_text, edit_rich_text_with_language,
    replace_rich_text_range, update_rich_text,
};

use egui::{Color32, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use image::{Pixel, Rgba, RgbaImage};
use presenter_core::{
    Color, Layer, LiveState, ObjectContent, ObjectFill, RichText, ShapeKind, Slide, SlideObject,
    StageClock, StageLayout, resolve_stage,
};
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::Path,
};
use text::TextEngine;
pub use text::TextMetrics;

const CACHE_BUDGET: usize = 96 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub transparent_background: bool,
    pub opacity: f32,
    pub show_bounds: bool,
    pub build_opacity: Vec<f32>,
}
impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            transparent_background: false,
            opacity: 1.0,
            show_bounds: false,
            build_opacity: vec![],
        }
    }
}

/// Layers are always composed in the canonical bottom-to-top order in `Layer::ALL`.
/// A texture may be a decoded media frame, a video input, a prop or a mask image.
pub enum LayerContent<'a> {
    Color(Color),
    Texture(egui::TextureId),
    Slide(&'a Slide),
}
pub struct CompositionLayer<'a> {
    pub layer: Layer,
    pub visible: bool,
    pub opacity: f32,
    pub content: LayerContent<'a>,
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("A logical screen preview needs a live output compositor")]
    LiveScreenRequired,
    #[error("Invalid slide or export geometry")]
    InvalidGeometry,
    #[error("Image cannot be read: {0}")]
    Image(String),
}
struct CachedTexture {
    texture: TextureHandle,
    bytes: usize,
    last_used: u64,
}

#[derive(Default)]
pub struct Renderer {
    text: TextEngine,
    workspace_fonts: presenter_core::WorkspaceFonts,
    textures: HashMap<u64, CachedTexture>,
    shape_rasters: shapes::Cache,
    clock: u64,
    cached_bytes: usize,
    errors: Vec<String>,
}

impl Renderer {
    pub fn workspace_fonts(&self) -> presenter_core::WorkspaceFonts {
        self.workspace_fonts.clone()
    }

    /// Callers can pass the shared set on every frame. Rebuild font and
    /// glyph caches only when the set changes, also dropping the old faces.
    pub fn set_workspace_fonts(&mut self, fonts: presenter_core::WorkspaceFonts) {
        if std::sync::Arc::ptr_eq(&fonts, &self.workspace_fonts)
            || (fonts.is_empty() && self.workspace_fonts.is_empty())
        {
            return;
        }
        self.clear_cache();
        self.text = TextEngine::default();
        for (index, bytes) in fonts.iter().enumerate() {
            if !self.text.register_font(bytes.clone()) {
                self.errors
                    .push(format!("Invalid embedded font #{}", index + 1));
            }
        }
        self.workspace_fonts = fonts;
    }

    pub fn font_families(&mut self) -> &[String] {
        self.text.families()
    }
    /// The built-in Stage fallback is shared by the operator preview and real output.
    pub fn paint_builtin_stage(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        live: &LiveState,
        clock: StageClock,
    ) -> Rect {
        if live.stage_layouts.is_empty() {
            return self.paint_stage(ui, rect, presenter_core::default_stage_text(), live, clock);
        }
        self.paint_stage(
            ui,
            rect,
            &presenter_core::built_in_stage_layout(live),
            live,
            clock,
        )
    }
    /// Resolve live Stage bindings and paint with the same text/image renderer as every
    /// other surface. Slide snapshots occupy their object's original stacking position.
    pub fn paint_stage(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        layout: &StageLayout,
        live: &LiveState,
        clock: StageClock,
    ) -> Rect {
        self.paint_stage_with_screens(ui, rect, layout, live, clock, |_, _, _| {})
    }

    /// The caller owns the source screen, its media textures and transition
    /// state. Insert its composition in the object's original stacking order.
    pub fn paint_stage_with_screens(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        layout: &StageLayout,
        live: &LiveState,
        clock: StageClock,
        mut preview: impl FnMut(&mut Self, &mut egui::Ui, &str),
    ) -> Rect {
        let resolved = resolve_stage(layout, live, clock);
        if !valid_slide(&resolved.slide) || !rect.is_finite() || !rect.is_positive() {
            return Rect::NOTHING;
        }
        let canvas = fit_rect(rect, resolved.slide.width, resolved.slide.height);
        let scale = canvas.width() / resolved.slide.width;
        let mut part = resolved.slide.clone();
        part.objects.clear();
        self.paint_slide(ui, canvas, &part, &RenderOptions::default());
        let foreground = RenderOptions {
            transparent_background: true,
            ..Default::default()
        };
        for object in resolved.slide.objects.iter().filter(|o| o.visible) {
            part.objects.clear();
            let screen = resolved.screen_previews.get(&object.id);
            let image = resolved.slide_images.get(&object.id);
            if screen.is_some() || image.is_some() {
                if object.fill.is_some() {
                    let mut backdrop = object.clone();
                    backdrop.content = ObjectContent::Shape {
                        shape: ShapeKind::Rectangle,
                        fill: [0; 4],
                        stroke: [0; 4],
                        stroke_width: 0.0,
                    };
                    part.objects.push(backdrop);
                    self.paint_slide(ui, canvas, &part, &foreground);
                }
                let target = Rect::from_min_size(
                    canvas.min + Vec2::new(object.rect.x, object.rect.y) * scale,
                    Vec2::new(object.rect.width, object.rect.height) * scale,
                );
                let clip = ui.clip_rect().intersect(canvas).intersect(target);
                if !clip.is_positive() || !target.is_finite() {
                    continue;
                }
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(target));
                child.set_clip_rect(clip);
                if let Some(id) = screen {
                    // An unavailable source must never leave the previous frame
                    // or reveal the placeholder's static text.
                    child.painter().rect_filled(target, 0., Color32::BLACK);
                    preview(self, &mut child, id);
                } else if let Some(Some(source)) = image {
                    self.paint_slide(&mut child, target, source, &RenderOptions::default());
                }
            } else {
                part.objects.push(object.clone());
                self.paint_slide(ui, canvas, &part, &foreground);
            }
        }
        canvas
    }
    /// Paints a slide inside `rect`, preserving its aspect ratio; returns the actual canvas.
    /// The caller owns clearing the surrounding letterbox area and selecting the viewport.
    pub fn paint_slide(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        slide: &Slide,
        options: &RenderOptions,
    ) -> Rect {
        if !valid_slide(slide) || !rect.is_finite() || !rect.is_positive() {
            return Rect::NOTHING;
        }
        let canvas = fit_rect(rect, slide.width, slide.height);
        // Offscreen slide lists must not decode images or reshape text merely
        // because their cards participate in egui's layout pass.
        if !ui.is_rect_visible(canvas) {
            return canvas;
        }
        let mut painter = ui.painter().with_clip_rect(canvas);
        painter.multiply_opacity(safe_opacity(options.opacity));
        if !options.transparent_background {
            painter.rect_filled(canvas, 0.0, color(slide.background));
        }
        let scale = canvas.width() / slide.width;
        for (index, object) in slide
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.visible)
        {
            let factor = options.build_opacity.get(index).copied().unwrap_or(1.);
            if factor <= 0. {
                continue;
            }
            if !valid_object(object) {
                continue;
            }
            let mut painter = painter.clone();
            painter.multiply_opacity(safe_opacity(object.appearance.opacity * factor));
            let flip = object.appearance.flip_mode();
            let bounds = Rect::from_min_size(
                canvas.min + Vec2::new(object.rect.x, object.rect.y) * scale,
                Vec2::new(object.rect.width, object.rect.height) * scale,
            );
            if let Some(fill) = &object.fill {
                match fill {
                    ObjectFill::Solid { color: fill } => paint_shape(
                        &painter,
                        bounds,
                        object.rotation,
                        &ShapeKind::Rectangle,
                        *fill,
                        [0; 4],
                        0.0,
                    ),
                    ObjectFill::Image { path, opacity } => {
                        if let Some(texture) = self.image_texture(painter.ctx(), path) {
                            paint_texture(
                                &painter,
                                texture,
                                bounds,
                                object.rotation,
                                flip,
                                Color32::from_white_alpha(
                                    (safe_opacity(*opacity) * 255.0).round() as u8
                                ),
                            );
                        }
                    }
                }
            }
            match &object.content {
                ObjectContent::Text { text } => {
                    let raster_scale = (scale * painter.pixels_per_point()).clamp(0.05, 4.0);
                    let key = text_key(text, object.rect.width, object.rect.height, raster_scale);
                    if !self.textures.contains_key(&key) {
                        let raster = self.text.rasterize(
                            text,
                            object.rect.width,
                            object.rect.height,
                            raster_scale,
                        );
                        self.cache_texture(painter.ctx(), key, raster);
                    }
                    if let Some(texture) = self.texture(key) {
                        paint_texture(
                            &painter,
                            texture,
                            bounds,
                            object.rotation,
                            flip,
                            Color32::WHITE,
                        );
                    }
                }
                ObjectContent::Image { path, opacity } => {
                    if let Some(texture) = self.image_texture(painter.ctx(), path) {
                        paint_texture(
                            &painter,
                            texture,
                            bounds,
                            object.rotation,
                            flip,
                            Color32::from_white_alpha(
                                (safe_opacity(*opacity) * 255.0).round() as u8
                            ),
                        );
                    } else {
                        painter.line_segment(
                            [bounds.left_top(), bounds.right_bottom()],
                            egui::Stroke::new(1.0, Color32::DARK_RED),
                        );
                        painter.line_segment(
                            [bounds.right_top(), bounds.left_bottom()],
                            egui::Stroke::new(1.0, Color32::DARK_RED),
                        );
                    }
                }
                ObjectContent::Shape { shape, .. } if shape.is_extended() => {
                    let limit = painter
                        .ctx()
                        .input(|input| input.max_texture_side)
                        .min(8192);
                    if let Some(spec) = shapes::Raster::new(
                        object,
                        scale * painter.pixels_per_point(),
                        limit as u32,
                    ) {
                        if !self.textures.contains_key(&spec.key) {
                            let raster = self.shape_rasters.image(&spec);
                            self.upload_texture(painter.ctx(), spec.key, &raster);
                        }
                        if let Some(texture) = self.texture(spec.key) {
                            paint_texture(
                                &painter,
                                texture,
                                bounds.expand(spec.padding() * scale),
                                object.rotation,
                                flip,
                                Color32::WHITE,
                            );
                        }
                    }
                }
                ObjectContent::Shape {
                    shape,
                    fill,
                    stroke,
                    stroke_width,
                } => paint_shape(
                    &painter,
                    if matches!(shape, ShapeKind::Line) && matches!(flip, 1 | 2) {
                        Rect {
                            min: bounds.right_top(),
                            max: bounds.left_bottom(),
                        }
                    } else {
                        bounds
                    },
                    object.rotation,
                    shape,
                    *fill,
                    *stroke,
                    stroke_width.max(0.0) * scale,
                ),
            }
            if options.show_bounds {
                painter.rect_stroke(
                    bounds,
                    0.0,
                    egui::Stroke::new(1.0, Color32::from_rgb(80, 170, 250)),
                    egui::StrokeKind::Inside,
                );
            }
        }
        canvas
    }

    /// Shared text path for Stage clocks, timers and messages. Rectangles use document units.
    pub fn paint_text(&mut self, ui: &mut egui::Ui, rect: Rect, text: &RichText, opacity: f32) {
        if !rect.is_finite() || !rect.is_positive() {
            return;
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        let scale = ui.ctx().pixels_per_point().clamp(0.05, 4.0);
        let key = text_key(text, rect.width(), rect.height(), scale);
        if !self.textures.contains_key(&key) {
            let raster = self
                .text
                .rasterize(text, rect.width(), rect.height(), scale);
            self.cache_texture(ui.ctx(), key, raster);
        }
        if let Some(texture) = self.texture(key) {
            let mut painter = ui.painter().with_clip_rect(rect);
            painter.multiply_opacity(safe_opacity(opacity));
            paint_texture(&painter, texture, rect, 0.0, 0, Color32::WHITE);
        }
    }

    pub fn paint_layers(&mut self, ui: &mut egui::Ui, rect: Rect, layers: &[CompositionLayer<'_>]) {
        for layer in Layer::ALL {
            for item in layers
                .iter()
                .filter(|item| item.visible && item.layer == layer)
            {
                match &item.content {
                    LayerContent::Color(fill) => {
                        let mut painter = ui.painter().with_clip_rect(rect);
                        painter.multiply_opacity(safe_opacity(item.opacity));
                        painter.rect_filled(rect, 0.0, color(*fill));
                    }
                    LayerContent::Texture(texture) => {
                        let mut painter = ui.painter().with_clip_rect(rect);
                        painter.multiply_opacity(safe_opacity(item.opacity));
                        paint_texture(&painter, *texture, rect, 0.0, 0, Color32::WHITE);
                    }
                    LayerContent::Slide(slide) => {
                        self.paint_slide(
                            ui,
                            rect,
                            slide,
                            &RenderOptions {
                                opacity: item.opacity,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
    }

    pub fn measure_text(&mut self, text: &RichText, width: f32) -> TextMetrics {
        self.text.measure(text, width)
    }
    pub fn measure_fitted_text(&mut self, text: &RichText, width: f32, height: f32) -> TextMetrics {
        self.text.measure_fitted(text, width, height)
    }
    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }
    pub fn clear_cache(&mut self) {
        self.textures.clear();
        self.shape_rasters = Default::default();
        self.cached_bytes = 0;
    }

    /// CPU export uses the same Parley layout/glyph rasterizer as GPU viewports.
    /// Missing images fail the export so that an incomplete file cannot be mistaken for final output.
    pub fn export_slide(
        &mut self,
        slide: &Slide,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage, RenderError> {
        if !valid_slide(slide)
            || width == 0
            || height == 0
            || width > 8192
            || height > 8192
            || u64::from(width) * u64::from(height) > 33_554_432
        {
            return Err(RenderError::InvalidGeometry);
        }
        let mut output = RgbaImage::new(width, height);
        let scale = (width as f32 / slide.width).min(height as f32 / slide.height);
        let offset_x = (width as f32 - slide.width * scale) * 0.5;
        let offset_y = (height as f32 - slide.height * scale) * 0.5;
        for (x, y, pixel) in output.enumerate_pixels_mut() {
            if x as f32 >= offset_x
                && y as f32 >= offset_y
                && (x as f32) < offset_x + slide.width * scale
                && (y as f32) < offset_y + slide.height * scale
            {
                *pixel = Rgba(slide.background);
            }
        }
        for object in slide.objects.iter().filter(|object| object.visible) {
            if valid_object(object) {
                self.export_object(
                    &mut output,
                    object,
                    scale,
                    (offset_x, offset_y),
                    (slide.width, slide.height),
                )?;
            }
        }
        Ok(output)
    }

    fn export_object(
        &mut self,
        output: &mut RgbaImage,
        object: &SlideObject,
        scale: f32,
        offset: (f32, f32),
        slide_size: (f32, f32),
    ) -> Result<(), RenderError> {
        if let Some(fill) = &object.fill {
            let mut background = object.clone();
            background.fill = None;
            background.content = match fill {
                ObjectFill::Solid { color } => ObjectContent::Shape {
                    shape: ShapeKind::Rectangle,
                    fill: *color,
                    stroke: [0; 4],
                    stroke_width: 0.0,
                },
                ObjectFill::Image { path, opacity } => ObjectContent::Image {
                    path: path.clone(),
                    opacity: *opacity,
                },
            };
            let fill_raster = match fill {
                ObjectFill::Image { path, .. } => Some(load_image(path)?),
                _ => None,
            };
            composite_object(
                output,
                &background,
                fill_raster.as_ref(),
                scale,
                offset,
                slide_size,
            );
        }
        let raster = match &object.content {
            ObjectContent::Text { text } => {
                Some(
                    self.text
                        .rasterize(text, object.rect.width, object.rect.height, scale),
                )
            }
            ObjectContent::Image { path, .. } => Some(load_image(path)?),
            ObjectContent::Shape { shape, .. } if shape.is_extended() => {
                if let Some(spec) = shapes::Raster::new(object, scale, 8192) {
                    let image = self.shape_rasters.image(&spec);
                    // Preserve the complete centred stroke, including its
                    // outside half, without moving the pivot for rotation.
                    let mut padded = object.clone();
                    let pad = spec.padding();
                    padded.rect.x -= pad;
                    padded.rect.y -= pad;
                    padded.rect.width += 2. * pad;
                    padded.rect.height += 2. * pad;
                    composite_object(output, &padded, Some(&image), scale, offset, slide_size);
                }
                return Ok(());
            }
            ObjectContent::Shape { .. } => None,
        };
        composite_object(output, object, raster.as_ref(), scale, offset, slide_size);
        Ok(())
    }

    /// A shareable Stage preview uses the same resolver, text rasterizer, geometry,
    /// stacking order and image snapshots as the live GPU Stage surface.
    pub fn export_stage(
        &mut self,
        layout: &StageLayout,
        live: &LiveState,
        clock: StageClock,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage, RenderError> {
        // A still export has neither decoded frames nor a screen compositor.
        // An explicit error prevents exporting the object's stale fallback.
        if layout.screen_preview_ids().next().is_some() {
            return Err(RenderError::LiveScreenRequired);
        }
        let resolved = resolve_stage(layout, live, clock);
        let mut blank = resolved.slide.clone();
        blank.objects.clear();
        let mut output = self.export_slide(&blank, width, height)?;
        let scale = (width as f32 / blank.width).min(height as f32 / blank.height);
        let offset = (
            (width as f32 - blank.width * scale) * 0.5,
            (height as f32 - blank.height * scale) * 0.5,
        );
        let slide_size = (blank.width, blank.height);
        for object in resolved
            .slide
            .objects
            .iter()
            .filter(|o| o.visible && valid_object(o))
        {
            if let Some(source) = resolved.slide_images.get(&object.id) {
                if object.fill.is_some() {
                    let mut backdrop = object.clone();
                    backdrop.content = ObjectContent::Shape {
                        shape: ShapeKind::Rectangle,
                        fill: [0; 4],
                        stroke: [0; 4],
                        stroke_width: 0.0,
                    };
                    self.export_object(&mut output, &backdrop, scale, offset, slide_size)?;
                }
                if let Some(source) = source {
                    let raster = self.export_slide(
                        source,
                        (object.rect.width * scale).ceil().clamp(1.0, 8192.0) as u32,
                        (object.rect.height * scale).ceil().clamp(1.0, 8192.0) as u32,
                    )?;
                    let mut snapshot = object.clone();
                    snapshot.fill = None;
                    snapshot.content = ObjectContent::Image {
                        path: String::new(),
                        opacity: 1.0,
                    };
                    composite_object(
                        &mut output,
                        &snapshot,
                        Some(&raster),
                        scale,
                        offset,
                        slide_size,
                    );
                }
            } else {
                self.export_object(&mut output, object, scale, offset, slide_size)?;
            }
        }
        Ok(output)
    }

    fn texture(&mut self, key: u64) -> Option<egui::TextureId> {
        self.clock = self.clock.wrapping_add(1);
        self.textures.get_mut(&key).map(|cached| {
            cached.last_used = self.clock;
            cached.texture.id()
        })
    }
    fn cache_texture(&mut self, context: &egui::Context, key: u64, mut image: RgbaImage) {
        let max_side = context.input(|input| input.max_texture_side).clamp(1, 8192) as u32;
        if image.width() > max_side || image.height() > max_side {
            let scale = (max_side as f32 / image.width() as f32)
                .min(max_side as f32 / image.height() as f32);
            image = image::imageops::resize(
                &image,
                (image.width() as f32 * scale).floor().max(1.0) as u32,
                (image.height() as f32 * scale).floor().max(1.0) as u32,
                image::imageops::FilterType::Triangle,
            );
        }
        self.upload_texture(context, key, &image);
    }
    fn upload_texture(&mut self, context: &egui::Context, key: u64, image: &RgbaImage) {
        let bytes = image.as_raw().len();
        while self.cached_bytes + bytes > CACHE_BUDGET && !self.textures.is_empty() {
            let oldest = *self
                .textures
                .iter()
                .min_by_key(|(_, cached)| cached.last_used)
                .unwrap()
                .0;
            if let Some(cached) = self.textures.remove(&oldest) {
                self.cached_bytes = self.cached_bytes.saturating_sub(cached.bytes);
            }
        }
        self.clock = self.clock.wrapping_add(1);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        let texture =
            context.load_texture(format!("slide-{key:016x}"), image, TextureOptions::LINEAR);
        self.cached_bytes += bytes;
        self.textures.insert(
            key,
            CachedTexture {
                texture,
                bytes,
                last_used: self.clock,
            },
        );
    }
    fn image_texture(&mut self, context: &egui::Context, path: &str) -> Option<egui::TextureId> {
        let mut hash = DefaultHasher::new();
        "image".hash(&mut hash);
        path.hash(&mut hash);
        if let Ok(metadata) = std::fs::metadata(path) {
            metadata.len().hash(&mut hash);
            metadata.modified().ok().hash(&mut hash);
        }
        let key = hash.finish();
        if !self.textures.contains_key(&key) {
            match load_image(path) {
                Ok(image) => self.cache_texture(context, key, image),
                Err(error) => {
                    let message = error.to_string();
                    if !self.errors.contains(&message) {
                        self.errors.push(message);
                    }
                    return None;
                }
            }
        }
        self.texture(key)
    }
}

fn text_key(text: &RichText, width: f32, height: f32, scale: f32) -> u64 {
    let mut key = DefaultHasher::new();
    "text".hash(&mut key);
    serde_json::to_vec(text).unwrap_or_default().hash(&mut key);
    width.to_bits().hash(&mut key);
    height.to_bits().hash(&mut key);
    scale.to_bits().hash(&mut key);
    key.finish()
}
fn load_image(path: &str) -> Result<RgbaImage, RenderError> {
    let mut reader = image::ImageReader::open(Path::new(path))
        .map_err(|error| RenderError::Image(format!("{path}: {error}")))?
        .with_guessed_format()
        .map_err(|error| RenderError::Image(format!("{path}: {error}")))?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    reader
        .decode()
        .map(|image| image.to_rgba8())
        .map_err(|error| RenderError::Image(format!("{path}: {error}")))
}
fn safe_opacity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
fn color(value: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(value[0], value[1], value[2], value[3])
}
fn valid_slide(slide: &Slide) -> bool {
    [slide.width, slide.height]
        .into_iter()
        .all(|value| value.is_finite() && value > 0.0 && value <= 32768.0)
}
fn valid_object(object: &SlideObject) -> bool {
    [
        object.rect.x,
        object.rect.y,
        object.rect.width,
        object.rect.height,
        object.rotation,
    ]
    .into_iter()
    .all(f32::is_finite)
        && object.rect.width > 0.0
        && object.rect.height > 0.0
        && object.rect.width <= 32768.0
        && object.rect.height <= 32768.0
}
pub fn fit_rect(rect: Rect, width: f32, height: f32) -> Rect {
    let scale = (rect.width() / width).min(rect.height() / height);
    Rect::from_center_size(rect.center(), Vec2::new(width * scale, height * scale))
}
fn rotated(point: Pos2, center: Pos2, degrees: f32) -> Pos2 {
    let vector = point - center;
    let (sin, cos) = degrees.to_radians().sin_cos();
    center
        + Vec2::new(
            vector.x * cos - vector.y * sin,
            vector.x * sin + vector.y * cos,
        )
}
fn paint_texture(
    painter: &Painter,
    texture: egui::TextureId,
    bounds: Rect,
    rotation: f32,
    flip: u64,
    tint: Color32,
) {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (position, uv) in [
        (bounds.left_top(), egui::pos2(0.0, 0.0)),
        (bounds.right_top(), egui::pos2(1.0, 0.0)),
        (bounds.right_bottom(), egui::pos2(1.0, 1.0)),
        (bounds.left_bottom(), egui::pos2(0.0, 1.0)),
    ] {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rotated(position, bounds.center(), rotation),
            uv: egui::pos2(
                if flip & 2 != 0 { 1. - uv.x } else { uv.x },
                if flip & 1 != 0 { 1. - uv.y } else { uv.y },
            ),
            color: tint,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(mesh);
}
fn paint_shape(
    painter: &Painter,
    bounds: Rect,
    rotation: f32,
    shape: &ShapeKind,
    fill: Color,
    stroke: Color,
    stroke_width: f32,
) {
    let center = bounds.center();
    let points: Vec<Pos2> = match shape {
        ShapeKind::Rectangle => vec![
            bounds.left_top(),
            bounds.right_top(),
            bounds.right_bottom(),
            bounds.left_bottom(),
        ],
        ShapeKind::Ellipse => (0..64)
            .map(|index| {
                let angle = index as f32 * std::f32::consts::TAU / 64.0;
                center
                    + Vec2::new(
                        angle.cos() * bounds.width() * 0.5,
                        angle.sin() * bounds.height() * 0.5,
                    )
            })
            .collect(),
        ShapeKind::Line => vec![bounds.left_top(), bounds.right_bottom()],
        _ => return, // Extended paths use a shared antialiased texture.
    }
    .into_iter()
    .map(|point| rotated(point, center, rotation))
    .collect();
    let stroke = egui::Stroke::new(stroke_width, color(stroke));
    if matches!(shape, ShapeKind::Line) {
        painter.line_segment([points[0], points[1]], stroke);
    } else {
        painter.add(egui::Shape::convex_polygon(points, color(fill), stroke));
    }
}

fn composite_object(
    output: &mut RgbaImage,
    object: &SlideObject,
    raster: Option<&RgbaImage>,
    scale: f32,
    offset: (f32, f32),
    slide_size: (f32, f32),
) {
    let (offset_x, offset_y) = offset;
    let (slide_width, slide_height) = slide_size;
    let center_x = object.rect.x + object.rect.width * 0.5;
    let center_y = object.rect.y + object.rect.height * 0.5;
    let (sin, cos) = object.rotation.to_radians().sin_cos();
    let half_width = (object.rect.width * cos.abs() + object.rect.height * sin.abs()) * 0.5;
    let half_height = (object.rect.width * sin.abs() + object.rect.height * cos.abs()) * 0.5;
    let min_x = ((center_x - half_width) * scale + offset_x)
        .floor()
        .max(0.0) as u32;
    let min_y = ((center_y - half_height) * scale + offset_y)
        .floor()
        .max(0.0) as u32;
    let max_x = (((center_x + half_width) * scale + offset_x).ceil() as u32).min(output.width());
    let max_y = (((center_y + half_height) * scale + offset_y).ceil() as u32).min(output.height());
    for y in min_y..max_y {
        for x in min_x..max_x {
            let slide_x = (x as f32 + 0.5 - offset_x) / scale;
            let slide_y = (y as f32 + 0.5 - offset_y) / scale;
            if slide_x < 0.0 || slide_y < 0.0 || slide_x >= slide_width || slide_y >= slide_height {
                continue;
            }
            let dx = slide_x - center_x;
            let dy = slide_y - center_y;
            let u = dx * cos + dy * sin;
            let v = -dx * sin + dy * cos;
            let local_x = if object.appearance.flip_horizontal {
                -u
            } else {
                u
            } + object.rect.width * 0.5;
            let local_y = if object.appearance.flip_vertical {
                -v
            } else {
                v
            } + object.rect.height * 0.5;
            if local_x < 0.0
                || local_y < 0.0
                || local_x >= object.rect.width
                || local_y >= object.rect.height
            {
                continue;
            }
            let source = match &object.content {
                ObjectContent::Text { .. } | ObjectContent::Image { .. } => {
                    let Some(image) = raster else {
                        continue;
                    };
                    let px = ((local_x / object.rect.width * image.width() as f32) as u32)
                        .min(image.width() - 1);
                    let py = ((local_y / object.rect.height * image.height() as f32) as u32)
                        .min(image.height() - 1);
                    let mut pixel = *image.get_pixel(px, py);
                    if let ObjectContent::Image { opacity, .. } = &object.content {
                        pixel.0[3] = (f32::from(pixel.0[3]) * safe_opacity(*opacity)).round() as u8;
                    }
                    pixel
                }
                ObjectContent::Shape {
                    shape,
                    fill,
                    stroke,
                    stroke_width,
                } => {
                    let sw = stroke_width.max(0.0);
                    match shape {
                        ShapeKind::Rectangle => {
                            if local_x < sw
                                || local_y < sw
                                || local_x > object.rect.width - sw
                                || local_y > object.rect.height - sw
                            {
                                Rgba(*stroke)
                            } else {
                                Rgba(*fill)
                            }
                        }
                        ShapeKind::Ellipse => {
                            let rx = object.rect.width * 0.5;
                            let ry = object.rect.height * 0.5;
                            let radius =
                                ((local_x - rx) / rx).powi(2) + ((local_y - ry) / ry).powi(2);
                            if radius > 1.0 {
                                continue;
                            }
                            if radius > (1.0 - sw / rx.min(ry)).max(0.0).powi(2) {
                                Rgba(*stroke)
                            } else {
                                Rgba(*fill)
                            }
                        }
                        ShapeKind::Line => {
                            let distance =
                                (object.rect.height * local_x - object.rect.width * local_y).abs()
                                    / object.rect.width.hypot(object.rect.height);
                            if distance > sw * 0.5 {
                                continue;
                            }
                            Rgba(*stroke)
                        }
                        _ => {
                            let Some(image) = raster else { continue };
                            shapes::sample(
                                image,
                                local_x / object.rect.width,
                                local_y / object.rect.height,
                            )
                        }
                    }
                }
            };
            let mut source = source;
            source.0[3] =
                (f32::from(source.0[3]) * safe_opacity(object.appearance.opacity)).round() as u8;
            output.get_pixel_mut(x, y).blend(&source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::{Rect as DocumentRect, TextAlign, TextSpan, new_id};

    #[test]
    fn embedded_font_family_is_scoped_to_the_active_workspace() {
        let mut renderer = Renderer::default();
        // Give the bundled test face a unique family so host fonts cannot
        // make this assertion pass accidentally.
        let mut data = include_bytes!("../assets/DejaVuSans.ttf").to_vec();
        for utf16 in [false, true] {
            let encode = |value: &str| {
                if utf16 {
                    value.encode_utf16().flat_map(u16::to_be_bytes).collect()
                } else {
                    value.as_bytes().to_vec()
                }
            };
            let from = encode("DejaVu Sans");
            let to = encode("Ekkya Tests");
            while let Some(start) = data.windows(from.len()).position(|w| w == from) {
                data[start..start + to.len()].copy_from_slice(&to);
            }
        }
        let has_font = |r: &mut Renderer| r.font_families().iter().any(|f| f == "Ekkya Tests");
        assert!(!has_font(&mut renderer));
        renderer.set_workspace_fonts(vec![std::sync::Arc::new(data)].into());
        assert!(has_font(&mut renderer));
        renderer.set_workspace_fonts(Default::default());
        assert!(!has_font(&mut renderer));
        renderer.set_workspace_fonts(vec![std::sync::Arc::new(vec![1; 10])].into());
        assert_eq!(renderer.take_errors().len(), 1);
    }

    #[test]
    fn offscreen_slide_and_text_do_not_allocate_textures_or_read_images() {
        let mut renderer = Renderer::default();
        let context = egui::Context::default();
        let mut slide = Slide::text("Offscreen", "This must not be shaped", "");
        let mut image = slide.objects[0].clone();
        image.id = new_id();
        image.content = ObjectContent::Image {
            path: "/missing/offscreen-image-must-not-be-opened.png".into(),
            opacity: 1.0,
        };
        slide.objects.push(image);
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                let offscreen = Rect::from_min_size(egui::pos2(5000.0, 5000.0), Vec2::splat(200.0));
                let returned =
                    renderer.paint_slide(ui, offscreen, &slide, &RenderOptions::default());
                assert!(offscreen.contains_rect(returned));
                renderer.paint_text(ui, offscreen, &RichText::default(), 1.0);
            },
        );
        output.textures_delta.clear();
        assert!(renderer.textures.is_empty());
        assert_eq!(renderer.cached_bytes, 0);
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn text_layout_cache_distinguishes_vertical_alignment_insets_and_casing() {
        let mut text = RichText::default();
        let original = text_key(&text, 500.0, 200.0, 0.5);
        text.vertical_align = presenter_core::TextVerticalAlign::Bottom;
        assert_ne!(original, text_key(&text, 500.0, 200.0, 0.5));
        text.vertical_align = Default::default();
        text.insets.left = 15.0;
        assert_ne!(original, text_key(&text, 500.0, 200.0, 0.5));
        text.insets = Default::default();
        text.capitalization = presenter_core::TextCapitalization::AllCaps;
        assert_ne!(original, text_key(&text, 500.0, 200.0, 0.5));
    }

    #[test]
    fn inset_text_alignment_rotates_with_the_complete_text_box() {
        let mut slide = Slide::text("Rotated", "H", "");
        slide.width = 240.0;
        slide.height = 240.0;
        slide.background = [0; 4];
        let object = &mut slide.objects[0];
        object.rect = DocumentRect {
            x: 30.0,
            y: 70.0,
            width: 180.0,
            height: 100.0,
        };
        object.rotation = 90.0;
        let ObjectContent::Text { text } = &mut object.content else {
            unreachable!()
        };
        text.font_size = 26.0;
        text.vertical_align = presenter_core::TextVerticalAlign::Top;
        text.insets = presenter_core::TextInsets {
            top: 10.0,
            bottom: 20.0,
            left: 30.0,
            right: 15.0,
        };
        let mut renderer = Renderer::default();
        let top = renderer.export_slide(&slide, 240, 240).unwrap();
        let ObjectContent::Text { text } = &mut slide.objects[0].content else {
            unreachable!()
        };
        text.vertical_align = presenter_core::TextVerticalAlign::Bottom;
        let bottom = renderer.export_slide(&slide, 240, 240).unwrap();
        let ink_center = |image: &RgbaImage| {
            let mut total = (0.0, 0.0, 0.0);
            for (x, y, _) in image.enumerate_pixels().filter(|(_, _, p)| p[3] > 16) {
                total.0 += x as f32;
                total.1 += y as f32;
                total.2 += 1.0;
            }
            assert!(total.2 > 0.0);
            (total.0 / total.2, total.1 / total.2)
        };
        let top = ink_center(&top);
        let bottom = ink_center(&bottom);
        // The text's local downward displacement becomes leftward after a90° rotation.
        assert!(bottom.0 < top.0 - 25.0);
        assert!((bottom.1 - top.1).abs() < 1.0);
    }

    #[test]
    fn russian_text_shapes_and_wraps_without_egui_fonts() {
        let mut renderer = Renderer::default();
        let text = RichText {
            text: "Каждое утро Ты милость являешь".into(),
            font_size: 42.0,
            align: TextAlign::Left,
            ..Default::default()
        };
        let wide = renderer.measure_text(&text, 1800.0);
        let narrow = renderer.measure_text(&text, 240.0);
        assert!(wide.glyph_count > 20);
        assert_eq!(wide.line_ranges.len(), 1);
        assert!(narrow.line_ranges.len() > 1);
        let raster = renderer.text.rasterize(&text, 240.0, 400.0, 1.0);
        assert!(
            raster.pixels().any(|pixel| pixel[3] > 0),
            "Bundled Cyrillic font must produce actual glyph pixels"
        );
        assert!(
            narrow
                .line_ranges
                .iter()
                .all(|range| text.text.is_char_boundary(range.start)
                    && text.text.is_char_boundary(range.end))
        );
    }

    #[test]
    fn rich_text_color_and_alpha_survive_rasterization() {
        let mut renderer = Renderer::default();
        let text = RichText {
            text: "AA AA".into(),
            font_size: 54.0,
            color: [255, 0, 0, 128],
            align: TextAlign::Left,
            spans: vec![TextSpan {
                start: 3,
                end: 5,
                color: Some([0, 255, 0, 255]),
                font_size: None,
                bold: Some(true),
                italic: None,
            }],
            ..Default::default()
        };
        let raster = renderer.text.rasterize(&text, 400.0, 100.0, 1.0);
        assert!(
            raster
                .pixels()
                .any(|pixel| pixel[0] > 200 && pixel[1] == 0 && pixel[3] > 0 && pixel[3] <= 128)
        );
        assert!(
            raster
                .pixels()
                .any(|pixel| pixel[1] > 200 && pixel[0] == 0 && pixel[3] > 128)
        );
    }

    #[test]
    fn utf8_invalid_imported_span_is_ignored_without_crashing() {
        let mut renderer = Renderer::default();
        let text = RichText {
            text: "Привет".into(),
            spans: vec![TextSpan {
                start: 1,
                end: 3,
                color: Some([0, 0, 0, 255]),
                font_size: Some(f32::NAN),
                bold: None,
                italic: None,
            }],
            ..Default::default()
        };
        assert!(renderer.measure_text(&text, 1600.0).glyph_count > 0);
    }

    #[test]
    fn aspect_ratio_and_rotation_apply_to_export() {
        let mut renderer = Renderer::default();
        let slide = Slide {
            behavior: Default::default(),
            id: new_id(),
            name: "geometry".into(),
            group: "".into(),
            width: 100.0,
            height: 100.0,
            background: [0, 0, 0, 255],
            notes: "".into(),
            transition_ms: 0,
            media: None,
            objects: vec![SlideObject {
                builds: Default::default(),
                appearance: Default::default(),
                id: new_id(),
                name: "shape".into(),
                rect: DocumentRect {
                    x: 30.0,
                    y: 40.0,
                    width: 40.0,
                    height: 20.0,
                },
                rotation: 90.0,
                visible: true,
                fill: None,
                content: ObjectContent::Shape {
                    shape: ShapeKind::Rectangle,
                    fill: [0, 255, 0, 255],
                    stroke: [0, 0, 0, 0],
                    stroke_width: 0.0,
                },
            }],
        };
        let image = renderer.export_slide(&slide, 200, 100).unwrap();
        assert_eq!(image.get_pixel(0, 50).0, [0, 0, 0, 0]);
        assert_eq!(image.get_pixel(100, 35).0, [0, 255, 0, 255]);
        assert_eq!(image.get_pixel(115, 50).0, [0, 0, 0, 255]);
    }

    #[test]
    fn missing_image_prevents_silent_incomplete_export() {
        let mut renderer = Renderer::default();
        let mut slide = Slide::text("image", "", "group");
        slide.objects[0].content = ObjectContent::Image {
            path: "/nonexistent/presenter-image.png".into(),
            opacity: 1.0,
        };
        assert!(matches!(
            renderer.export_slide(&slide, 192, 108),
            Err(RenderError::Image(_))
        ));
        assert!(matches!(
            renderer.export_slide(&slide, 0, 108),
            Err(RenderError::InvalidGeometry)
        ));
    }

    #[test]
    fn gpu_canvas_uses_glyph_texture_and_reuses_cache() {
        let mut renderer = Renderer::default();
        let slide = Slide::text("test", "Текст слайда", "Verse");
        let context = egui::Context::default();
        let mut frame = || {
            context.run_ui(egui::RawInput::default(), |ui| {
                renderer.paint_slide(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 360.0)),
                    &slide,
                    &RenderOptions::default(),
                );
            })
        };
        let mut first = frame();
        let mut second = frame();
        assert!(!first.textures_delta.set.is_empty());
        assert!(
            second.textures_delta.set.is_empty(),
            "Unchanged slide must not upload its glyph texture again"
        );
        first.textures_delta.clear();
        second.textures_delta.clear();
    }

    #[test]
    fn composition_uses_canonical_order_and_hides_disabled_layers() {
        let mut renderer = Renderer::default();
        let context = egui::Context::default();
        let layers = [
            CompositionLayer {
                layer: Layer::Mask,
                visible: true,
                opacity: 1.0,
                content: LayerContent::Color([0, 0, 255, 255]),
            },
            CompositionLayer {
                layer: Layer::Props,
                visible: false,
                opacity: 1.0,
                content: LayerContent::Color([255, 255, 0, 255]),
            },
            CompositionLayer {
                layer: Layer::ScreenColor,
                visible: true,
                opacity: 1.0,
                content: LayerContent::Color([255, 0, 0, 255]),
            },
            CompositionLayer {
                layer: Layer::Media,
                visible: true,
                opacity: 1.0,
                content: LayerContent::Color([0, 255, 0, 255]),
            },
        ];
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            renderer.paint_layers(
                ui,
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0)),
                &layers,
            );
        });
        let fills: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) => Some(rect.fill),
                _ => None,
            })
            .collect();
        assert_eq!(fills, vec![Color32::RED, Color32::GREEN, Color32::BLUE]);
        output.textures_delta.clear();
    }

    #[test]
    fn export_text_keeps_line_layout_and_position_at_different_resolutions() {
        let mut renderer = Renderer::default();
        let mut slide = Slide::text("Wrap", "Каждое утро Ты милость являешь", "Verse");
        slide.objects[0].rect.width = 600.0;
        slide.objects[0].rect.height = 600.0;
        let high = renderer.export_slide(&slide, 960, 540).unwrap();
        let low = renderer.export_slide(&slide, 480, 270).unwrap();
        let bounds = |image: &RgbaImage| {
            let mut extent = (image.width(), image.height(), 0, 0);
            for (x, y, pixel) in image
                .enumerate_pixels()
                .filter(|(_, _, pixel)| pixel[3] > 16)
            {
                let _ = pixel;
                extent.0 = extent.0.min(x);
                extent.1 = extent.1.min(y);
                extent.2 = extent.2.max(x);
                extent.3 = extent.3.max(y);
            }
            extent
        };
        let high = bounds(&high);
        let low = bounds(&low);
        for (high, low) in [
            (high.0, low.0),
            (high.1, low.1),
            (high.2, low.2),
            (high.3, low.3),
        ] {
            assert!(
                (high as i32 - low as i32 * 2).abs() <= 2,
                "Document layout must remain invariant when raster resolution changes"
            );
        }
    }
}

#[cfg(test)]
mod stage_and_fill_tests {
    use super::*;
    use presenter_core::{StageBinding, StageSource};
    fn blank() -> Slide {
        let mut s = Slide::text("Background fill", "", "");
        s.width = 120.0;
        s.height = 80.0;
        s.background = [0, 0, 0, 255];
        s.objects[0].rect = presenter_core::Rect {
            x: 20.0,
            y: 20.0,
            width: 80.0,
            height: 40.0,
        };
        s
    }
    #[test]
    fn solid_object_background_is_under_text_and_rotates_with_the_object() {
        let mut s = blank();
        s.objects[0].fill = Some(ObjectFill::Solid {
            color: [255, 0, 0, 255],
        });
        s.objects[0].rotation = 90.0;
        let raster = Renderer::default().export_slide(&s, 120, 80).unwrap();
        assert_eq!(raster.get_pixel(60, 5).0, [255, 0, 0, 255]);
        assert_eq!(raster.get_pixel(20, 40).0, [0, 0, 0, 255]);
    }
    #[test]
    fn image_object_background_blends_opacity_and_missing_asset_fails_export() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("background.png");
        RgbaImage::from_pixel(2, 2, Rgba([0, 255, 0, 128]))
            .save(&path)
            .unwrap();
        let mut s = blank();
        s.objects[0].fill = Some(ObjectFill::Image {
            path: path.to_string_lossy().into_owned(),
            opacity: 0.5,
        });
        let raster = Renderer::default().export_slide(&s, 120, 80).unwrap();
        assert_eq!(raster.get_pixel(60, 40).0, [0, 64, 0, 255]);
        std::fs::remove_file(path).unwrap();
        assert!(Renderer::default().export_slide(&s, 120, 80).is_err());
    }
    #[test]
    fn exported_stage_snapshot_keeps_objects_above_it_in_native_order() {
        let mut stage = blank();
        stage.objects[0].rect = presenter_core::Rect {
            x: 0.0,
            y: 0.0,
            width: 120.0,
            height: 80.0,
        };
        let snapshot_id = stage.objects[0].id.clone();
        let mut foreground = stage.objects[0].clone();
        foreground.id = "foreground".into();
        foreground.rect = presenter_core::Rect {
            x: 50.0,
            y: 30.0,
            width: 20.0,
            height: 20.0,
        };
        foreground.content = ObjectContent::Shape {
            shape: ShapeKind::Rectangle,
            fill: [255, 0, 0, 255],
            stroke: [0; 4],
            stroke_width: 0.0,
        };
        stage.objects.push(foreground);
        let layout = StageLayout {
            id: "stage".into(),
            name: "Stage".into(),
            slide: stage,
            bindings: vec![StageBinding {
                object_id: snapshot_id,
                source: StageSource::SlideImage { next: false },
            }],
        };
        let mut current = blank();
        current.background = [0, 255, 0, 255];
        current.objects.clear();
        let live = LiveState {
            current: Some(current),
            ..Default::default()
        };
        let raster = Renderer::default()
            .export_stage(&layout, &live, StageClock::default(), 120, 80)
            .unwrap();
        assert_eq!(raster.get_pixel(10, 10).0, [0, 255, 0, 255]);
        assert_eq!(raster.get_pixel(60, 40).0, [255, 0, 0, 255]);
    }
    #[test]
    fn stage_screen_preview_is_clipped_and_preserves_stacking_without_static_fallback() {
        let mut slide = blank();
        slide.objects[0].rect.x = -10.;
        let mut top = slide.objects[0].clone();
        top.id = "top".into();
        top.content = ObjectContent::Shape {
            shape: ShapeKind::Rectangle,
            fill: [255, 0, 0, 255],
            stroke: [0; 4],
            stroke_width: 0.,
        };
        let id = slide.objects[0].id.clone();
        slide.objects.push(top);
        let layout = StageLayout {
            id: "stage".into(),
            name: "Stage".into(),
            slide,
            bindings: vec![StageBinding {
                object_id: id,
                source: StageSource::ScreenPreview {
                    output_id: "hall".into(),
                },
            }],
        };
        let live = LiveState::default();
        let clock = StageClock::default();
        let mut renderer = Renderer::default();
        assert!(matches!(
            renderer.export_stage(&layout, &live, clock, 120, 80),
            Err(RenderError::LiveScreenRequired)
        ));
        let context = egui::Context::default();
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::new(120., 80.));
        let mut result = context.run_ui(
            egui::RawInput {
                screen_rect: Some(canvas),
                ..Default::default()
            },
            |ui| {
                renderer.paint_stage_with_screens(
                    ui,
                    canvas,
                    &layout,
                    &live,
                    clock,
                    |_, sub, output_id| {
                        assert_eq!(output_id, "hall");
                        assert_eq!(sub.clip_rect(), sub.max_rect().intersect(canvas));
                        sub.painter()
                            .rect_filled(sub.max_rect(), 0., Color32::GREEN);
                    },
                );
            },
        );
        result.textures_delta.clear();
        let painted = result
            .shapes
            .iter()
            .position(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.fill == Color32::GREEN))
            .unwrap();
        assert!(painted > 0 && painted + 1 < result.shapes.len());
        assert!(
            result.shapes[painted + 1..]
                .iter()
                .any(|s| !matches!(s.shape, egui::Shape::Noop))
        );
    }

    #[test]
    fn stage_audio_and_capture_pixels_refresh_and_clear_in_the_same_renderer() {
        let mut slide = Slide::text("Status", "", "");
        slide.background = [0, 0, 0, 255];
        slide.objects[0].rect = presenter_core::Rect {
            x: 0.,
            y: 0.,
            width: 960.,
            height: 1080.,
        };
        let mut status = slide.objects[0].clone();
        status.id = "capture".into();
        status.rect.x = 960.;
        slide.objects.push(status);
        let layout = StageLayout {
            id: "stage".into(),
            name: "Stage".into(),
            bindings: vec![
                StageBinding {
                    object_id: slide.objects[0].id.clone(),
                    source: StageSource::AudioRemaining,
                },
                StageBinding {
                    object_id: slide.objects[1].id.clone(),
                    source: StageSource::CaptureStatus,
                },
            ],
            slide,
        };
        let mut renderer = Renderer::default();
        let mut export = |live: &LiveState| {
            renderer
                .export_stage(&layout, live, StageClock::default(), 640, 360)
                .unwrap()
        };
        let mut live = LiveState::default();
        let idle = export(&live);
        live.audio_remaining_seconds = Some(122);
        live.capture_status = "Запись".into();
        let active = export(&live);
        for x in [0, 320] {
            assert!(
                image::imageops::crop_imm(&idle, x, 0, 320, 360).to_image()
                    != image::imageops::crop_imm(&active, x, 0, 320, 360).to_image()
            );
        }
        assert!(export(&LiveState::default()) == idle);
    }

    #[test]
    fn gpu_stage_composes_dynamic_text_and_slide_snapshots_through_shared_renderer() {
        let mut s = blank();
        s.objects[0].rect = presenter_core::Rect {
            x: 0.0,
            y: 0.0,
            width: 60.0,
            height: 80.0,
        };
        let mut snapshot = s.objects[0].clone();
        snapshot.id = "snapshot".into();
        snapshot.rect.x = 60.0;
        snapshot.fill = Some(ObjectFill::Solid {
            color: [90, 40, 30, 255],
        });
        s.objects.push(snapshot);
        let layout = StageLayout {
            id: "layout".into(),
            name: "Live Stage".into(),
            bindings: vec![
                StageBinding {
                    object_id: s.objects[0].id.clone(),
                    source: StageSource::StageMessage,
                },
                StageBinding {
                    object_id: "snapshot".into(),
                    source: StageSource::SlideImage { next: false },
                },
            ],
            slide: s,
        };
        layout.validate().unwrap();
        let live = LiveState {
            current: Some(Slide::text("Current", "Live lyrics", "")),
            stage_message: "Message".into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut renderer = Renderer::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                ..Default::default()
            },
            |ui| {
                let canvas =
                    renderer.paint_stage(ui, ui.max_rect(), &layout, &live, StageClock::default());
                assert!(canvas.is_positive());
            },
        );
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();
        assert!(renderer.take_errors().is_empty());
    }
}

#[cfg(test)]
mod builtin_stage_pixel_tests {
    use super::*;
    #[test]
    fn builtin_stage_export_contains_two_distinct_slide_frames_and_message_banner() {
        let mut current = Slide::text("Current", "", "");
        current.background = [255, 0, 0, 255];
        current.objects.clear();
        let mut next = current.clone();
        next.id = "next".into();
        next.background = [0, 255, 0, 255];
        let live = LiveState {
            current: Some(current),
            next: Some(next),
            stage_message: "Attention".into(),
            ..Default::default()
        };
        let layout = presenter_core::built_in_stage_layout(&live);
        let image = Renderer::default()
            .export_stage(
                &layout,
                &live,
                StageClock {
                    hour24: 12,
                    minute: 34,
                    second: 56,
                },
                960,
                540,
            )
            .unwrap();
        assert_eq!(image.get_pixel(100, 150).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(700, 150).0, [0, 255, 0, 255]);
        assert_eq!(image.get_pixel(25, 460).0, [112, 20, 30, 255]);
        assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }
}

#[cfg(test)]
mod fitted_surface_consistency_tests {
    use super::*;
    #[test]
    fn gpu_texture_and_cpu_export_have_identical_fitted_glyph_geometry() {
        let mut slide = Slide::text("Fit", "First line\nТретья строка\nFinal line", "");
        slide.width = 400.0;
        slide.height = 100.0;
        slide.background = [0; 4];
        slide.objects[0].rect = presenter_core::Rect {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 100.0,
        };
        let ObjectContent::Text { text } = &mut slide.objects[0].content else {
            panic!()
        };
        text.font_size = 300.0;
        text.fit = presenter_core::TextFit::Down;
        let mut renderer = Renderer::default();
        let cpu = renderer.export_slide(&slide, 400, 100).unwrap();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 100.0))),
                ..Default::default()
            },
            |ui| {
                renderer.paint_slide(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 100.0)),
                    &slide,
                    &Default::default(),
                );
            },
        );
        let gpu = output
            .textures_delta
            .set
            .values()
            .flat_map(|deltas| deltas.iter())
            .find_map(|delta| match &delta.image {
                egui::ImageData::Color(image) if image.size == [400, 100] => Some(image),
                _ => None,
            })
            .expect("glyph texture");
        assert_eq!(
            gpu.pixels.iter().map(|p| p.a()).collect::<Vec<_>>(),
            cpu.pixels().map(|p| p[3]).collect::<Vec<_>>()
        );
        output.textures_delta.clear();
    }
}
