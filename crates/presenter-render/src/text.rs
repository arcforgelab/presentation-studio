use image::{Pixel, Rgba, RgbaImage};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, Layout,
    LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
};
use presenter_core::{RichText, TextAlign, TextCapitalization, TextFit, TextVerticalAlign};
use std::borrow::Cow;
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    zeno::{Format, Vector},
};

/// Measurements always use document coordinates; the raster resolution never changes wrapping.
/// Width and height include the text box's insets, while line ranges describe its shaped text.
#[derive(Debug, Clone, PartialEq)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub line_ranges: Vec<std::ops::Range<usize>>,
    pub glyph_count: usize,
    /// Font multiplier chosen in document coordinates; raster resolution does not affect it.
    pub font_scale: f32,
}

pub(crate) struct TextEngine {
    fonts: FontContext,
    layout: LayoutContext<[u8; 4]>,
    scale: ScaleContext,
    family_names: Vec<String>,
}

impl Default for TextEngine {
    fn default() -> Self {
        let mut fonts = FontContext::new();
        // These local fonts make the initial RU/EN installation independent of network access.
        // Additional installed families remain available for imported and user-authored slides.
        for bytes in [
            include_bytes!("../assets/DejaVuSans.ttf").as_slice(),
            include_bytes!("../assets/DejaVuSans-Bold.ttf").as_slice(),
            include_bytes!("../assets/DejaVuSans-Oblique.ttf").as_slice(),
            include_bytes!("../assets/DejaVuSans-BoldOblique.ttf").as_slice(),
        ] {
            fonts.collection.register_fonts(
                parley::fontique::Blob::new(std::sync::Arc::new(bytes.to_vec())),
                None,
            );
        }
        Self {
            fonts,
            layout: LayoutContext::new(),
            scale: ScaleContext::new(),
            family_names: Vec::new(),
        }
    }
}

impl TextEngine {
    pub fn register_font(&mut self, bytes: std::sync::Arc<Vec<u8>>) -> bool {
        self.family_names.clear();
        !self
            .fonts
            .collection
            .register_fonts(parley::fontique::Blob::new(bytes), None)
            .is_empty()
    }

    pub fn families(&mut self) -> &[String] {
        if self.family_names.is_empty() {
            self.family_names = self
                .fonts
                .collection
                .family_names()
                .map(str::to_owned)
                .collect();
            self.family_names.sort_by_cached_key(|s| s.to_lowercase());
            self.family_names.dedup();
        }
        &self.family_names
    }
    fn layout(
        &mut self,
        text: &RichText,
        width: f32,
        display: &DisplayText<'_>,
    ) -> Layout<[u8; 4]> {
        // Disabling pixel quantization is essential: a thumbnail must wrap exactly like Audience.
        let mut builder = self
            .layout
            .ranged_builder(&mut self.fonts, &display.text, 1.0, false);
        builder.push_default(FontFamily::from(text.font_family.as_str()));
        builder.push_default(StyleProperty::FontSize(valid_size(text.font_size)));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(if text.bold {
            700.0
        } else {
            400.0
        })));
        builder.push_default(StyleProperty::FontStyle(if text.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        }));
        builder.push_default(StyleProperty::Brush(text.color));
        builder.push_default(StyleProperty::LetterSpacing(
            text.effects.tracking.clamp(-1024., 4096.),
        ));
        builder.push_default(LineHeight::FontSizeRelative(
            if text.line_height.is_finite() {
                text.line_height.clamp(0.1, 10.0)
            } else {
                1.2
            },
        ));
        for span in &text.spans {
            if span.start >= span.end
                || span.end > text.text.len()
                || !text.text.is_char_boundary(span.start)
                || !text.text.is_char_boundary(span.end)
            {
                continue;
            }
            let range = display.source_to_display(span.start)..display.source_to_display(span.end);
            if range.is_empty() {
                continue;
            }
            if let Some(color) = span.color {
                builder.push(StyleProperty::Brush(color), range.clone());
            }
            if let Some(size) = span.font_size {
                builder.push(StyleProperty::FontSize(valid_size(size)), range.clone());
            }
            if let Some(bold) = span.bold {
                builder.push(
                    StyleProperty::FontWeight(FontWeight::new(if bold { 700.0 } else { 400.0 })),
                    range.clone(),
                );
            }
            if let Some(italic) = span.italic {
                builder.push(
                    StyleProperty::FontStyle(if italic {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    }),
                    range,
                );
            }
        }
        let mut layout = builder.build(&display.text);
        layout.break_all_lines(Some(width.max(1.0)));
        layout.align(
            match text.align {
                TextAlign::Left => Alignment::Start,
                TextAlign::Center => Alignment::Center,
                TextAlign::Right => Alignment::End,
                TextAlign::Justify => Alignment::Justify,
            },
            AlignmentOptions::default(),
        );
        layout
    }

    fn fitted_layout(
        &mut self,
        text: &RichText,
        width: f32,
        height: f32,
        display: &DisplayText<'_>,
    ) -> (Layout<[u8; 4]>, f32) {
        let original = self.layout(text, width, display);
        if text.fit == TextFit::None
            || text.text.is_empty()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return (original, 1.0);
        }
        let fits = |layout: &Layout<[u8; 4]>| {
            // Parley lets trailing spaces hang past the wrap boundary. Counting
            // their advance makes otherwise fitting lines fail at arbitrary
            // scales and can shrink an entire parallel Bible column.
            layout.height() <= height + 0.001 && layout.width() <= width + 0.001
        };
        let original_fits = fits(&original);
        if (text.fit == TextFit::Down && original_fits)
            || (text.fit == TextFit::Up && !original_fits)
        {
            return (original, 1.0);
        }
        let mut minimum = 0.1 / valid_size(text.font_size);
        let mut maximum = 4096.0 / valid_size(text.font_size);
        for span in &text.spans {
            if let Some(size) = span.font_size {
                minimum = minimum.max(0.1 / valid_size(size));
                maximum = maximum.min(4096.0 / valid_size(size));
            }
        }
        let (mut low, mut high) = if original_fits {
            (1.0, maximum.max(1.0))
        } else {
            (minimum.min(1.0), 1.0)
        };
        if text.fit == TextFit::Down {
            high = high.min(1.0);
        }
        if text.fit == TextFit::Up {
            low = low.max(1.0);
        }
        let mut scaled = scaled_text(text, low);
        let mut best = self.layout(&scaled, width, display);
        if !fits(&best) {
            return (best, low);
        }
        // A fixed upper bound keeps adversarial content from causing an unbounded
        // search. Every candidate reshapes/reflows glyphs at the real font metrics.
        for _ in 0..18 {
            let candidate = (low + high) * 0.5;
            scaled = scaled_text(text, candidate);
            let layout = self.layout(&scaled, width, display);
            if fits(&layout) {
                low = candidate;
                best = layout;
            } else {
                high = candidate;
            }
        }
        (best, low)
    }
    pub fn measure_fitted(&mut self, text: &RichText, width: f32, height: f32) -> TextMetrics {
        let area = TextArea::new(text, width, height);
        if area.is_empty() {
            return empty_metrics();
        }
        let display = DisplayText::new(text);
        let (layout, scale) = self.fitted_layout(text, area.width, area.height, &display);
        let mut result = metrics(&layout);
        display.map_line_ranges(&mut result);
        result.width += area.horizontal_insets;
        result.height += area.vertical_insets;
        result.font_scale = scale;
        result
    }
    pub fn measure(&mut self, text: &RichText, width: f32) -> TextMetrics {
        let area = TextArea::new(text, width, f32::MAX);
        if area.is_empty() {
            return empty_metrics();
        }
        let display = DisplayText::new(text);
        let layout = self.layout(text, area.width, &display);
        let mut result = metrics(&layout);
        display.map_line_ranges(&mut result);
        result.width += area.horizontal_insets;
        result.height += area.vertical_insets;
        result
    }

    pub fn rasterize(&mut self, text: &RichText, width: f32, height: f32, scale: f32) -> RgbaImage {
        let mut scale = if scale.is_finite() {
            scale.clamp(0.01, 4.0)
        } else {
            1.0
        };
        // Imported oversized objects must not turn a thumbnail into an unbounded allocation.
        scale = scale
            .min(8192.0 / width.max(1.0))
            .min(8192.0 / height.max(1.0));
        let pixels = (width * scale).max(1.0) * (height * scale).max(1.0);
        if pixels > 16_777_216.0 {
            scale *= (16_777_216.0 / pixels).sqrt();
        }
        let pixel_width = (width * scale).ceil().clamp(1.0, 8192.0) as u32;
        let pixel_height = (height * scale).ceil().clamp(1.0, 8192.0) as u32;
        let mut image = RgbaImage::new(pixel_width, pixel_height);
        let area = TextArea::new(text, width, height);
        if text.text.is_empty() || area.is_empty() {
            return image;
        }
        let display = DisplayText::new(text);
        let (layout, _) = self.fitted_layout(text, area.width, area.height, &display);
        let unused_height = (area.height - layout.height()).max(0.0);
        let y_offset = area.top
            + match text.vertical_align {
                TextVerticalAlign::Top => 0.0,
                TextVerticalAlign::Middle => unused_height * 0.5,
                TextVerticalAlign::Bottom => unused_height,
            };
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                    continue;
                };
                let run = glyph_run.run();
                let font = run.font();
                let Some(font_ref) = FontRef::from_index(font.data.as_ref(), font.index as usize)
                else {
                    continue;
                };
                let mut scaler = self
                    .scale
                    .builder(font_ref)
                    .size(run.font_size() * scale)
                    .hint(false)
                    .normalized_coords(run.normalized_coords().iter().map(|coord| coord.to_bits()))
                    .build();
                let brush = glyph_run.style().brush;
                if text.effects.underline || text.effects.strikethrough {
                    let left = ((area.left + glyph_run.offset()) * scale).max(0.) as u32;
                    let right = (((area.left + glyph_run.offset() + glyph_run.advance()) * scale)
                        .ceil() as u32)
                        .min(image.width());
                    for (enabled, offset) in [
                        (text.effects.underline, 0.105),
                        (text.effects.strikethrough, -0.29),
                    ] {
                        if !enabled {
                            continue;
                        }
                        let top = ((glyph_run.baseline() + y_offset + offset * run.font_size())
                            * scale)
                            .round() as i64;
                        let thickness =
                            (run.font_size() * scale / 18.).round().clamp(1., 256.) as i64;
                        for y in top.max(0)..(top + thickness).min(image.height() as i64) {
                            for x in left..right {
                                image.get_pixel_mut(x, y as u32).blend(&Rgba(brush));
                            }
                        }
                    }
                }
                let mut run_x = glyph_run.offset();
                for glyph in glyph_run.glyphs() {
                    let x = (area.left + run_x + glyph.x) * scale;
                    let y = (glyph_run.baseline() + glyph.y + y_offset) * scale;
                    run_x += glyph.advance;
                    let Some(rendered) = Render::new(&[
                        Source::ColorOutline(0),
                        Source::ColorBitmap(StrikeWith::BestFit),
                        Source::Outline,
                    ])
                    .format(Format::Alpha)
                    .offset(Vector::new(x.fract(), y.fract()))
                    .render(&mut scaler, glyph.id as u16) else {
                        continue;
                    };
                    let left = x.floor() as i64 + i64::from(rendered.placement.left);
                    let top = y.floor() as i64 - i64::from(rendered.placement.top);
                    for py in 0..rendered.placement.height {
                        for px in 0..rendered.placement.width {
                            let target_x = left + i64::from(px);
                            let target_y = top + i64::from(py);
                            if target_x < 0
                                || target_y < 0
                                || target_x >= i64::from(pixel_width)
                                || target_y >= i64::from(pixel_height)
                                || (target_x as f32 + 0.5) < area.left * scale
                                || (target_x as f32 + 0.5) >= (area.left + area.width) * scale
                                || (target_y as f32 + 0.5) < area.top * scale
                                || (target_y as f32 + 0.5) >= (area.top + area.height) * scale
                            {
                                continue;
                            }
                            let index = (py * rendered.placement.width + px) as usize;
                            let source = match rendered.content {
                                Content::Mask => Rgba([
                                    brush[0],
                                    brush[1],
                                    brush[2],
                                    multiply(rendered.data[index], brush[3]),
                                ]),
                                Content::Color => {
                                    let offset = index * 4;
                                    let data = &rendered.data[offset..offset + 4];
                                    Rgba([data[0], data[1], data[2], multiply(data[3], brush[3])])
                                }
                                Content::SubpixelMask => {
                                    let offset = index * 4;
                                    Rgba([
                                        brush[0],
                                        brush[1],
                                        brush[2],
                                        multiply(
                                            rendered.data[offset..offset + 3]
                                                .iter()
                                                .copied()
                                                .max()
                                                .unwrap_or(0),
                                            brush[3],
                                        ),
                                    ])
                                }
                            };
                            image
                                .get_pixel_mut(target_x as u32, target_y as u32)
                                .blend(&source);
                        }
                    }
                }
            }
        }
        super::text_effects::composite(&mut image, &text.effects, scale);
        image
    }
}

/// Unicode casing may expand a character (ß→SS) or change its UTF-8 width
/// (ı→I). Store only those exceptional ranges; ordinary Latin and Cyrillic case
/// changes need no per-character mapping allocation. Reuse this projection for
/// every font-fit candidate, retaining the original editable string and spans.
struct DisplayText<'a> {
    text: Cow<'a, str>,
    changes: Vec<CaseChange>,
}
struct CaseChange {
    source_start: usize,
    source_end: usize,
    display_start: usize,
    display_end: usize,
}
impl<'a> DisplayText<'a> {
    fn new(text: &'a RichText) -> Self {
        use presenter_core::LineTransform;
        if text.capitalization == TextCapitalization::None
            && text.effects.transform == LineTransform::None
        {
            return Self {
                text: Cow::Borrowed(&text.text),
                changes: vec![],
            };
        }
        let mut display = String::with_capacity(text.text.len());
        let mut changes = Vec::new();
        use unicode_segmentation::UnicodeSegmentation;
        let mut start_word = true;
        let mut prev_space = false;
        let mut next_cluster = text.text.grapheme_indices(true).peekable();
        for (source_start, character) in text.text.char_indices() {
            let display_start = display.len();
            let cluster = next_cluster.next_if(|(i, _)| *i == source_start).is_some();
            let upper = match text.capitalization {
                TextCapitalization::None => false,
                TextCapitalization::AllCaps => true,
                TextCapitalization::TitleCase | TextCapitalization::StartCase => start_word,
            };
            match text.effects.transform {
                LineTransform::WordPerLine if character.is_whitespace() => {
                    if !prev_space {
                        display.push('\n');
                    }
                }
                LineTransform::SingleLine if matches!(character, '\n' | '\r') => display.push(' '),
                LineTransform::Replace if character == '\n' => {
                    // Bound expansion independently of the input's newline count.
                    if display.len() < text.text.len().saturating_add(1024 * 1024) {
                        display.push_str(&text.effects.delimiter);
                    } else {
                        display.push(' ');
                    }
                }
                _ => {
                    if cluster
                        && source_start != 0
                        && text.effects.transform == LineTransform::CharacterPerLine
                        && !character.is_whitespace()
                        && !prev_space
                    {
                        display.push('\n');
                    }
                    if upper {
                        display.extend(character.to_uppercase());
                    } else if text.capitalization == TextCapitalization::TitleCase {
                        display.extend(character.to_lowercase());
                    } else {
                        display.push(character);
                    }
                }
            }
            prev_space = character.is_whitespace();
            start_word = prev_space || matches!(character, '-' | '–' | '—');
            if display.len() - display_start != character.len_utf8()
                || display[display_start..].chars().count() != 1
            {
                changes.push(CaseChange {
                    source_start,
                    source_end: source_start + character.len_utf8(),
                    display_start,
                    display_end: display.len(),
                });
            }
        }
        Self {
            text: Cow::Owned(display),
            changes,
        }
    }
    fn source_to_display(&self, source: usize) -> usize {
        let complete = self
            .changes
            .partition_point(|change| change.source_end <= source);
        if complete == 0 {
            source
        } else {
            let previous = &self.changes[complete - 1];
            previous.display_end + (source - previous.source_end)
        }
    }
    fn display_to_source(&self, display: usize, end: bool) -> usize {
        let complete = self
            .changes
            .partition_point(|change| change.display_end <= display);
        if let Some(change) = self.changes.get(complete)
            && display > change.display_start
            && display < change.display_end
        {
            return if end {
                change.source_end
            } else {
                change.source_start
            };
        }
        if complete == 0 {
            display
        } else {
            let previous = &self.changes[complete - 1];
            previous.source_end + (display - previous.display_end)
        }
    }
    fn map_line_ranges(&self, result: &mut TextMetrics) {
        for range in &mut result.line_ranges {
            *range =
                self.display_to_source(range.start, false)..self.display_to_source(range.end, true);
        }
    }
}

/// Insets belong to the unrotated document text box. Glyph shaping, fitting and
/// clipping therefore agree before the completed raster is rotated by the renderer.
struct TextArea {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    horizontal_insets: f32,
    vertical_insets: f32,
}
impl TextArea {
    fn new(text: &RichText, width: f32, height: f32) -> Self {
        let inset = |value: f32| {
            if value.is_finite() {
                value.clamp(0.0, 32768.0)
            } else {
                0.0
            }
        };
        let left = inset(text.insets.left);
        let top = inset(text.insets.top);
        let horizontal_insets = left + inset(text.insets.right);
        let vertical_insets = top + inset(text.insets.bottom);
        Self {
            left,
            top,
            width: (width - horizontal_insets).max(0.0),
            height: (height - vertical_insets).max(0.0),
            horizontal_insets,
            vertical_insets,
        }
    }
    fn is_empty(&self) -> bool {
        !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
    }
}
fn empty_metrics() -> TextMetrics {
    TextMetrics {
        width: 0.0,
        height: 0.0,
        line_ranges: vec![],
        glyph_count: 0,
        font_scale: 1.0,
    }
}

fn metrics(layout: &Layout<[u8; 4]>) -> TextMetrics {
    TextMetrics {
        width: layout.width(),
        height: layout.height(),
        line_ranges: layout.lines().map(|line| line.text_range()).collect(),
        font_scale: 1.0,
        glyph_count: layout
            .lines()
            .flat_map(|line| line.items())
            .map(|item| match item {
                PositionedLayoutItem::GlyphRun(run) => run.glyphs().count(),
                _ => 0,
            })
            .sum(),
    }
}
fn scaled_text(text: &RichText, factor: f32) -> RichText {
    let mut scaled = text.clone();
    scaled.fit = TextFit::None;
    scaled.font_size = valid_size(text.font_size) * factor;
    for span in &mut scaled.spans {
        if let Some(size) = span.font_size {
            span.font_size = Some(valid_size(size) * factor);
        }
    }
    scaled
}
fn valid_size(size: f32) -> f32 {
    if size.is_finite() {
        size.clamp(0.1, 4096.0)
    } else {
        76.0
    }
}
fn multiply(a: u8, b: u8) -> u8 {
    ((u16::from(a) * u16::from(b) + 127) / 255) as u8
}

#[cfg(test)]
mod fitting_tests {
    use super::*;
    use presenter_core::TextInsets;

    #[test]
    fn unicode_uppercase_keeps_original_utf8_style_ranges_and_source_text() {
        let mut engine = TextEngine::default();
        let text = RichText {
            text: "aıßﬃя".into(),
            capitalization: TextCapitalization::AllCaps,
            font_size: 60.0,
            fit: TextFit::Down,
            spans: vec![presenter_core::TextSpan {
                start: 3,
                end: 8,
                color: Some([255, 0, 0, 255]),
                font_size: Some(70.0),
                bold: Some(true),
                italic: None,
            }],
            ..Default::default()
        };
        let original = text.clone();
        let display = DisplayText::new(&text);
        assert_eq!(display.text, "AISSFFIЯ");
        for (source, expected) in [(0, 0), (1, 1), (3, 2), (5, 4), (8, 7), (10, 9)] {
            assert_eq!(display.source_to_display(source), expected);
        }
        assert_eq!(display.display_to_source(3, false), 3);
        assert_eq!(display.display_to_source(3, true), 5);
        let mut explicit = text.clone();
        explicit.text = display.text.into_owned();
        explicit.capitalization = TextCapitalization::None;
        explicit.spans[0].start = 2;
        explicit.spans[0].end = 7;
        let actual = engine.rasterize(&text, 260.0, 80.0, 1.0);
        let expected = engine.rasterize(&explicit, 260.0, 80.0, 1.0);
        assert_eq!(
            actual, expected,
            "Cased glyphs must retain the intended span's formatting"
        );
        assert!(
            actual
                .pixels()
                .any(|pixel| pixel[0] > 200 && pixel[1] == 0 && pixel[3] > 0)
        );
        let natural = engine.measure(&text, 2000.0);
        assert_eq!(natural.line_ranges, vec![0..text.text.len()]);
        let mut spaced = text.clone();
        spaced.text.push_str("\naıßﬃя");
        let narrow = engine.measure(&spaced, 20.0);
        assert!(narrow.line_ranges.len() > 1);
        assert!(narrow.line_ranges.iter().all(|range| {
            range.start <= range.end
                && spaced.text.is_char_boundary(range.start)
                && spaced.text.is_char_boundary(range.end)
        }));
        assert_eq!(text, original);
    }

    #[test]
    fn ordinary_latin_and_cyrillic_casing_needs_no_boundary_map() {
        let text = RichText {
            text: "Hello, мир! A\u{301} б\nпесня".into(),
            capitalization: TextCapitalization::AllCaps,
            ..Default::default()
        };
        let display = DisplayText::new(&text);
        assert_eq!(display.text, "HELLO, МИР! A\u{301} Б\nПЕСНЯ");
        assert!(display.changes.is_empty());
        let mut engine = TextEngine::default();
        let cased = engine.measure_fitted(&text, 400.0, 100.0);
        let mut explicit = text.clone();
        explicit.text = display.text.into_owned();
        explicit.capitalization = TextCapitalization::None;
        assert_eq!(cased, engine.measure_fitted(&explicit, 400.0, 100.0));
    }

    fn ink_bounds(image: &RgbaImage) -> (u32, u32, u32, u32) {
        let mut bounds = (image.width(), image.height(), 0, 0);
        let mut found = false;
        for (x, y, pixel) in image.enumerate_pixels().filter(|(_, _, p)| p[3] > 16) {
            let _ = pixel;
            found = true;
            bounds.0 = bounds.0.min(x);
            bounds.1 = bounds.1.min(y);
            bounds.2 = bounds.2.max(x);
            bounds.3 = bounds.3.max(y);
        }
        assert!(found, "Expected actual shaped glyph pixels");
        bounds
    }

    #[test]
    fn vertical_alignment_and_asymmetric_insets_place_and_clip_actual_ink() {
        let mut engine = TextEngine::default();
        let mut text = RichText {
            text: "HМ".into(),
            font_size: 24.0,
            align: TextAlign::Left,
            vertical_align: TextVerticalAlign::Top,
            insets: TextInsets {
                top: 7.0,
                right: 13.0,
                bottom: 17.0,
                left: 11.0,
            },
            ..Default::default()
        };
        let top = ink_bounds(&engine.rasterize(&text, 180.0, 120.0, 1.0));
        text.vertical_align = TextVerticalAlign::Middle;
        let middle = ink_bounds(&engine.rasterize(&text, 180.0, 120.0, 1.0));
        text.vertical_align = TextVerticalAlign::Bottom;
        let bottom = ink_bounds(&engine.rasterize(&text, 180.0, 120.0, 1.0));
        assert_eq!(top.0, middle.0);
        assert_eq!(top.0, bottom.0);
        assert!(top.1 < middle.1 && middle.1 < bottom.1);
        assert!(
            // Subpixel glyph masks can move their first pixel above the alpha
            // threshold by one pixel independently at each placement.
            ((middle.1 - top.1) as i32 * 2 - (bottom.1 - top.1) as i32).abs() <= 4,
            "top={top:?}; middle={middle:?}; bottom={bottom:?}"
        );
        for bounds in [top, middle, bottom] {
            assert!(bounds.0 >= 11 && bounds.2 < 167);
            assert!(bounds.1 >= 7 && bounds.3 < 103);
        }
        let thumbnail = ink_bounds(&engine.rasterize(&text, 180.0, 120.0, 0.5));
        assert!((thumbnail.0 as i32 * 2 - bottom.0 as i32).abs() <= 2);
        assert!((thumbnail.1 as i32 * 2 - bottom.1 as i32).abs() <= 2);
    }

    #[test]
    fn insets_change_wrapping_and_font_fit_uses_the_remaining_content_area() {
        let mut engine = TextEngine::default();
        let base = RichText {
            text: "One two three four five six".into(),
            font_size: 40.0,
            fit: TextFit::Down,
            ..Default::default()
        };
        let mut inset = base.clone();
        inset.insets = TextInsets {
            left: 40.0,
            right: 60.0,
            top: 10.0,
            bottom: 30.0,
        };
        assert!(
            engine.measure(&inset, 300.0).line_ranges.len()
                > engine.measure(&base, 300.0).line_ranges.len()
        );
        let expected = engine.measure_fitted(&base, 200.0, 70.0);
        let actual = engine.measure_fitted(&inset, 300.0, 110.0);
        assert_eq!(actual.font_scale, expected.font_scale);
        assert_eq!(actual.line_ranges, expected.line_ranges);
        assert_eq!(actual.glyph_count, expected.glyph_count);
        assert!((actual.height - expected.height - 40.0).abs() < 0.001);
        assert!((actual.width - expected.width - 100.0).abs() < 0.001);
        assert!(actual.height <= 110.01);
        assert!(actual.font_scale < 1.0);
        assert_eq!(inset.font_size, 40.0);
    }

    #[test]
    fn exhausted_content_rect_is_transparent_and_out_of_range_insets_are_bounded() {
        let mut engine = TextEngine::default();
        let mut text = RichText {
            text: "Too much inset".into(),
            fit: TextFit::UpDown,
            insets: TextInsets {
                left: 80.0,
                right: 80.0,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(
            engine
                .rasterize(&text, 120.0, 80.0, 1.0)
                .pixels()
                .all(|p| p[3] == 0)
        );
        assert_eq!(engine.measure_fitted(&text, 120.0, 80.0), empty_metrics());
        text.insets.left = f32::NAN;
        text.insets.right = -100.0;
        let image = engine.rasterize(&text, 120.0, 80.0, 1.0);
        assert!(image.pixels().any(|p| p[3] > 0));
        text.insets.top = f32::MAX;
        assert!(
            engine
                .rasterize(&text, 120.0, 80.0, 1.0)
                .pixels()
                .all(|p| p[3] == 0)
        );
    }

    #[test]
    fn wrapping_spaces_do_not_shrink_text_that_visibly_fits_a_column() {
        let mut engine = TextEngine::default();
        let text = RichText {
            text: "Kitob O‘qish uchun tanlangan kichik matn. ".repeat(4),
            font_size: 44.,
            fit: TextFit::Down,
            align: TextAlign::Left,
            ..Default::default()
        };
        for width in (420..580).step_by(4) {
            let w = width as f32;
            let natural = engine.measure(&text, w);
            let fitted = engine.measure_fitted(&text, w, natural.height + 1.);
            assert!(natural.width <= w + 0.001);
            assert_eq!(fitted.font_scale, 1., "width {width}");
        }
    }

    #[test]
    fn down_fit_reshapes_full_multiline_text_without_changing_source_font() {
        let mut engine = TextEngine::default();
        let text = RichText {
            text: "Текущий слайд\nДлинная вторая строка\nТретья строка".into(),
            font_size: 300.0,
            fit: TextFit::Down,
            ..Default::default()
        };
        let natural = engine.measure(&text, 1840.0);
        let fitted = engine.measure_fitted(&text, 1840.0, 320.0);
        assert!(natural.height > 320.0);
        assert!(fitted.height <= 320.01);
        assert!(fitted.font_scale < 1.0);
        assert_eq!(fitted.glyph_count, natural.glyph_count);
        assert_eq!(text.font_size, 300.0);
        let original = engine.rasterize(&text, 1840.0, 320.0, 1.0);
        let thumbnail = engine.rasterize(&text, 1840.0, 320.0, 0.25);
        assert!(original.pixels().any(|p| p[3] > 0));
        assert!(thumbnail.pixels().any(|p| p[3] > 0));
        let again = engine.measure_fitted(&text, 1840.0, 320.0);
        assert_eq!(fitted, again);
    }
    #[test]
    fn fit_modes_respect_direction_and_bound_span_font_sizes() {
        let mut engine = TextEngine::default();
        let base = RichText {
            text: "Fit".into(),
            font_size: 24.0,
            fit: TextFit::Down,
            ..Default::default()
        };
        assert_eq!(engine.measure_fitted(&base, 800.0, 300.0).font_scale, 1.0);
        let mut up = base.clone();
        up.fit = TextFit::Up;
        assert!(engine.measure_fitted(&up, 800.0, 300.0).font_scale > 1.0);
        let mut large = base;
        large.font_size = 300.0;
        large.fit = TextFit::Up;
        assert_eq!(engine.measure_fitted(&large, 100.0, 40.0).font_scale, 1.0);
        large.fit = TextFit::UpDown;
        assert!(engine.measure_fitted(&large, 100.0, 40.0).font_scale < 1.0);
        large.spans.push(presenter_core::TextSpan {
            start: 0,
            end: 3,
            font_size: Some(4096.0),
            color: None,
            bold: None,
            italic: None,
        });
        let fitted = engine.measure_fitted(&large, 100.0, 40.0);
        assert!(fitted.font_scale > 0.0);
        assert!(fitted.height <= 40.01);
    }
}
