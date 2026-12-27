//! ProPresenter 7–21 protobuf import and conservative, wire-preserving export.
//! Compatibility is based on unofficial, pinned 21.4 schemas; native-app acceptance is still required.
mod archive;
mod bundle;
mod legacy;
pub use bundle::{ExportBundleReport, export_bundle};
pub use legacy::export_legacy_directory;
mod native_builds;
mod native_effects;
mod native_media;
mod playlist;
mod rtf;
mod rtf_styles;
mod structure;
mod theme;
mod workspace;
pub use playlist::{
    NativePlaylistEdits, NativePlaylistItem, NativePlaylistNode, NativePresentationLinkEdit,
    ProPlaylistDocument,
};
pub use theme::{NativeKind, export_theme};
pub use workspace::{
    MediaIndex, WorkspaceMigration, import_workspace_for_migration, import_workspace_with_assets,
};
pub mod wire;
pub use archive::{ImportReport, import_path, import_path_with_assets};
use presenter_core::{
    Arrangement, Color, ObjectAppearance, ObjectContent, Presentation, Rect, RichText, ShapeKind,
    Slide, SlideBehavior, SlideObject, TextAlign, TextCapitalization, TextFit, TextInsets,
    TextVerticalAlign, new_id,
};
use std::collections::HashMap;
use wire::Message;

pub type Result<T> = std::result::Result<T, CompatError>;
#[derive(Debug, thiserror::Error)]
pub enum CompatError {
    #[error("Malformed presentation data: {0}")]
    Malformed(String),
    #[error("Unsupported native operation: {0}")]
    Unsupported(String),
    #[error("Unsafe or oversized package: {0}")]
    UnsafeArchive(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
}
const MAX_DOCUMENT: usize = 128 * 1024 * 1024;
#[derive(Debug, Clone)]
struct Binding {
    cue: usize,
    action: usize,
    elements: Vec<usize>,
    media_action: Option<usize>,
}
#[derive(Debug, Clone)]
pub struct ProDocument {
    source: Vec<u8>,
    message: Message,
    presentation: Presentation,
    bindings: Vec<Binding>,
    warnings: Vec<String>,
    theme: Option<theme::ThemeEnvelope>,
}
fn id(m: &Message, n: u32) -> Result<String> {
    let s = m.child(n)?.text(1);
    if s.is_empty() {
        return Err(CompatError::Unsupported(format!(
            "required UUID field {n} is empty; importing without a stable identity would break preservation after restart"
        )));
    }
    Ok(s)
}
fn uuid(s: &str) -> Message {
    let mut m = Message::default();
    m.set_text(1, s);
    m
}
fn color_field(parent: &Message, number: u32, fallback: Color) -> Result<Color> {
    if parent.field(number).is_none() {
        return Ok(fallback);
    }
    let color = parent.child(number)?;
    // Presence belongs to the whole message: an absent RGB scalar in a present
    // proto3 Color is zero, not the caller's fallback component (often white).
    Ok(std::array::from_fn(|index| {
        (color.float(index as u32 + 1, 0.0).clamp(0.0, 1.0) * 255.0).round() as u8
    }))
}

fn color_message(c: Color) -> Message {
    let mut m = Message::default();
    for (i, v) in c.into_iter().enumerate() {
        m.set_float(i as u32 + 1, v as f32 / 255.);
    }
    m
}
fn nested(mut m: Message, path: &[u32]) -> Result<Message> {
    for n in path {
        m = m.child(*n)?;
    }
    Ok(m)
}
fn set_nested(m: &mut Message, path: &[u32], value: Message) -> Result<()> {
    if path.len() == 1 {
        m.set_child(path[0], &value);
    } else {
        let mut c = m.child(path[0])?;
        set_nested(&mut c, &path[1..], value)?;
        m.set_child(path[0], &c);
    }
    Ok(())
}
fn validate_presentation(p: &Presentation) -> Result<()> {
    presenter_core::Workspace {
        presentations: vec![p.clone()],
        ..Default::default()
    }
    .validate()
    .map_err(CompatError::Malformed)
}
fn validate_rtf_styles(text: &RichText) -> Result<()> {
    if text
        .spans
        .iter()
        .any(|s| s.color.is_some_and(|c| c[3] != text.color[3]))
    {
        return Err(CompatError::Unsupported(
            "RTF character color has no independent alpha channel".into(),
        ));
    }
    Ok(())
}
impl ProDocument {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if theme::is_theme(bytes) {
            return Self::parse_theme(bytes, "Theme");
        }
        Self::parse_presentation(bytes)
    }
    /// The name of an installed native theme lives in its containing folder.
    pub fn parse_theme(bytes: &[u8], name: &str) -> Result<Self> {
        theme::parse(bytes, name)
    }
    pub fn kind(&self) -> NativeKind {
        if self.theme.is_some() {
            NativeKind::Theme
        } else {
            NativeKind::Presentation
        }
    }
    fn parse_presentation(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_DOCUMENT {
            return Err(CompatError::Malformed("document exceeds 128 MiB".into()));
        }
        let message = Message::parse(bytes)?;
        if message.text(3).is_empty() && message.field(13).is_none() {
            return Err(CompatError::Malformed("not a Presentation protobuf".into()));
        }
        let mut warnings=vec!["The exporter uses version 21.4 schemas. Check the document in the source application before a live event.".into()];
        let mut group_by_cue = HashMap::new();
        let mut group_names = HashMap::new();
        for f in message.all(12) {
            let c = Message::parse(&f.value)?;
            let g = c.child(1)?;
            let name = g.text(2);
            group_names.insert(g.child(1)?.text(1), name.clone());
            for cue in c.all(2) {
                group_by_cue.insert(Message::parse(&cue.value)?.text(1), name.clone());
            }
        }
        let mut slides = vec![];
        let mut bindings = vec![];
        for (ci, cf) in message.all(13).enumerate() {
            let cue = Message::parse(&cf.value)?;
            let cue_id = id(&cue, 1)?;
            let mut cue_media = None;
            for (index, f) in cue.all(10).enumerate() {
                let a = Message::parse(&f.value)?;
                if let Some(media) = native_media::read_media(&a)? {
                    if cue_media.is_some() {
                        warnings.push(format!("Cue {}: multiple media actions are preserved; only the final recognized action is attached to the slide for playback.",cue.text(2)));
                    }
                    let mt = a.child(20)?;
                    if mt.uint(10) != 0 || mt.field(4).is_some() {
                        warnings.push(format!("Cue {}: media foreground/fill layer routing or effects are retained in native source; playback uses the media background layer.",cue.text(2)));
                    }
                    cue_media = Some((index, media));
                }
            }
            for (ai, af) in cue.all(10).enumerate() {
                let action = Message::parse(&af.value)?;
                if action.field(23).is_none() {
                    if native_media::read_media(&action)?.is_none() {
                        warnings.push(format!("Cue {}: non-slide action type {} retained in native source but not executed by the importer.",cue.text(2),action.uint(9)));
                    }
                    continue;
                }
                let ps = nested(action, &[23, 2])?;
                if ps.field(1).is_none() {
                    continue;
                }
                let base = ps.child(1)?;
                let size = base.child(6)?;
                let mut objects = vec![];
                let build_order = native_builds::read_order(&base);
                let mut elements = vec![];
                for (ei, ef) in base.all(1).enumerate() {
                    let wrapper = Message::parse(&ef.value)?;
                    let element = wrapper.child(1)?;
                    if [10, 11, 12, 14].iter().any(|n| element.field(*n).is_some())
                        || element.uint(15) > 3
                    {
                        warnings.push(format!("Slide {}: graphics effects, unknown flip, stroke or text mask may be approximated in preview; native source is retained.",cue.text(2)));
                    }
                    let bounds = element.child(3)?;
                    let point = bounds.child(1)?;
                    let size = bounds.child(2)?;
                    let content = if element.field(13).is_some() {
                        let fill = element.child(9)?;
                        if fill.uint(4) != 0
                            && (fill.field(2).is_some()
                                || fill.field(5).is_some()
                                || (fill.field(3).is_some()
                                    && native_media::read_image(&element)?.is_none()))
                        {
                            warnings.push(format!("Slide {}: text object '{}' has an unsupported gradient, effect or non-image media fill retained in native source.",cue.text(2),element.text(2)));
                        }
                        let t = element.child(13)?;
                        let attrs = t.child(3)?;
                        let font = attrs.child(1)?;
                        let raw = t.field(5).map(|f| f.value.as_slice()).unwrap_or(&[]);
                        let plain = if raw.is_empty() {
                            String::new()
                        } else {
                            match rtf::decode(raw) {
                                Ok(s) => s,
                                Err(e) => {
                                    warnings.push(format!(
                                        "Slide {} text extraction: {e}; source RTF retained.",
                                        cue.text(2)
                                    ));
                                    String::new()
                                }
                            }
                        };

                        let align = match attrs.child(6)?.uint(1) {
                            1 => TextAlign::Right,
                            2 => TextAlign::Center,
                            3 => TextAlign::Justify,
                            _ => TextAlign::Left,
                        };
                        let mut rich = RichText {
                            text: plain,
                            effects: native_effects::decode(&t, &attrs),
                            font_family: {
                                let f = font.text(9);
                                if f.is_empty() {
                                    let f = font.text(1);
                                    if f.is_empty() {
                                        "DejaVu Sans".into()
                                    } else {
                                        f
                                    }
                                } else {
                                    f
                                }
                            },
                            font_size: font.double(2, 76.) as f32,
                            color: color_field(&attrs, 3, [255; 4])?,
                            bold: font.uint(8) != 0,
                            italic: font.uint(4) != 0,
                            align,
                            line_height: attrs.child(6)?.double(5, 1.2).max(0.1) as f32,
                            vertical_align: match t.uint(6) {
                                0 => TextVerticalAlign::Top,
                                2 => TextVerticalAlign::Bottom,
                                _ => TextVerticalAlign::Middle,
                            },
                            capitalization: match attrs.uint(2) {
                                1 => TextCapitalization::AllCaps,
                                3 => TextCapitalization::TitleCase,
                                4 => TextCapitalization::StartCase,
                                _ => TextCapitalization::None,
                            },
                            insets: {
                                let margins = t.child(8)?;
                                TextInsets {
                                    left: margins.double(1, 0.) as f32,
                                    right: margins.double(2, 0.) as f32,
                                    top: margins.double(3, 0.) as f32,
                                    bottom: margins.double(4, 0.) as f32,
                                }
                            },
                            fit: match t.uint(7) {
                                2 => TextFit::Down,
                                3 => TextFit::Up,
                                4 => TextFit::UpDown,
                                _ => TextFit::None,
                            },
                            ..Default::default()
                        };
                        if !matches!(t.uint(7), 0 | 2 | 3 | 4) {
                            warnings.push(format!("Slide {}: native text scale behavior {} is retained in source; adjusting container height and unknown scale modes are not implemented.",cue.text(2),t.uint(7)));
                        }
                        if !matches!(attrs.uint(2), 0 | 1 | 3 | 4) {
                            warnings.push(format!(
                                "Slide {}: native capitalization {} remains in the source.",
                                cue.text(2),
                                attrs.uint(2)
                            ));
                        }
                        if !raw.is_empty() {
                            match rtf_styles::decode_rich(raw, &rich) {
                                Ok(styled) => rich = styled,
                                Err(error) => warnings.push(format!(
                                    "Slide {} rich text extraction: {error}; source RTF retained.",
                                    cue.text(2)
                                )),
                            }
                        }
                        ObjectContent::Text { text: rich }
                    } else if let Some(image) = native_media::read_image(&element)? {
                        image
                    } else {
                        let path = element.child(8)?;
                        let kind = path.child(3)?.uint(1);
                        let fill = element.child(9)?;
                        if !matches!(kind, 1 | 2)
                            || fill.field(2).is_some()
                            || fill.field(3).is_some()
                            || fill.field(5).is_some()
                        {
                            warnings.push(format!("Slide {}: unsupported graphics object '{}' retained in source but omitted from preview.",cue.text(2),element.text(2)));
                            continue;
                        }
                        let stroke = element.child(10)?;
                        ObjectContent::Shape {
                            shape: if kind == 2 {
                                ShapeKind::Ellipse
                            } else {
                                ShapeKind::Rectangle
                            },
                            fill: if fill.uint(4) != 0 {
                                color_field(&fill, 1, [0, 0, 0, 255])?
                            } else {
                                [0; 4]
                            },
                            stroke: if stroke.uint(5) != 0 {
                                color_field(&stroke, 3, [0; 4])?
                            } else {
                                [0; 4]
                            },
                            stroke_width: if stroke.uint(5) != 0 {
                                stroke.double(2, 0.) as f32
                            } else {
                                0.
                            },
                        }
                    };
                    objects.push(SlideObject {
                        builds: native_builds::decode(&wrapper, &build_order, ei),
                        appearance: ObjectAppearance {
                            locked: element.uint(6) != 0,
                            aspect_locked: element.uint(7) != 0,
                            flip_horizontal: matches!(element.uint(15), 2 | 3),
                            flip_vertical: matches!(element.uint(15), 1 | 3),
                            opacity: element.double(5, 1.).clamp(0., 1.) as f32,
                        },
                        id: id(&element, 1)?,
                        name: element.text(2),
                        rect: Rect {
                            x: point.double(1, 0.) as f32,
                            y: point.double(2, 0.) as f32,
                            width: size.double(1, 1600.) as f32,
                            height: size.double(2, 480.) as f32,
                        },
                        rotation: element.double(4, 0.) as f32,
                        visible: element.uint(16) == 0,
                        fill: if element.field(13).is_some() {
                            native_media::read_fill(&element)?
                        } else {
                            None
                        },
                        content,
                    });
                    elements.push(ei);
                }
                for (obj, element_index) in objects.iter().zip(&elements) {
                    if let ObjectContent::Text { text } = &obj.content {
                        let source = base.all(1).nth(*element_index).unwrap();
                        let raw = Message::parse(&source.value)?.child(1)?.child(13)?;
                        if let Some(r) = raw.field(5)
                            && !rtf::can_rewrite_rich(&r.value, text)
                        {
                            warnings.push(format!("Slide {}: supported character ranges are extracted from RTF; font changes, underline, paragraph effects and other typography remain in native source. Mixed imported text edits are refused to preserve these attributes.",cue.text(2)));
                        }
                    }
                }
                let notes = ps
                    .child(2)?
                    .field(1)
                    .map(|f| rtf::decode(&f.value))
                    .transpose()?
                    .unwrap_or_default();
                slides.push(Slide {
                    behavior: read_behavior(&cue),
                    id: id(&base, 7)?,
                    name: cue.text(2),
                    group: group_by_cue.get(&cue_id).cloned().unwrap_or_default(),
                    width: size.double(1, 1920.) as f32,
                    height: size.double(2, 1080.) as f32,
                    background: if base.uint(4) != 0 {
                        color_field(&base, 5, [0, 0, 0, 255])?
                    } else {
                        [0; 4]
                    },
                    objects,
                    media: cue_media.as_ref().map(|(_, m)| m.clone()),
                    notes,
                    transition_ms: (ps.child(5)?.double(1, message.child(18)?.double(1, 0.35))
                        * 1000.)
                        .round()
                        .clamp(0., 60000.) as u32,
                });
                bindings.push(Binding {
                    cue: ci,
                    action: ai,
                    elements,
                    media_action: cue_media.as_ref().map(|(index, _)| *index),
                });
            }
        }
        let mut arrangements = vec![];
        for f in message.all(11) {
            let a = Message::parse(&f.value)?;
            let groups = a
                .all(3)
                .map(|f| {
                    Message::parse(&f.value)
                        .map(|u| group_names.get(&u.text(1)).cloned().unwrap_or_default())
                })
                .collect::<Result<_>>()?;
            arrangements.push(Arrangement {
                id: id(&a, 1)?,
                name: a.text(2),
                groups,
            });
        }
        let presentation = Presentation {
            copyright: message
                .child(14)
                .map(|c| presenter_core::CopyrightInfo {
                    display: c.uint(7) != 0,
                    title: c.text(3),
                    artist: c.text(2),
                    author: c.text(1),
                    publisher: c.text(4),
                    album: c.text(8),
                    year: c.uint(5) as u32,
                    song_number: c.uint(6) as u32,
                })
                .unwrap_or_default(),
            announcement: message.uint(19) == 1,
            id: id(&message, 2)?,
            name: message.text(3),
            category: message.text(6),
            slides,
            arrangements,
            selected_arrangement: {
                let selected = message.child(10)?.text(1);
                (!selected.is_empty() && selected != "00000000-0000-0000-0000-000000000000")
                    .then_some(selected)
            },
            source_path: None,
        };
        validate_presentation(&presentation)?;
        Ok(Self {
            source: bytes.to_vec(),
            message,
            presentation,
            bindings,
            warnings,
            theme: None,
        })
    }
    /// Detach a re-imported presentation without rebuilding it from the lossy
    /// editing projection. Cue, group and build references are document-local.
    pub fn independent_copy(&self, name: &str) -> Result<Self> {
        if self.theme.is_some() {
            return Err(CompatError::Unsupported(
                "copying a theme as a presentation".into(),
            ));
        }
        fn renew(message: &mut Message, number: u32) -> Result<()> {
            let mut original = message.child(number)?;
            require_scalar_wire(&original, 1, 2)?;
            original.set_text(1, &new_id());
            message.set_child(number, &original);
            Ok(())
        }
        let mut root = self.message.clone();
        renew(&mut root, 2)?;
        if name != self.presentation.name {
            require_scalar_wire(&root, 3, 2)?;
            root.set_text(3, name);
        }
        // Bindings follow the order in the file. Visit each affected cue once,
        // including cues containing multiple slide actions.
        let mut bindings = self.bindings.iter().peekable();
        for (ci, field) in root
            .fields
            .iter_mut()
            .filter(|f| f.number == 13)
            .enumerate()
        {
            if bindings.peek().is_none_or(|b| b.cue != ci) {
                continue;
            }
            let mut cue = Message::parse(&field.value)?;
            for (ai, action) in cue.fields.iter_mut().filter(|f| f.number == 10).enumerate() {
                if bindings
                    .next_if(|b| b.cue == ci && b.action == ai)
                    .is_none()
                {
                    continue;
                }
                let mut data = Message::parse(&action.value)?;
                let mut base = nested(data.clone(), &[23, 2, 1])?;
                renew(&mut base, 7)?;
                set_nested(&mut data, &[23, 2, 1], base)?;
                action.replace_message(data.encode())?;
            }
            field.replace_message(cue.encode())?;
        }
        if bindings.next().is_some() {
            return Err(CompatError::Malformed(
                "missing bound slide in copied presentation".into(),
            ));
        }
        Self::parse_presentation(&root.encode())
    }
    pub fn presentation(&self) -> Presentation {
        self.presentation.clone()
    }
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
    pub fn original_bytes(&self) -> &[u8] {
        &self.source
    }
    /// Preserves unknown fields at every edited nesting level and refuses unrepresentable edits.
    pub fn export(&self, p: &Presentation) -> Result<Vec<u8>> {
        self.export_checked(p, false)
    }

    /// The caller has explicitly removed slides or objects in the editor.
    /// Keep every unrelated native field and refuse unresolved dependencies.
    pub fn export_edited(&self, p: &Presentation) -> Result<Vec<u8>> {
        self.export_checked(p, true)
    }
    fn export_checked(&self, p: &Presentation, allow_removals: bool) -> Result<Vec<u8>> {
        validate_presentation(p)?;
        let old = &self.presentation;
        if self.theme.is_some() && p.announcement != old.announcement {
            return Err(CompatError::Unsupported(
                "Theme slides cannot be routed to the announcements layer".into(),
            ));
        }
        if self.theme.is_some()
            && (p.arrangements != old.arrangements
                || p.selected_arrangement != old.selected_arrangement)
        {
            return Err(CompatError::Unsupported(
                "Template.Document cannot represent arrangements or a selected arrangement".into(),
            ));
        }
        // Template.Document has no document UUID; its application identity can be
        // namespaced by source folder when two themes share a template slide UUID.
        if self.theme.is_none() && p.id != old.id {
            return Err(CompatError::Unsupported(
                "changing imported presentation identity".into(),
            ));
        }
        if self.theme.is_some()
            && !p
                .slides
                .iter()
                .map(|s| (&s.id, &s.group))
                .eq(old.slides.iter().map(|s| (&s.id, &s.group)))
        {
            return Err(CompatError::Unsupported(
                "changing the order or identity of template slides".into(),
            ));
        }
        if self.theme.is_none() && structure::order_changed(p, old) {
            // Rewrite root cue membership first. Then the normal field patcher
            // can use the same stable mapping as a fresh import of that file.
            let bytes = structure::remap_cues(self, p, allow_removals)?;
            let reordered = Self::parse_presentation(&bytes)?;
            if structure::order_changed(p, &reordered.presentation) {
                return Err(CompatError::Unsupported(
                    "edited native cue order or grouping is ambiguous".into(),
                ));
            }
            return reordered.export_checked(p, allow_removals);
        }
        let mut root = self.message.clone();
        if self.theme.is_some() && p.copyright != old.copyright {
            return Err(CompatError::Unsupported(
                "a theme cannot carry song credits".into(),
            ));
        }
        patch_copyright(&mut root, &p.copyright, &old.copyright)?;
        if p.announcement != old.announcement {
            require_scalar_wire(&root, 19, 0)?;
            if root.uint(19) > 1 || root.all(19).count() > 1 {
                return Err(CompatError::Unsupported(
                    "Unknown or ambiguous presentation destination".into(),
                ));
            }
            root.set_uint(19, u64::from(p.announcement));
        }
        if p.selected_arrangement != old.selected_arrangement {
            patch_selected_arrangement(&mut root, p.selected_arrangement.as_deref())?;
        }
        if p.arrangements != old.arrangements {
            patch_arrangements(&mut root, &p.arrangements)?;
        }
        if p.name != old.name {
            require_scalar_wire(&root, 3, 2)?;
            root.set_text(3, &p.name);
        }
        if p.category != old.category {
            require_scalar_wire(&root, 6, 2)?;
            root.set_text(6, &p.category);
        }
        for ((new, old), b) in p.slides.iter().zip(&old.slides).zip(&self.bindings) {
            if new.id != old.id || new.group != old.group {
                return Err(CompatError::Unsupported(
                    "changing imported slide identity or grouping".into(),
                ));
            }
            if new == old {
                continue;
            }
            let mut cue = Message::parse(&root.all(13).nth(b.cue).unwrap().value)?;
            patch_behavior(&mut cue, new.behavior, old.behavior)?;
            let mut removed_media = None;
            if new.media != old.media {
                match (&new.media, &old.media, b.media_action) {
                    (Some(new), Some(old), Some(index)) => {
                        let mut ma = Message::parse(&cue.all(10).nth(index).unwrap().value)?;
                        native_media::patch_action(&mut ma, new, old)?;
                        cue.replace_occurrence(10, index, ma.encode())?;
                    }
                    (Some(media), None, None) if self.theme.is_none() => {
                        require_scalar_wire(&cue, 10, 2)?;
                        if cue
                            .all(10)
                            .map(|f| Message::parse(&f.value))
                            .collect::<Result<Vec<_>>>()?
                            .iter()
                            .any(|a| a.field(20).is_some())
                        {
                            return Err(CompatError::Unsupported(
                                "cue already has an opaque media action".into(),
                            ));
                        }
                        cue.push(10, 2, native_media::new_action(media).encode());
                    }
                    (None, Some(_), Some(index)) if self.theme.is_none() && allow_removals => {
                        structure::check_media_removal(&cue, index)?;
                        removed_media = Some(index);
                    }
                    _ => {
                        return Err(CompatError::Unsupported(
                            "adding or removing ambiguous media actions".into(),
                        ));
                    }
                }
            }
            if new.name != old.name {
                require_scalar_wire(&cue, 2, 2)?;
                cue.set_text(2, &new.name);
            }
            let mut action = Message::parse(&cue.all(10).nth(b.action).unwrap().value)?;
            let mut ps = nested(action.clone(), &[23, 2])?;
            let mut base = ps.child(1)?;
            if new.transition_ms != old.transition_ms {
                let mut transition = if ps.field(5).is_some() {
                    ps.child(5)?
                } else {
                    root.child(18)?
                };
                require_scalar_wire(&transition, 1, 1)?;
                transition.set_double(1, new.transition_ms as f64 / 1000.);
                ps.set_child(5, &transition);
            }
            if new.notes != old.notes {
                let mut notes = ps.child(2)?;
                require_scalar_wire(&notes, 1, 2)?;
                let raw = notes.field(1).map(|f| f.value.as_slice()).unwrap_or(&[]);
                if !raw.is_empty() && !rtf::can_rewrite(raw, &old.notes) {
                    return Err(CompatError::Unsupported(
                        "editing rich imported notes would discard RTF formatting".into(),
                    ));
                }
                notes.set(1, 2, rtf::encode(&new.notes));
                ps.set_child(2, &notes);
            }
            if new.width != old.width || new.height != old.height {
                let mut size = base.child(6)?;
                for (number, value, previous) in
                    [(1, new.width, old.width), (2, new.height, old.height)]
                {
                    if value != previous {
                        require_scalar_wire(&size, number, 1)?;
                        size.set_double(number, value as f64);
                    }
                }
                base.set_child(6, &size);
            }
            if new.background != old.background {
                let was_enabled = base.uint(4) != 0;
                let enabled = u64::from(new.background[3] != 0);
                if base.uint(4) != enabled {
                    require_scalar_wire(&base, 4, 0)?;
                    base.set_uint(4, enabled);
                }
                let mut c = base.child(5)?;
                for (i, v) in new.background.into_iter().enumerate() {
                    // Enabling an absent/disabled background needs all channels;
                    // otherwise change only the requested components.
                    if v != old.background[i] || !was_enabled && enabled != 0 {
                        require_scalar_wire(&c, i as u32 + 1, 5)?;
                        c.set_float(i as u32 + 1, v as f32 / 255.);
                    }
                }
                base.set_child(5, &c);
            }
            structure::patch_objects(&mut base, new, old, b, allow_removals)?;
            native_builds::patch_order(&mut base, new, Some(old))?;
            ps.set_child(1, &base);
            set_nested(&mut action, &[23, 2], ps)?;
            cue.replace_occurrence(10, b.action, action.encode())?;
            if let Some(index) = removed_media {
                let position = cue
                    .fields
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.number == 10)
                    .nth(index)
                    .map(|(i, _)| i)
                    .ok_or_else(|| CompatError::Malformed("missing media action".into()))?;
                cue.fields.remove(position);
            }
            root.replace_occurrence(13, b.cue, cue.encode())?;
        }
        if let Some(theme) = &self.theme {
            theme.export(p, old, &root)
        } else {
            Ok(root.encode())
        }
    }
}
fn patch_selected_arrangement(root: &mut Message, selected: Option<&str>) -> Result<()> {
    let mut identifier = root.child(10)?;
    require_scalar_wire(&identifier, 1, 2)?;
    identifier.set_text(
        1,
        selected.unwrap_or("00000000-0000-0000-0000-000000000000"),
    );
    root.set_child(10, &identifier);
    Ok(())
}
fn patch_arrangements(root: &mut Message, arrangements: &[Arrangement]) -> Result<()> {
    require_scalar_wire(root, 11, 2)?;
    let mut groups = HashMap::new();
    for field in root.all(12) {
        let group = Message::parse(&field.value)?.child(1)?;
        let name = group.text(2);
        if groups.insert(name, group.child(1)?).is_some() {
            return Err(CompatError::Unsupported(
                "arrangement edit with ambiguous duplicate group names".into(),
            ));
        }
    }
    let selected = root.child(10)?.text(1);
    if !selected.is_empty()
        && selected != "00000000-0000-0000-0000-000000000000"
        && !arrangements.iter().any(|a| a.id == selected)
    {
        return Err(CompatError::Unsupported(
            "deleting the native selected arrangement would invalidate its reference".into(),
        ));
    }
    let mut previous = HashMap::new();
    for field in root.all(11) {
        let value = Message::parse(&field.value)?;
        previous.insert(id(&value, 1)?, value);
    }
    let mut updated = vec![];
    let mut ids = std::collections::HashSet::new();
    for arrangement in arrangements {
        if !ids.insert(&arrangement.id) {
            return Err(CompatError::Malformed(
                "duplicate arrangement identity".into(),
            ));
        }
        let mut native = previous.remove(&arrangement.id).unwrap_or_default();
        let mut identifier = native.child(1)?;
        if identifier.text(1) != arrangement.id {
            require_scalar_wire(&identifier, 1, 2)?;
            identifier.set_text(1, &arrangement.id);
        }
        native.set_child(1, &identifier);
        if native.text(2) != arrangement.name {
            require_scalar_wire(&native, 2, 2)?;
            native.set_text(2, &arrangement.name);
        }
        // Keep the raw UUID child for each retained group reference, including
        // unknown extension fields, even when the sequence is reordered.
        let mut references: HashMap<String, std::collections::VecDeque<Message>> = HashMap::new();
        let mut old_sequence = vec![];
        for field in native.all(3) {
            let value = Message::parse(&field.value)?;
            old_sequence.push(value.text(1));
            references
                .entry(value.text(1))
                .or_default()
                .push_back(value);
        }
        let mut sequence = vec![];
        for group in &arrangement.groups {
            let id = groups.get(group).ok_or_else(|| {
                CompatError::Unsupported(format!("arrangement references missing group '{group}'"))
            })?;
            sequence.push(id.clone());
        }
        if sequence.iter().map(|m| m.text(1)).collect::<Vec<_>>() != old_sequence {
            require_scalar_wire(&native, 3, 2)?;
            native.clear(3);
            for id in sequence {
                let retained = references
                    .get_mut(&id.text(1))
                    .and_then(|q| q.pop_front())
                    .unwrap_or(id);
                native.push(3, 2, retained.encode());
            }
        }
        updated.push(native);
    }
    root.clear(11);
    for value in updated {
        root.push(11, 2, value.encode());
    }
    Ok(())
}
fn native_fit(fit: TextFit) -> u64 {
    match fit {
        TextFit::None => 0,
        TextFit::Down => 2,
        TextFit::Up => 3,
        TextFit::UpDown => 4,
    }
}
fn native_vertical_align(align: TextVerticalAlign) -> u64 {
    match align {
        TextVerticalAlign::Top => 0,
        TextVerticalAlign::Middle => 1,
        TextVerticalAlign::Bottom => 2,
    }
}
/// A known number carrying another wire type is an unknown protobuf field.
/// Check only fields actually being changed so unrelated opaque data can survive.
fn require_scalar_wire(message: &Message, number: u32, kind: u8) -> Result<()> {
    if message.all(number).any(|field| field.kind != kind) {
        return Err(CompatError::Unsupported(format!(
            "changing field {number} would overwrite an unknown wire type"
        )));
    }
    Ok(())
}
fn patch_text_container(t: &mut Message, new: &RichText, old: &RichText) -> Result<()> {
    if new.capitalization != old.capitalization {
        let mut attributes = t.child(3)?;
        require_scalar_wire(&attributes, 2, 0)?;
        attributes.set_uint(2, native_effects::capital(new.capitalization));
        t.set_child(3, &attributes);
    }
    if new.fit != old.fit {
        require_scalar_wire(t, 7, 0)?;
        t.set_uint(7, native_fit(new.fit));
    }
    if new.vertical_align != old.vertical_align {
        require_scalar_wire(t, 6, 0)?;
        t.set_uint(6, native_vertical_align(new.vertical_align));
    }
    if new.insets != old.insets {
        let mut margins = t.child(8)?;
        for (number, value, previous) in [
            (1, new.insets.left, old.insets.left),
            (2, new.insets.right, old.insets.right),
            (3, new.insets.top, old.insets.top),
            (4, new.insets.bottom, old.insets.bottom),
        ] {
            if value != previous {
                require_scalar_wire(&margins, number, 1)?;
                margins.set_double(number, value as f64);
            }
        }
        t.set_child(8, &margins);
    }
    Ok(())
}
fn patch_copyright(
    root: &mut Message,
    new: &presenter_core::CopyrightInfo,
    old: &presenter_core::CopyrightInfo,
) -> Result<()> {
    if new == old {
        return Ok(());
    }
    let mut c = root.child(14)?;
    for (number, a, b) in [
        (1, &new.author, &old.author),
        (2, &new.artist, &old.artist),
        (3, &new.title, &old.title),
        (4, &new.publisher, &old.publisher),
        (8, &new.album, &old.album),
    ] {
        if a != b {
            require_scalar_wire(&c, number, 2)?;
            c.set_text(number, a);
        }
    }
    for (number, a, b) in [
        (5, new.year, old.year),
        (6, new.song_number, old.song_number),
        (7, u32::from(new.display), u32::from(old.display)),
    ] {
        if a != b {
            require_scalar_wire(&c, number, 0)?;
            c.set_uint(number, u64::from(a));
        }
    }
    root.set_child(14, &c);
    Ok(())
}
fn read_behavior(cue: &Message) -> SlideBehavior {
    let code = cue.child(8).ok().map(|k| k.uint(1)).unwrap_or_default();
    let ms = (cue.double(13, 0.) * 1000.).round() as u32;
    SlideBehavior {
        disabled: cue.uint(12) == 0,
        hot_key: match code {
            1..=26 => Some(char::from(b'A' + (code - 1) as u8)),
            27..=36 => Some(char::from(b'0' + (code - 27) as u8)),
            _ => None,
        },
        loop_to_first: cue.uint(3) == 4 && cue.uint(5) == 3 && (1..=86_400_000).contains(&ms),
        advance_ms: (matches!(cue.uint(3), 1 | 4)
            && cue.uint(5) == 3
            && (1..=86_400_000).contains(&ms))
        .then_some(ms),
    }
}
fn patch_behavior(cue: &mut Message, new: SlideBehavior, old: SlideBehavior) -> Result<()> {
    if new.disabled != old.disabled {
        require_scalar_wire(cue, 12, 0)?;
        cue.set_uint(12, u64::from(!new.disabled));
    }
    if new.hot_key != old.hot_key {
        require_scalar_wire(cue, 8, 2)?;
        let mut key = cue.child(8)?;
        require_scalar_wire(&key, 1, 0)?;
        if key.uint(1) > 36 || cue.all(8).count() > 1 {
            return Err(CompatError::Unsupported(
                "cannot replace a special or ambiguous native hot key".into(),
            ));
        }
        let code = match new.hot_key.map(|c| c.to_ascii_uppercase()) {
            Some(c @ 'A'..='Z') => c as u64 - 'A' as u64 + 1,
            Some(c @ '0'..='9') => c as u64 - '0' as u64 + 27,
            None => 0,
            _ => return Err(CompatError::Unsupported("invalid hot key".into())),
        };
        // Keep the native control identifier and any future opaque fields.
        if code == 0 {
            key.clear(1)
        } else {
            key.set_uint(1, code)
        }
        if key.encode().is_empty() {
            cue.clear(8)
        } else {
            cue.set_child(8, &key)
        }
    }
    if new.advance_ms != old.advance_ms || new.loop_to_first != old.loop_to_first {
        for (number, kind) in [(3, 0), (5, 0), (13, 1)] {
            require_scalar_wire(cue, number, kind)?;
        }
        if old.advance_ms.is_none()
            && (cue.uint(3) != 0
                || cue.uint(5) != 0
                || cue.field(4).is_some()
                || cue.field(6).is_some())
        {
            return Err(CompatError::Unsupported(
                "cannot replace a custom completion action with a slide timer".into(),
            ));
        }
        if let Some(ms) = new.advance_ms {
            cue.set_uint(3, if new.loop_to_first { 4 } else { 1 });
            cue.set_uint(5, 3);
            cue.set_double(13, f64::from(ms) / 1000.);
        } else {
            cue.clear(3);
            cue.clear(5);
            cue.clear(13);
        }
    }
    Ok(())
}
fn patch_appearance(element: &mut Message, a: ObjectAppearance, b: ObjectAppearance) -> Result<()> {
    if a.opacity != b.opacity {
        require_scalar_wire(element, 5, 1)?;
        element.set_double(5, f64::from(a.opacity));
    }
    for (n, new, old) in [
        (6, u64::from(a.locked), u64::from(b.locked)),
        (7, u64::from(a.aspect_locked), u64::from(b.aspect_locked)),
        (15, a.flip_mode(), b.flip_mode()),
    ] {
        if new != old {
            require_scalar_wire(element, n, 0)?;
            if n == 15 && element.uint(n) > 3 {
                return Err(CompatError::Unsupported("unknown native flip mode".into()));
            }
            element.set_uint(n, new);
        }
    }
    Ok(())
}
fn patch_object(element: &mut Message, obj: &SlideObject, old: &SlideObject) -> Result<()> {
    patch_appearance(element, obj.appearance, old.appearance)?;
    if obj.fill != old.fill {
        native_media::patch_fill(element, obj.fill.as_ref(), old.fill.as_ref())?;
    }
    if obj.name != old.name {
        require_scalar_wire(element, 2, 2)?;
        element.set_text(2, &obj.name);
    }
    if obj.visible != old.visible {
        require_scalar_wire(element, 16, 0)?;
        element.set_uint(16, u64::from(!obj.visible));
    }
    if obj.rotation != old.rotation {
        require_scalar_wire(element, 4, 1)?;
        element.set_double(4, obj.rotation as f64);
    }
    if obj.rect != old.rect {
        let mut bounds = element.child(3)?;
        let mut point = bounds.child(1)?;
        let mut size = bounds.child(2)?;
        for (number, value, previous) in [(1, obj.rect.x, old.rect.x), (2, obj.rect.y, old.rect.y)]
        {
            if value != previous {
                require_scalar_wire(&point, number, 1)?;
                point.set_double(number, value as f64);
            }
        }
        for (number, value, previous) in [
            (1, obj.rect.width, old.rect.width),
            (2, obj.rect.height, old.rect.height),
        ] {
            if value != previous {
                require_scalar_wire(&size, number, 1)?;
                size.set_double(number, value as f64);
            }
        }
        bounds.set_child(1, &point);
        bounds.set_child(2, &size);
        element.set_child(3, &bounds);
    }
    match (&obj.content, &old.content) {
        (ObjectContent::Text { text: new }, ObjectContent::Text { text: old }) if new != old => {
            validate_rtf_styles(new)?;
            let mut t = element.child(13)?;
            patch_text_container(&mut t, new, old)?;
            native_effects::patch(&mut t, &new.effects, &old.effects)?;
            let mut only_container = old.clone();
            only_container.fit = new.fit;
            only_container.vertical_align = new.vertical_align;
            only_container.insets = new.insets;
            only_container.capitalization = new.capitalization;
            only_container.effects = new.effects.clone();
            only_container.effects.underline = old.effects.underline;
            only_container.effects.strikethrough = old.effects.strikethrough;
            if only_container == *new {
                // Container metadata is independent of RTF; never rewrite opaque text.
                element.set_child(13, &t);
                return Ok(());
            }
            require_scalar_wire(&t, 5, 2)?;
            let rtf = t.field(5).map(|f| f.value.as_slice()).unwrap_or(&[]);
            let replacement = if !rtf.is_empty() && !rtf::can_rewrite_rich(rtf, old) {
                match rtf_styles::replace_uniform(rtf, old, new)? {
                    Some(bytes) => bytes,
                    None => return Err(CompatError::Unsupported("editing mixed imported rich text or unmodeled typography would discard formatting; unchanged export and geometry edits remain lossless".into())),
                }
            } else {
                rtf::encode_rich(new)
            };
            let mut attrs = t.child(3)?;
            let mut font = attrs.child(1)?;
            if new.font_family != old.font_family {
                require_scalar_wire(&font, 1, 2)?;
                require_scalar_wire(&font, 9, 2)?;
                font.set_text(1, &new.font_family);
                font.set_text(9, &new.font_family);
            }
            if new.font_size != old.font_size {
                require_scalar_wire(&font, 2, 1)?;
                font.set_double(2, new.font_size as f64);
            }
            if new.bold != old.bold {
                require_scalar_wire(&font, 8, 0)?;
                font.set_uint(8, u64::from(new.bold));
            }
            if new.italic != old.italic {
                require_scalar_wire(&font, 4, 0)?;
                font.set_uint(4, u64::from(new.italic));
            }
            attrs.set_child(1, &font);
            if new.color != old.color {
                if [14, 16, 17, 18].iter().any(|n| attrs.field(*n).is_some()) {
                    return Err(CompatError::Unsupported(
                        "changing an imported non-solid text fill".into(),
                    ));
                }
                let mut c = attrs.child(3)?;
                for (i, v) in new.color.into_iter().enumerate() {
                    if v != old.color[i] {
                        require_scalar_wire(&c, i as u32 + 1, 5)?;
                        c.set_float(i as u32 + 1, v as f32 / 255.);
                    }
                }
                attrs.set_child(3, &c);
            }
            if new.line_height != old.line_height {
                let mut paragraph = attrs.child(6)?;
                require_scalar_wire(&paragraph, 5, 1)?;
                paragraph.set_double(5, new.line_height as f64);
                attrs.set_child(6, &paragraph);
            }
            if new.align != old.align {
                let mut paragraph = attrs.child(6)?;
                require_scalar_wire(&paragraph, 1, 0)?;
                paragraph.set_uint(
                    1,
                    match new.align {
                        TextAlign::Left => 0,
                        TextAlign::Right => 1,
                        TextAlign::Center => 2,
                        TextAlign::Justify => 3,
                    },
                );
                attrs.set_child(6, &paragraph);
            }
            t.set_child(3, &attrs);
            t.set(5, 2, replacement);
            element.set_child(13, &t);
        }
        (
            ObjectContent::Shape {
                shape,
                fill,
                stroke,
                stroke_width,
            },
            ObjectContent::Shape { .. },
        ) if obj.content != old.content => {
            structure::write_shape(
                element,
                shape.clone(),
                *fill,
                *stroke,
                *stroke_width,
                Some(&old.content),
            )?;
        }
        (ObjectContent::Image { path, opacity }, ObjectContent::Image { .. })
            if obj.content != old.content =>
        {
            native_media::patch_image(element, path, *opacity)?
        }
        (a, b) if a == b => {}
        _ => {
            return Err(CompatError::Unsupported(
                "native shape/image edits or content-type changes".into(),
            ));
        }
    }
    Ok(())
}
fn encode_object(obj: &SlideObject) -> Result<Message> {
    if obj.fill.is_some() && !matches!(obj.content, ObjectContent::Text { .. }) {
        return Err(CompatError::Unsupported("native independent fill behind a shape/image cannot be represented by a single element".into()));
    }
    let mut e = Message::default();
    e.set_child(1, &uuid(&obj.id));
    e.set_text(2, &obj.name);
    e.set_double(5, 1.);
    patch_appearance(&mut e, obj.appearance, ObjectAppearance::default())?;
    e.set_double(4, obj.rotation as f64);
    e.set_uint(16, u64::from(!obj.visible));
    let mut bounds = Message::default();
    let mut point = Message::default();
    point.set_double(1, obj.rect.x as f64);
    point.set_double(2, obj.rect.y as f64);
    let mut size = Message::default();
    size.set_double(1, obj.rect.width as f64);
    size.set_double(2, obj.rect.height as f64);
    bounds.set_child(1, &point);
    bounds.set_child(2, &size);
    e.set_child(3, &bounds);
    match &obj.content {
        ObjectContent::Text { text } => {
            validate_rtf_styles(text)?;
            let mut t = Message::default();
            let mut a = Message::default();
            if text.capitalization != TextCapitalization::None {
                a.set_uint(2, native_effects::capital(text.capitalization));
            }
            let mut font = Message::default();
            font.set_text(1, &text.font_family);
            font.set_text(9, &text.font_family);
            font.set_double(2, text.font_size as f64);
            font.set_uint(8, u64::from(text.bold));
            font.set_uint(4, u64::from(text.italic));
            a.set_child(1, &font);
            a.set_child(3, &color_message(text.color));
            let mut paragraph = Message::default();
            paragraph.set_uint(
                1,
                match text.align {
                    TextAlign::Left => 0,
                    TextAlign::Right => 1,
                    TextAlign::Center => 2,
                    TextAlign::Justify => 3,
                },
            );
            paragraph.set_double(5, text.line_height as f64);
            a.set_child(6, &paragraph);
            t.set_child(3, &a);
            t.set(5, 2, rtf::encode_rich(text));
            t.set_uint(6, native_vertical_align(text.vertical_align));
            if text.insets != TextInsets::default() {
                let mut margins = Message::default();
                margins.set_double(1, text.insets.left as f64);
                margins.set_double(2, text.insets.right as f64);
                margins.set_double(3, text.insets.top as f64);
                margins.set_double(4, text.insets.bottom as f64);
                t.set_child(8, &margins);
            }
            if text.fit != TextFit::None {
                t.set_uint(7, native_fit(text.fit));
            }
            native_effects::patch(&mut t, &text.effects, &Default::default())?;
            e.set_child(13, &t);
        }
        ObjectContent::Shape {
            shape,
            fill,
            stroke,
            stroke_width,
        } => {
            structure::write_shape(&mut e, shape.clone(), *fill, *stroke, *stroke_width, None)?;
        }
        ObjectContent::Image { path, opacity } => native_media::new_image(&mut e, path, *opacity),
    }
    if let Some(fill) = &obj.fill {
        native_media::new_fill(&mut e, fill)?;
    }
    let mut wrapper = Message::default();
    wrapper.set_child(1, &e);
    native_builds::patch(&mut wrapper, obj, &Default::default())?;
    Ok(wrapper)
}

fn encode_cue(s: &Slide, cue_id: &str) -> Result<Message> {
    let mut base = Message::default();
    base.set_child(7, &uuid(&s.id));
    let mut size = Message::default();
    size.set_double(1, s.width as f64);
    size.set_double(2, s.height as f64);
    base.set_child(6, &size);
    base.set_uint(4, u64::from(s.background[3] != 0));
    base.set_child(5, &color_message(s.background));
    for obj in &s.objects {
        let wrapper = encode_object(obj)?;
        base.push(1, 2, wrapper.encode());
    }
    native_builds::patch_order(&mut base, s, None)?;
    let mut ps = Message::default();
    ps.set_child(1, &base);
    let mut transition = Message::default();
    transition.set_double(1, s.transition_ms as f64 / 1000.);
    ps.set_child(5, &transition);
    if !s.notes.is_empty() {
        let mut n = Message::default();
        n.set(1, 2, rtf::encode(&s.notes));
        ps.set_child(2, &n);
    }
    let mut st = Message::default();
    st.set_child(2, &ps);
    let mut action = Message::default();
    action.set_child(1, &uuid(&new_id()));
    action.set_uint(6, 1);
    action.set_uint(9, 11);
    action.set_child(23, &st);
    let mut cue = Message::default();
    cue.set_child(1, &uuid(cue_id));
    cue.set_text(2, &s.name);
    cue.set_uint(12, 1);
    patch_behavior(&mut cue, s.behavior, SlideBehavior::default())?;
    cue.push(10, 2, action.encode());
    if let Some(media) = &s.media {
        cue.push(10, 2, native_media::new_action(media).encode());
    }
    Ok(cue)
}

/// Generate a real Presentation protobuf for styled text, media and simple shapes.
/// Opening in the native ProPresenter application remains a required acceptance step.
pub fn export_new(p: &Presentation) -> Result<Vec<u8>> {
    validate_presentation(p)?;
    let mut root = Message::default();
    root.set_child(2, &uuid(&p.id));
    patch_copyright(&mut root, &p.copyright, &Default::default())?;
    root.set_text(3, &p.name);
    root.set_text(6, &p.category);
    if p.announcement {
        root.set_uint(19, 1);
    }
    let mut grouped: Vec<(String, Vec<String>)> = vec![];
    for s in &p.slides {
        let cue_id = new_id();
        if let Some((_, ids)) = grouped.iter_mut().find(|(name, _)| name == &s.group) {
            ids.push(cue_id.clone());
        } else {
            grouped.push((s.group.clone(), vec![cue_id.clone()]));
        }
        let cue = encode_cue(s, &cue_id)?;
        root.push(13, 2, cue.encode());
    }
    for (name, ids) in grouped {
        let mut group = Message::default();
        group.set_child(1, &uuid(&new_id()));
        group.set_text(2, &name);
        let mut cg = Message::default();
        cg.set_child(1, &group);
        for id in ids {
            cg.push(2, 2, uuid(&id).encode());
        }
        root.push(12, 2, cg.encode());
    }
    if !p.arrangements.is_empty() {
        patch_arrangements(&mut root, &p.arrangements)?;
    }
    if let Some(selected) = p.selected_arrangement.as_deref() {
        patch_selected_arrangement(&mut root, Some(selected))?;
    }
    Ok(root.encode())
}

pub fn export_presentation(p: &Presentation) -> Result<Vec<u8>> {
    export_new(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_destination_is_lossless_and_unknown_enums_are_never_rewritten() {
        let mut presentation = presenter_core::Workspace::demo().presentations.remove(0);
        presentation.announcement = true;
        let bytes = export_new(&presentation).unwrap();
        let document = ProDocument::parse(&bytes).unwrap();
        let mut edited = document.presentation();
        assert!(edited.announcement);
        assert_eq!(document.export(&edited).unwrap(), bytes);
        edited.announcement = false;
        let result = document.export(&edited).unwrap();
        assert!(
            !ProDocument::parse(&result)
                .unwrap()
                .presentation()
                .announcement
        );
        let mut root = Message::parse(&bytes).unwrap();
        root.set_uint(19, 29);
        let raw = root.encode();
        let document = ProDocument::parse(&raw).unwrap();
        let mut edited = document.presentation();
        assert_eq!(document.export(&edited).unwrap(), raw);
        edited.announcement = !edited.announcement;
        assert!(document.export(&edited).is_err());
    }
    #[test]
    fn native_text_unicode_and_geometry_roundtrip() {
        let p = presenter_core::Workspace::demo().presentations.remove(1);
        let bytes = export_new(&p).unwrap();
        let doc = ProDocument::parse(&bytes).unwrap();
        let imported = doc.presentation();
        assert_eq!(imported.name, p.name);
        assert_eq!(imported.slides[0].plain_text(), p.slides[0].plain_text());
        assert_eq!(
            imported.slides[0].objects[0].rect,
            p.slides[0].objects[0].rect
        );
        assert_eq!(doc.export(&imported).unwrap(), bytes);
    }
    #[test]
    fn edited_nested_unknowns_survive() {
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let mut root = Message::parse(&export_new(&p).unwrap()).unwrap();
        root.push(999, 2, vec![1, 2, 3, 255]);
        let mut cue = Message::parse(&root.all(13).next().unwrap().value).unwrap();
        let mut action = Message::parse(&cue.all(10).next().unwrap().value).unwrap();
        let mut base = nested(action.clone(), &[23, 2, 1]).unwrap();
        let mut wrapper = Message::parse(&base.all(1).next().unwrap().value).unwrap();
        let mut e = wrapper.child(1).unwrap();
        e.push(777, 2, vec![255, 0, 13]);
        let mut text = e.child(13).unwrap();
        text.push(888, 0, vec![0x81, 0]);
        e.set_child(13, &text);
        wrapper.set_child(1, &e);
        base.replace_occurrence(1, 0, wrapper.encode()).unwrap();
        set_nested(&mut action, &[23, 2, 1], base).unwrap();
        cue.replace_occurrence(10, 0, action.encode()).unwrap();
        root.replace_occurrence(13, 0, cue.encode()).unwrap();
        let raw = root.encode();
        let doc = ProDocument::parse(&raw).unwrap();
        assert_eq!(doc.export(&doc.presentation()).unwrap(), raw);
        let mut p = doc.presentation();
        p.name = "Edited".into();
        p.slides[0].objects[0].rect.x = 42.;
        if let ObjectContent::Text { text } = &mut p.slides[0].objects[0].content {
            text.text = "Изменённый 😀".into();
        }
        let out = doc.export(&p).unwrap();
        let check = Message::parse(&out).unwrap();
        assert_eq!(check.field(999).unwrap().raw, root.field(999).unwrap().raw);
        let cue = Message::parse(&check.all(13).next().unwrap().value).unwrap();
        let action = Message::parse(&cue.all(10).next().unwrap().value).unwrap();
        let base = nested(action, &[23, 2, 1]).unwrap();
        let wrapper = Message::parse(&base.all(1).next().unwrap().value).unwrap();
        let e2 = wrapper.child(1).unwrap();
        assert_eq!(e.field(777).unwrap().raw, e2.field(777).unwrap().raw);
        assert_eq!(
            e.child(13).unwrap().field(888).unwrap().raw,
            e2.child(13).unwrap().field(888).unwrap().raw
        );
        let imported = ProDocument::parse(&out).unwrap().presentation();
        assert_eq!(imported.slides[0].plain_text(), "Изменённый 😀");
        assert_eq!(imported.slides[0].objects[0].rect.x, 42.);
    }
    #[test]
    fn refuses_silent_loss_on_structural_edits() {
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let doc = ProDocument::parse(&export_new(&p).unwrap()).unwrap();
        let mut p = doc.presentation();
        p.slides.pop();
        assert!(matches!(doc.export(&p), Err(CompatError::Unsupported(_))));
    }
    #[test]
    fn malformed_pro_is_rejected() {
        for bytes in [&[][..], b"not a protobuf", &[0x6a, 0xff][..]] {
            assert!(ProDocument::parse(bytes).is_err());
        }
    }
    #[test]
    fn rich_native_export_remains_editable_after_reparse() {
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        let ObjectContent::Text { text } = &mut p.slides[0].objects[0].content else {
            panic!()
        };
        text.text = "Привет 😀 world".into();
        text.spans = vec![
            presenter_core::TextSpan {
                start: 0,
                end: 6,
                color: Some([255, 0, 0, 255]),
                font_size: Some(60.),
                bold: Some(true),
                italic: None,
            },
            presenter_core::TextSpan {
                start: 6,
                end: 12,
                color: Some([255, 0, 0, 255]),
                font_size: Some(60.),
                bold: Some(true),
                italic: None,
            },
        ];
        text.line_height = 1.5;
        let raw = export_new(&p).unwrap();
        let doc = ProDocument::parse(&raw).unwrap();
        let mut p = doc.presentation();
        let ObjectContent::Text { text } = &mut p.slides[0].objects[0].content else {
            panic!()
        };
        assert_eq!(text.line_height, 1.5);
        assert_eq!(text.spans.len(), 1);
        assert_eq!(text.spans[0].end, 12);
        text.spans[0].italic = Some(true);
        text.text.push('!');
        let out = doc.export(&p).unwrap();
        let p = ProDocument::parse(&out).unwrap().presentation();
        let ObjectContent::Text { text } = &p.slides[0].objects[0].content else {
            panic!()
        };
        assert_eq!(text.text, "Привет 😀 world!");
        assert_eq!(text.spans[0].italic, Some(true));
    }
    #[test]
    fn arrangement_edit_preserves_unknown_children_and_refuses_bad_references() {
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides[0].group = "Verse".into();
        p.slides[1].group = "Chorus".into();
        p.arrangements = vec![Arrangement {
            id: new_id(),
            name: "Main".into(),
            groups: vec!["Verse".into(), "Chorus".into(), "Verse".into()],
        }];
        let mut root = Message::parse(&export_new(&p).unwrap()).unwrap();
        let mut arrangement = Message::parse(&root.all(11).next().unwrap().value).unwrap();
        arrangement.push(701, 2, vec![0, 255, 13]);
        let mut identifier = arrangement.child(1).unwrap();
        identifier.push(702, 0, vec![0x81, 0]);
        arrangement.set_child(1, &identifier);
        let mut reference = Message::parse(&arrangement.all(3).next().unwrap().value).unwrap();
        reference.push(703, 2, vec![255, 0, 14]);
        arrangement
            .replace_occurrence(3, 0, reference.encode())
            .unwrap();
        root.replace_occurrence(11, 0, arrangement.encode())
            .unwrap();
        let doc = ProDocument::parse(&root.encode()).unwrap();
        let mut edited = doc.presentation();
        edited.arrangements[0].name = "Evening".into();
        edited.arrangements[0].groups = vec!["Chorus".into(), "Verse".into()];
        let out = doc.export(&edited).unwrap();
        let check = Message::parse(&out).unwrap().child(11).unwrap();
        assert_eq!(
            check.field(701).unwrap().raw,
            arrangement.field(701).unwrap().raw
        );
        assert_eq!(check.child(1).unwrap().encode(), identifier.encode());
        let retained = Message::parse(&check.all(3).nth(1).unwrap().value).unwrap();
        assert_eq!(
            retained.field(703).unwrap().raw,
            reference.field(703).unwrap().raw
        );
        assert_eq!(
            ProDocument::parse(&out)
                .unwrap()
                .presentation()
                .arrangements,
            edited.arrangements
        );
        edited.arrangements[0].groups.push("Missing".into());
        assert!(doc.export(&edited).is_err());
        root.set_child(10, &uuid(&p.arrangements[0].id));
        let doc = ProDocument::parse(&root.encode()).unwrap();
        edited = doc.presentation();
        edited.arrangements.clear();
        assert!(doc.export(&edited).is_err());
    }
}

#[cfg(test)]
mod selected_arrangement_tests {
    use super::*;
    fn document() -> (ProDocument, Vec<u8>) {
        let mut p = presenter_core::Workspace::demo().presentations.remove(1);
        p.arrangements = vec![
            Arrangement {
                id: "arrangement-a".into(),
                name: "A".into(),
                groups: vec!["Verse 1".into(), "Chorus".into()],
            },
            Arrangement {
                id: "arrangement-b".into(),
                name: "B".into(),
                groups: vec!["Chorus".into(), "Verse 1".into()],
            },
        ];
        p.selected_arrangement = Some("arrangement-a".into());
        let mut root = Message::parse(&export_presentation(&p).unwrap()).unwrap();
        root.push(777, 2, vec![0xff, 0, 7]);
        let mut selected = root.child(10).unwrap();
        selected.push(778, 2, vec![0, 0xff, 8]);
        selected.push(779, 0, vec![0x81, 0x00]);
        root.set_child(10, &selected);
        let bytes = root.encode();
        (ProDocument::parse(&bytes).unwrap(), bytes)
    }
    #[test]
    fn selected_arrangement_noop_change_and_reset_preserve_nested_unknown_bytes() {
        let (doc, original) = document();
        let mut p = doc.presentation();
        assert_eq!(p.selected_arrangement.as_deref(), Some("arrangement-a"));
        assert_eq!(doc.export(&p).unwrap(), original);
        p.selected_arrangement = Some("arrangement-b".into());
        let changed = doc.export(&p).unwrap();
        let old_root = Message::parse(&original).unwrap();
        let changed_root = Message::parse(&changed).unwrap();
        let old_selected = old_root.child(10).unwrap();
        let selected = changed_root.child(10).unwrap();
        assert_eq!(selected.text(1), "arrangement-b");
        for field in [778, 779] {
            assert_eq!(
                selected.field(field).unwrap().raw,
                old_selected.field(field).unwrap().raw
            );
        }
        assert_eq!(
            changed_root.field(777).unwrap().raw,
            old_root.field(777).unwrap().raw
        );
        assert_eq!(
            ProDocument::parse(&changed)
                .unwrap()
                .presentation()
                .selected_arrangement,
            p.selected_arrangement
        );
        p.selected_arrangement = None;
        let reset = doc.export(&p).unwrap();
        let reset_root = Message::parse(&reset).unwrap();
        assert_eq!(
            reset_root.child(10).unwrap().text(1),
            "00000000-0000-0000-0000-000000000000"
        );
        for field in [778, 779] {
            assert_eq!(
                reset_root.child(10).unwrap().field(field).unwrap().raw,
                old_selected.field(field).unwrap().raw
            );
        }
        assert_eq!(
            ProDocument::parse(&reset)
                .unwrap()
                .presentation()
                .selected_arrangement,
            None
        );
    }
    #[test]
    fn resetting_then_deleting_selected_arrangement_is_valid_but_dangling_selection_is_not() {
        let (doc, _) = document();
        let mut p = doc.presentation();
        p.arrangements.retain(|a| a.id != "arrangement-a");
        assert!(doc.export(&p).is_err());
        p.selected_arrangement = None;
        let out = doc.export(&p).unwrap();
        let parsed = ProDocument::parse(&out).unwrap().presentation();
        assert_eq!(parsed.selected_arrangement, None);
        assert_eq!(parsed.arrangements.len(), 1);
        p.selected_arrangement = Some("unknown".into());
        assert!(doc.export(&p).is_err());
    }
}

#[cfg(test)]
mod text_fit_and_color_tests {
    use super::*;
    #[test]
    fn present_proto3_color_defaults_to_zero_but_absent_message_uses_fallback() {
        let mut parent = Message::default();
        assert_eq!(color_field(&parent, 3, [255; 4]).unwrap(), [255; 4]);
        let mut alpha_only = Message::default();
        alpha_only.set_float(4, 1.0);
        parent.set_child(3, &alpha_only);
        assert_eq!(color_field(&parent, 3, [255; 4]).unwrap(), [0, 0, 0, 255]);
        parent.set_child(3, &Message::default());
        assert_eq!(color_field(&parent, 3, [255; 4]).unwrap(), [0; 4]);
    }
    #[test]
    fn native_font_fit_roundtrip_preserves_nested_unknowns_and_rtf_when_policy_changes() {
        for fit in [TextFit::None, TextFit::Down, TextFit::Up, TextFit::UpDown] {
            let mut p = presenter_core::Workspace::demo().presentations.remove(0);
            p.slides.truncate(1);
            let ObjectContent::Text { text } = &mut p.slides[0].objects[0].content else {
                panic!()
            };
            text.fit = fit;
            let mut root = Message::parse(&export_presentation(&p).unwrap()).unwrap();
            let mut cue = root.child(13).unwrap();
            let mut action = cue.child(10).unwrap();
            let mut st = action.child(23).unwrap();
            let mut ps = st.child(2).unwrap();
            let mut base = ps.child(1).unwrap();
            let mut wrapper = base.child(1).unwrap();
            let mut graphic = wrapper.child(1).unwrap();
            let mut native_text = graphic.child(13).unwrap();
            native_text.push(777, 2, vec![255, 0, 8]);
            if fit == TextFit::Down {
                native_text.set(
                    5,
                    2,
                    br"{\rtf1\ansi\vendorUnknown one \caps two \caps0 three}".to_vec(),
                );
            }
            let original_rtf = native_text.field(5).unwrap().value.clone();
            graphic.set_child(13, &native_text);
            wrapper.set_child(1, &graphic);
            base.set_child(1, &wrapper);
            ps.set_child(1, &base);
            st.set_child(2, &ps);
            action.set_child(23, &st);
            cue.set_child(10, &action);
            root.set_child(13, &cue);
            let bytes = root.encode();
            let doc = ProDocument::parse(&bytes).unwrap();
            let mut edited = doc.presentation();
            let ObjectContent::Text { text } = &mut edited.slides[0].objects[0].content else {
                panic!()
            };
            assert_eq!(text.fit, fit);
            text.fit = if fit == TextFit::Down {
                TextFit::UpDown
            } else {
                TextFit::Down
            };
            let wanted = text.fit;
            assert_eq!(doc.export(&doc.presentation()).unwrap(), bytes);
            let out = doc.export(&edited).unwrap();
            let check =
                nested(Message::parse(&out).unwrap(), &[13, 10, 23, 2, 1, 1, 1, 13]).unwrap();
            assert_eq!(check.uint(7), native_fit(wanted));
            assert_eq!(check.field(5).unwrap().value, original_rtf);
            assert_eq!(
                check.field(777).unwrap().raw,
                native_text.field(777).unwrap().raw
            );
            let imported = ProDocument::parse(&out).unwrap().presentation();
            let ObjectContent::Text { text } = &imported.slides[0].objects[0].content else {
                panic!()
            };
            assert_eq!(text.fit, wanted);
        }
    }
}

#[cfg(test)]
mod text_container_tests {
    use super::*;
    #[test]
    fn alignment_and_margins_roundtrip_with_independent_native_defaults() {
        for align in [
            TextVerticalAlign::Top,
            TextVerticalAlign::Middle,
            TextVerticalAlign::Bottom,
        ] {
            let mut p = presenter_core::Workspace::demo().presentations.remove(0);
            let ObjectContent::Text { text } = &mut p.slides[0].objects[0].content else {
                panic!()
            };
            text.vertical_align = align;
            text.capitalization = TextCapitalization::AllCaps;
            text.insets = TextInsets {
                top: 12.,
                right: 25.,
                bottom: 18.,
                left: 50.,
            };
            let raw = export_presentation(&p).unwrap();
            let doc = ProDocument::parse(&raw).unwrap();
            assert_eq!(doc.presentation().slides[0].objects, p.slides[0].objects);
            assert_eq!(doc.export(&doc.presentation()).unwrap(), raw);
            let mut edited = doc.presentation();
            let ObjectContent::Text { text } = &mut edited.slides[0].objects[0].content else {
                panic!()
            };
            text.insets.left = 7.;
            text.vertical_align = TextVerticalAlign::Bottom;
            text.capitalization = TextCapitalization::None;
            let exported = doc.export(&edited).unwrap();
            assert_eq!(
                ProDocument::parse(&exported).unwrap().presentation(),
                edited
            );
        }
        // Missing native enum field means TOP (proto3), unlike our legacy default MIDDLE.
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides.truncate(1);
        let mut root = Message::parse(&export_presentation(&p).unwrap()).unwrap();
        let path = [13, 10, 23, 2, 1, 1, 1, 13];
        let mut native = nested(root.clone(), &path).unwrap();
        native.clear(6);
        set_nested(&mut root, &path, native).unwrap();
        let imported = ProDocument::parse(&root.encode()).unwrap().presentation();
        let ObjectContent::Text { text } = &imported.slides[0].objects[0].content else {
            panic!()
        };
        assert_eq!(text.vertical_align, TextVerticalAlign::Top);
    }
}

#[cfg(test)]
mod scalar_wire_preservation_tests {
    use super::*;
    const ELEMENT: &[u32] = &[13, 10, 23, 2, 1, 1, 1];
    fn fixture() -> Message {
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides.truncate(1);
        Message::parse(&export_new(&p).unwrap()).unwrap()
    }
    #[test]
    fn future_text_container_scalar_wire_fields_survive_noop_and_refuse_replacement() {
        for case in 0..7 {
            let mut root = fixture();
            let mut element = nested(root.clone(), ELEMENT).unwrap();
            let mut text = element.child(13).unwrap();
            match case {
                0 => text.set_text(6, "future vertical alignment"),
                1 => text.set_text(7, "future text fit"),
                2 => {
                    let mut attrs = text.child(3).unwrap();
                    attrs.set_text(2, "future capitalization");
                    text.set_child(3, &attrs);
                }
                _ => {
                    let mut margins = text.child(8).unwrap();
                    margins.set_text(case - 2, "future margin");
                    text.set_child(8, &margins);
                }
            }
            element.set_child(13, &text);
            set_nested(&mut root, ELEMENT, element).unwrap();
            let raw = root.encode();
            let document = ProDocument::parse(&raw).unwrap();
            assert_eq!(document.export(&document.presentation()).unwrap(), raw);
            let mut unrelated = document.presentation();
            unrelated.slides[0].objects[0].name = "Unrelated name".into();
            let out = document.export(&unrelated).unwrap();
            assert_eq!(
                nested(Message::parse(&out).unwrap(), ELEMENT)
                    .unwrap()
                    .child(13)
                    .unwrap()
                    .encode(),
                text.encode()
            );
            let mut edited = document.presentation();
            let ObjectContent::Text { text } = &mut edited.slides[0].objects[0].content else {
                panic!()
            };
            match case {
                0 => text.vertical_align = TextVerticalAlign::Bottom,
                1 => text.fit = TextFit::Down,
                2 => text.capitalization = TextCapitalization::AllCaps,
                3 => text.insets.left += 10.,
                4 => text.insets.right += 10.,
                5 => text.insets.top += 10.,
                _ => text.insets.bottom += 10.,
            }
            assert!(
                matches!(document.export(&edited), Err(CompatError::Unsupported(_))),
                "case {case}"
            );
            assert_eq!(document.original_bytes(), raw);
        }
    }
    #[test]
    fn future_object_scalars_survive_unrelated_edits_and_refuse_overwrite() {
        for case in 0..7 {
            let mut root = fixture();
            let mut element = nested(root.clone(), ELEMENT).unwrap();
            match case {
                0 => element.set_uint(2, 77),
                1 => element.set_text(16, "future visibility"),
                2 => element.set_text(4, "future rotation"),
                _ => {
                    let mut bounds = element.child(3).unwrap();
                    let parent = if case <= 4 { 1 } else { 2 };
                    let number = if case == 3 || case == 5 { 1 } else { 2 };
                    let mut component = bounds.child(parent).unwrap();
                    component.set_text(number, "future coordinate");
                    bounds.set_child(parent, &component);
                    element.set_child(3, &bounds);
                }
            }
            set_nested(&mut root, ELEMENT, element.clone()).unwrap();
            let raw = root.encode();
            let document = ProDocument::parse(&raw).unwrap();
            assert_eq!(document.export(&document.presentation()).unwrap(), raw);
            let mut edited = document.presentation();
            let object = &mut edited.slides[0].objects[0];
            match case {
                0 => object.name = "Replace name".into(),
                1 => object.visible = false,
                2 => object.rotation = 5.,
                3 => object.rect.x += 10.,
                4 => object.rect.y += 10.,
                5 => object.rect.width += 10.,
                _ => object.rect.height += 10.,
            }
            assert!(
                matches!(document.export(&edited), Err(CompatError::Unsupported(_))),
                "case {case}"
            );
            if case == 4 {
                let mut unrelated = document.presentation();
                unrelated.slides[0].objects[0].rect.x += 10.;
                let out = document.export(&unrelated).unwrap();
                let after = nested(Message::parse(&out).unwrap(), ELEMENT)
                    .unwrap()
                    .child(3)
                    .unwrap()
                    .child(1)
                    .unwrap();
                assert_eq!(
                    after.field(2).unwrap().raw,
                    element
                        .child(3)
                        .unwrap()
                        .child(1)
                        .unwrap()
                        .field(2)
                        .unwrap()
                        .raw
                );
            }
        }
    }
    #[test]
    fn future_document_slide_scalars_noop_exact_independent_edits_keep_fields() {
        for case in 0..10 {
            let mut root = fixture();
            match case {
                0 => root.set_uint(3, 7),
                1 => root.set_uint(6, 7),
                2 => {
                    let mut cue = root.child(13).unwrap();
                    cue.set_uint(2, 7);
                    root.set_child(13, &cue);
                }
                3 => {
                    let path = &[13, 10, 23, 2, 5];
                    let mut transition = nested(root.clone(), path).unwrap();
                    transition.set_text(1, "future duration");
                    set_nested(&mut root, path, transition).unwrap();
                }
                4 => {
                    let path = &[13, 10, 23, 2, 2];
                    let mut notes = Message::default();
                    notes.set(1, 1, b"{\\rtf1 }".to_vec());
                    set_nested(&mut root, path, notes).unwrap();
                }
                5 | 6 => {
                    let path = &[13, 10, 23, 2, 1, 6];
                    let mut size = nested(root.clone(), path).unwrap();
                    size.set_text(case - 4, "future slide size");
                    set_nested(&mut root, path, size).unwrap();
                }
                7 => {
                    let path = &[13, 10, 23, 2, 1];
                    let mut base = nested(root.clone(), path).unwrap();
                    base.set_text(4, "future background switch");
                    set_nested(&mut root, path, base).unwrap();
                }
                _ => {
                    let path = &[13, 10, 23, 2, 1];
                    let mut base = nested(root.clone(), path).unwrap();
                    base.set_uint(4, 1);
                    let mut color = base.child(5).unwrap();
                    color.set_text(if case == 8 { 1 } else { 4 }, "future color");
                    base.set_child(5, &color);
                    set_nested(&mut root, path, base).unwrap();
                }
            }
            let raw = root.encode();
            let doc = ProDocument::parse(&raw).unwrap();
            assert_eq!(doc.export(&doc.presentation()).unwrap(), raw, "case {case}");
            let mut independent = doc.presentation();
            independent.slides[0].objects[0].name = "Independent".into();
            let out = doc.export(&independent).unwrap();
            let mut check = Message::parse(&out).unwrap();
            // Restore the one independently edited element, then all original
            // native bytes must match, including every future scalar field.
            set_nested(&mut check, ELEMENT, nested(root.clone(), ELEMENT).unwrap()).unwrap();
            assert_eq!(check.encode(), raw, "independent case {case}");
            let mut edit = doc.presentation();
            match case {
                0 => edit.name = "New document".into(),
                1 => edit.category = "New category".into(),
                2 => edit.slides[0].name = "New slide".into(),
                3 => edit.slides[0].transition_ms += 10,
                4 => edit.slides[0].notes = "New notes".into(),
                5 => edit.slides[0].width += 10.,
                6 => edit.slides[0].height += 10.,
                7 => edit.slides[0].background = [1, 2, 3, 255],
                8 => edit.slides[0].background[0] = 33,
                _ => edit.slides[0].background[3] = 200,
            }
            assert!(
                matches!(doc.export(&edit), Err(CompatError::Unsupported(_))),
                "case {case}"
            );
            if case == 6 {
                let mut edit = doc.presentation();
                edit.slides[0].width += 10.;
                assert!(doc.export(&edit).is_ok());
            }
            if case == 8 {
                let mut edit = doc.presentation();
                edit.slides[0].background[2] = 33;
                assert!(doc.export(&edit).is_ok());
            }
        }
    }

    #[test]
    fn future_arrangement_fields_preserved_or_conservatively_refused() {
        for case in 0..4 {
            let mut p = presenter_core::Workspace::demo().presentations.remove(0);
            p.slides.truncate(1);
            p.slides[0].group = "Known".into();
            p.arrangements = vec![Arrangement {
                id: "arr".into(),
                name: "Arrangement".into(),
                groups: vec![p.slides[0].group.clone()],
            }];
            let mut root = Message::parse(&export_new(&p).unwrap()).unwrap();
            match case {
                0 => {
                    let mut a = root.child(11).unwrap();
                    a.set_uint(2, 7);
                    root.set_child(11, &a);
                }
                1 => {
                    let mut selected = Message::default();
                    selected.set_uint(1, 7);
                    root.set_child(10, &selected);
                }
                2 => {
                    let mut a = Message::default();
                    a.set_child(1, &uuid("a"));
                    a.set_text(2, "z");
                    assert_eq!(a.encode().len(), 8);
                    root.set(11, 1, a.encode());
                }
                _ => {
                    let mut a = root.child(11).unwrap();
                    a.clear(3);
                    a.push(3, 1, b"\x0a\x06future".to_vec());
                    root.set_child(11, &a);
                }
            }
            let raw = root.encode();
            let doc = ProDocument::parse(&raw).unwrap();
            assert_eq!(doc.export(&doc.presentation()).unwrap(), raw);
            let mut independent = doc.presentation();
            independent.category = "Independent".into();
            let out = doc.export(&independent).unwrap();
            assert_eq!(
                Message::parse(&out).unwrap().field(11).unwrap().raw,
                root.field(11).unwrap().raw
            );
            let mut edit = doc.presentation();
            match case {
                0 | 2 => edit.arrangements[0].name = "New name".into(),
                1 => edit.selected_arrangement = Some("arr".into()),
                _ => edit.arrangements[0].groups = vec![edit.slides[0].group.clone()],
            }
            assert!(
                matches!(doc.export(&edit), Err(CompatError::Unsupported(_))),
                "case {case}"
            );
        }
    }
}
