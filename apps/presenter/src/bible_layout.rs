//! A single composition path for the chapter preview, slide grid, Take and Save.
//! Scripture remains in the edition. Only typography and object bindings are preferences.
use super::*;
use presenter_core::{Rect as BoxRect, RichText as Text};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Preset {
    #[default]
    Clear,
    Midnight,
    Paper,
    LowerThird,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Block {
    pub object: Option<String>,
    pub rect: Option<BoxRect>,
    pub text: Option<Text>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PassageLook {
    pub numbers: bool,
    pub split: bool,
    pub translation: bool,
    pub preserve_color: bool,
    pub reference: u8,

    // Original operator-layout.json keys are retained for existing installations.
    pub verse_layout: Option<String>,
    pub reference_layout: Option<String>,
    pub preset: Preset,
    pub background: Option<Color>,
    pub blocks: [Block; 3],
    pub separate_translation: bool,
    pub number_color: Option<Color>,
    pub number_scale: f32,
    pub number_bold: bool,
}
impl Default for PassageLook {
    fn default() -> Self {
        Self {
            numbers: false,
            split: false,
            translation: false,
            preserve_color: false,
            reference: 2,
            verse_layout: None,
            reference_layout: None,
            preset: Preset::Clear,
            background: None,
            blocks: Default::default(),
            separate_translation: false,
            number_color: None,
            number_scale: 1.,
            number_bold: false,
        }
    }
}
impl PassageLook {
    pub fn choose_template(&mut self, id: Option<String>) {
        *self = Self {
            verse_layout: id,
            split: self.split,
            numbers: self.numbers,
            translation: self.translation,
            reference: self.reference,
            preserve_color: self.preserve_color,
            ..Default::default()
        };
    }
}

#[derive(Clone)]
pub(super) struct Mark {
    pub reference: String,
    pub range: Range<usize>,
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
}

pub(super) fn text_of(object: &SlideObject) -> &Text {
    match &object.content {
        ObjectContent::Text { text } => text,
        _ => unreachable!("only text objects can be assigned scripture"),
    }
}
fn text_mut(object: &mut SlideObject) -> &mut Text {
    match &mut object.content {
        ObjectContent::Text { text } => text,
        _ => unreachable!("only text objects can be assigned scripture"),
    }
}

pub(super) struct PageLayout {
    base: Slide,
    pub blocks: [SlideObject; 3],
}

fn preset_block(preset: Preset, role: usize, separate: bool) -> SlideObject {
    let mut o = Slide::text("", "", "").objects.remove(0);
    let lower = preset == Preset::LowerThird;
    o.name = ["Verse", "Reference", "Translation"][role].into();
    o.rect = match (role, lower) {
        (0, false) => BoxRect {
            x: 116.,
            y: 96.,
            width: 1688.,
            height: 782.,
        },
        (0, true) => BoxRect {
            x: 92.,
            y: 701.,
            width: 1736.,
            height: 238.,
        },
        (1, _) => BoxRect {
            x: if separate { 840. } else { 100. },
            y: if lower { 945. } else { 898. },
            width: if separate { 980. } else { 1720. },
            height: 98.,
        },
        _ => BoxRect {
            x: 100.,
            y: if lower { 945. } else { 898. },
            width: 710.,
            height: 98.,
        },
    };
    let t = text_mut(&mut o);
    t.font_family = "Arial".into();
    t.font_size = match (role, lower) {
        (0, true) => 54.,
        (0, false) => 76.,
        (1, _) => 46.,
        _ => 36.,
    };
    t.align = match role {
        1 => TextAlign::Right,
        0 if preset == Preset::Clear => TextAlign::Center,
        _ => TextAlign::Left,
    };
    t.bold = role == 1;
    t.color = match (preset, role) {
        (Preset::Paper, 0) => [38, 33, 27, 255],
        (Preset::Paper, _) => [127, 67, 27, 255],
        (Preset::Midnight | Preset::LowerThird, 1) => [255, 215, 143, 255],
        _ => [255; 4],
    };
    t.fit = TextFit::Down;
    o
}
fn scale_from_template(obj: &mut SlideObject, source: &Slide) {
    let x = 1920. / source.width.max(1.);
    let y = 1080. / source.height.max(1.);
    obj.rect.x *= x;
    obj.rect.width *= x;
    obj.rect.y *= y;
    obj.rect.height *= y;
    if let ObjectContent::Text { text } = &mut obj.content {
        text.font_size = (text.font_size * y).clamp(0.1, 4096.);
        text.insets.left = (text.insets.left * x).min(32768.);
        text.insets.right = (text.insets.right * x).min(32768.);
        text.insets.top = (text.insets.top * y).min(32768.);
        text.insets.bottom = (text.insets.bottom * y).min(32768.);
    }
}
pub(super) fn theme_slide<'a>(
    id: Option<&str>,
    workspace: &'a Workspace,
    gallery: &'a [Presentation],
) -> Option<&'a Slide> {
    let id = id?;
    workspace
        .look_slide(id, "Theme")
        .or_else(|| gallery.iter().flat_map(|p| &p.slides).find(|s| s.id == id))
}
pub(super) fn theme_boxes(slide: &Slide) -> impl Iterator<Item = &SlideObject> {
    slide
        .objects
        .iter()
        .filter(|o| o.visible && matches!(o.content, ObjectContent::Text { .. }))
}
impl PageLayout {
    pub fn background(&self) -> Color {
        self.base.background
    }
    pub fn resolve(
        options: &PassageOptions,
        workspace: &Workspace,
        gallery: &[Presentation],
        columns: usize,
    ) -> Self {
        let look = &options.look;
        let theme = theme_slide(look.verse_layout.as_deref(), workspace, gallery);
        let reference = theme_slide(look.reference_layout.as_deref(), workspace, gallery).or(theme);
        let mut base = Slide::text("", "", "Bible");
        base.objects.clear();
        base.transition_ms = options.transition_ms.min(60000);
        base.background = look
            .background
            .or_else(|| theme.map(|s| s.background))
            .unwrap_or(match look.preset {
                Preset::Clear | Preset::LowerThird => [0; 4],
                Preset::Midnight => [14, 31, 57, 255],
                Preset::Paper => [247, 239, 220, 255],
            });
        if let Some(t) = theme {
            base.media = t.media.clone();
            for obj in &t.objects {
                if matches!(obj.content, ObjectContent::Text { .. }) {
                    continue;
                }
                let mut o = obj.clone();
                scale_from_template(&mut o, t);
                base.objects.push(o);
            }
        } else if look.preset == Preset::LowerThird {
            let mut band = Slide::text("", "", "").objects.remove(0);
            band.name = "Lower third".into();
            band.rect = BoxRect {
                x: 0.,
                y: 674.,
                width: 1920.,
                height: 406.,
            };
            band.content = ObjectContent::Shape {
                shape: ShapeKind::Rectangle,
                fill: [5, 15, 34, 228],
                stroke: [0; 4],
                stroke_width: 0.,
            };
            base.objects.push(band);
        }
        let mut used = Vec::<String>::new();
        let blocks = std::array::from_fn(|role| {
            let spec = &look.blocks[role];
            let source = if role == 1 { reference } else { theme };
            let mut o = source
                .and_then(|slide| {
                    // Reserve manually assigned boxes before matching the remaining roles.
                    let assigned = spec
                        .object
                        .as_ref()
                        .and_then(|id| theme_boxes(slide).find(|o| o.id == *id));
                    let free = |o: &&SlideObject| {
                        !used.contains(&o.id)
                            && !look.blocks.iter().any(|b| b.object.as_ref() == Some(&o.id))
                    };
                    let item = assigned
                        .or_else(|| {
                            theme_boxes(slide).filter(free).find(|o| {
                                let name = o.name.trim().to_lowercase();
                                let value = text_of(o).text.trim().to_lowercase();
                                let labels: &[&str] = match role {
                                    0 => &["verse", "scripture", "стих", "писание"],
                                    1 => &["reference", "ссылка"],
                                    _ => &["translation", "перевод"],
                                };
                                labels.iter().any(|l| *l == name || *l == value)
                            })
                        })
                        .or_else(|| theme_boxes(slide).find(free))?;
                    let mut object = item.clone();
                    used.push(item.id.clone());
                    scale_from_template(&mut object, slide);
                    Some(object)
                })
                .unwrap_or_else(|| {
                    preset_block(
                        look.preset,
                        role,
                        look.separate_translation && options.look.translation,
                    )
                });
            if let Some(rect) = spec.rect {
                o.rect = rect;
            }
            let t = text_mut(&mut o);
            if let Some(style) = &spec.text {
                *t = style.clone();
            } else {
                t.fit = TextFit::Down;
                if columns > 1 && role == 0 && theme.is_none() {
                    t.font_size = (t.font_size / (columns as f32).sqrt()).max(32.);
                    t.align = TextAlign::Left;
                    t.vertical_align = TextVerticalAlign::Top;
                }
                if options.look.preserve_color {
                    t.color = [255; 4];
                }
            }
            t.text.clear();
            t.spans.clear();
            o
        });
        Self { base, blocks }
    }
}

fn set_text(obj: &mut SlideObject, value: String) {
    text_mut(obj).text = value;
}
fn verse_text(v: &Verse, block: &SlideObject, opt: &PassageOptions, marks: &[Mark]) -> Text {
    let mut t = text_of(block).clone();
    if opt.look.numbers {
        t.text = v.verse.to_string();
        t.spans.push(TextSpan {
            start: 0,
            end: t.text.len(),
            color: opt.look.number_color,
            font_size: Some((t.font_size * opt.look.number_scale).clamp(0.1, 4096.)),
            bold: opt.look.number_bold.then_some(true),
            italic: None,
        });
        t.text.push(' ');
    }
    let start = t.text.len();
    t.text.push_str(&v.text);
    if !marks.is_empty() {
        let key = v.reference();
        for m in marks
            .iter()
            .filter(|m| m.reference == key && v.text.get(m.range.clone()).is_some())
        {
            t.spans.push(TextSpan {
                start: start + m.range.start,
                end: start + m.range.end,
                color: Some(m.color),
                font_size: None,
                bold: m.bold.then_some(true),
                italic: m.italic.then_some(true),
            });
        }
    }
    t
}
fn join(left: &mut Text, right: &Text) {
    if !left.text.is_empty() {
        left.text.push(' ');
    }
    let at = left.text.len();
    left.text.push_str(&right.text);
    left.spans
        .extend(right.spans.iter().cloned().map(|mut span| {
            span.start += at;
            span.end += at;
            span
        }));
}
fn segment(source: &Text, range: Range<usize>) -> Text {
    let mut result = source.clone();
    result.text = source.text[range.clone()].to_owned();
    result.spans.retain_mut(|s| {
        let a = s.start.max(range.start);
        let b = s.end.min(range.end);
        if a >= b {
            return false;
        }
        s.start = a - range.start;
        s.end = b - range.start;
        true
    });
    result
}
fn fits(renderer: &mut Renderer, t: &Text, rect: BoxRect) -> bool {
    renderer.measure_text(t, rect.width).height <= rect.height + 0.01
}
/// Split only at whitespace. A single oversize word is left intact for TextFit.
/// Measure using the same shaped text, insets and document size used on output.
fn split_long(renderer: &mut Renderer, mut t: Text, rect: BoxRect) -> Vec<Text> {
    if t.text.len() < 8192 && fits(renderer, &t, rect) {
        return vec![t];
    }
    let mut out = Vec::new();
    let mut start = 0;
    while start < t.text.len() && out.len() < 1000 {
        let mut breaks = t.text[start..]
            .match_indices(char::is_whitespace)
            .map(|(i, _)| start + i)
            .filter(|&i| i > start)
            .take(256)
            .collect::<Vec<_>>();
        if breaks.len() < 256 {
            breaks.push(t.text.len());
        }
        let mut a = 0;
        let mut b = breaks.len();
        while b > a + 1 {
            let mid = (a + b) / 2;
            if fits(renderer, &segment(&t, start..breaks[mid]), rect) {
                a = mid;
            } else {
                b = mid;
            }
        }
        let end = breaks[a];
        out.push(segment(&t, start..end));
        start = t.text.len() - t.text[end..].trim_start().len();
    }
    if start < t.text.len() {
        t = segment(&t, start..t.text.len());
        out.push(t);
    }
    out
}

struct Chunk {
    first: usize,
    last: usize,
    bodies: Vec<SlideObject>,
}
#[derive(Default)]
pub(super) struct Pages {
    pub slides: Vec<Slide>,
    pub ranges: Vec<Range<usize>>,
    pub missing: usize,
}

struct Parallel<'a> {
    name: &'a str,
    verses: Vec<Option<Verse>>,
}
impl PageLayout {
    fn compose(
        &self,
        renderer: &mut Renderer,
        verses: &[Verse],
        translation: &str,
        options: &PassageOptions,
        marks: &[Mark],
        others: &[Parallel<'_>],
    ) -> Pages {
        let mut pages = Pages::default();
        if verses.is_empty() {
            return pages;
        }
        let title = passage_title(verses);
        let mut parts = Vec::<Chunk>::new();
        let primary = &self.blocks[0];
        let split = options.look.split || !others.is_empty();
        for (i, v) in verses.iter().enumerate() {
            // A translation occupies its own text object. Missing verses stay
            // empty instead of shifting another edition by one verse.
            let mut columns = vec![(translation, Some(v))];
            for other in others {
                let verse = other.verses[i].as_ref();
                if verse.is_none() {
                    pages.missing += 1;
                }
                columns.push((other.name, verse));
            }
            let count = columns.len();
            let mut columns_pages = vec![];
            for (col, (name, verse)) in columns.into_iter().enumerate() {
                let Some(verse) = verse else { continue };
                let mut body = primary.clone();
                let mut heading = None;
                if count > 1 {
                    let gap = (body.rect.width / (count as f32 * 10.)).min(40.);
                    let width = (body.rect.width + gap) / count as f32 - gap;
                    body.rect.x += col as f32 * (width + gap);
                    body.rect.width = width;
                    body.name = format!("{} · {}", name, verse.reference());
                    let mut label = self.blocks[2].clone();
                    label.name = format!("Translation · {name}");
                    let height = (body.rect.height * 0.15).min(95.);
                    label.rect = BoxRect {
                        height,
                        ..body.rect
                    };
                    let style = text_mut(&mut label);
                    style.text = name.to_string();
                    style.fit = TextFit::Down;
                    if options.look.blocks[2].text.is_none() {
                        style.bold = true;
                        style.align = TextAlign::Center;
                        style.font_size = 36.;
                    }
                    body.rect.y += height;
                    body.rect.height -= height;
                    heading = Some(label);
                }
                let t = verse_text(verse, &body, options, if col == 0 { marks } else { &[] });
                if !split && let Some(prev) = parts.last_mut() {
                    let mut candidate = text_of(&prev.bodies[0]).clone();
                    if candidate.text.len() + t.text.len() <= 8192 {
                        join(&mut candidate, &t);
                        if fits(renderer, &candidate, body.rect) {
                            *text_mut(&mut prev.bodies[0]) = candidate;
                            prev.last = i;
                            continue;
                        }
                    }
                }
                let pieces = split_long(renderer, t, body.rect);
                columns_pages.push((body, pieces, heading));
            }
            let n = columns_pages
                .iter()
                .map(|(_, p, _)| p.len())
                .max()
                .unwrap_or_default();
            for page in 0..n {
                let mut bodies = columns_pages
                    .iter()
                    .filter_map(|(o, texts, _)| {
                        let mut object = o.clone();
                        *text_mut(&mut object) = texts.get(page)?.clone();
                        Some(object)
                    })
                    .collect::<Vec<_>>();
                bodies.extend(
                    columns_pages
                        .iter()
                        .filter(|(_, pieces, _)| page < pieces.len())
                        .filter_map(|(_, _, heading)| heading.clone()),
                );
                parts.push(Chunk {
                    first: i,
                    last: i,
                    bodies,
                });
            }
        }
        let count = parts.len();
        for (i, part) in parts.into_iter().enumerate() {
            let range = part.first..part.last + 1;
            let label = if split {
                passage_title(&verses[range.clone()])
            } else {
                title.clone()
            };
            let mut s = self.base.clone();
            s.id = new_id();
            s.name = label.clone();
            s.notes = translation.to_string();
            s.objects.extend(part.bodies);
            let mut footer = match options.look.reference {
                1 if split => label,
                2 => title.clone(),
                3 if i + 1 == count => title.clone(),
                _ => String::new(),
            };
            if others.is_empty() && options.look.translation && !options.look.separate_translation {
                if !footer.is_empty() {
                    footer.push_str("  ·  ");
                }
                footer.push_str(translation);
            }
            if !footer.is_empty() {
                let mut reference = self.blocks[1].clone();
                set_text(&mut reference, footer);
                s.objects.push(reference);
            }
            if others.is_empty() && options.look.translation && options.look.separate_translation {
                let mut edition = self.blocks[2].clone();
                set_text(&mut edition, translation.to_owned());
                s.objects.push(edition);
            }
            for o in &mut s.objects {
                o.renew_id();
            }
            pages.slides.push(s);
            pages.ranges.push(range);
        }
        pages
    }
}
impl App {
    pub(super) fn prepare_passage(&mut self, view: &mut BibleView, translations: &[Translation]) {
        let mut options = view.options.clone();
        options.look = view.look().clone();
        if view.loaded_options.as_ref() == Some(&options) {
            return;
        }
        let name = |id: &str| {
            translations
                .iter()
                .find(|t| t.id == id)
                .map_or("", |t| t.name.as_str())
        };
        let mut others = Vec::new();
        if let Some(db) = &self.bible {
            for id in view
                .extra
                .iter()
                .filter(|id| **id != self.bible_translation)
            {
                let mut cache = HashMap::new();
                let mut verses = vec![];
                for v in &self.bible_results {
                    let code = view
                        .index
                        .iter()
                        .find(|b| b.name == v.book)
                        .and_then(|b| b.code)
                        .unwrap_or(&v.book);
                    let ch = cache.entry((code, v.chapter)).or_insert_with(|| {
                        db.chapter(id, code, v.chapter)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|v| (v.verse, v))
                            .collect::<HashMap<_, _>>()
                    });
                    verses.push(ch.get(&v.verse).cloned());
                }
                others.push(Parallel {
                    name: name(id),
                    verses,
                });
            }
        }
        let layout = PageLayout::resolve(
            &options,
            &self.workspace,
            &view.nav.gallery,
            view.extra.len() + 1,
        );
        let pages = layout.compose(
            &mut self.renderer,
            &self.bible_results,
            name(&self.bible_translation),
            &options,
            &view.nav.marks,
            &others,
        );
        view.slides = pages.slides;
        view.nav.ranges = pages.ranges;
        view.nav.missing = pages.missing;
        view.nav.page = view.nav.page.min(view.slides.len().saturating_sub(1));
        view.loaded_options = Some(options);
    }
}
#[cfg(test)]
pub(super) fn compose_passage(
    verses: &[Verse],
    translation: &str,
    options: &PassageOptions,
    workspace: &Workspace,
) -> Vec<Slide> {
    PageLayout::resolve(options, workspace, &[], 1)
        .compose(
            &mut Renderer::default(),
            verses,
            translation,
            options,
            &[],
            &[],
        )
        .slides
}
