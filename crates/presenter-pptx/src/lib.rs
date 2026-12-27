//! Bounded offline conversion of editable PresentationML text, pictures and basic shapes.
//! Does not invoke Office, macros, external relationships or network requests.
mod package;
mod shapes;
mod text;
use package::{Package, Relationship};
use presenter_core::*;
use roxmltree::Node;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("PowerPoint I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("PowerPoint ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("PowerPoint XML: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("PowerPoint exceeds a resource limit: {0}")]
    Limit(&'static str),
    #[error("PowerPoint contains an unsafe path: {0}")]
    UnsafePath(String),
    #[error("PowerPoint part is missing: {0}")]
    MissingPart(String),
    #[error("Invalid PowerPoint: {0}")]
    Invalid(String),
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug)]
pub struct ImportReport {
    pub presentation: Presentation,
    pub warnings: Vec<String>,
    pub extracted_assets: Vec<PathBuf>,
}

pub fn import_path(path: &Path, assets_dir: &Path) -> Result<ImportReport> {
    let mut file = fs::File::open(path)?;
    if file.metadata()?.len() > package::MAX_PACKAGE as u64 {
        return Err(Error::Limit("package exceeds 256 MiB"));
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(package::MAX_PACKAGE as u64 + 1)
        .read_to_end(&mut bytes)?;
    import_bytes(
        &bytes,
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("PowerPoint"),
        assets_dir,
    )
}
pub fn import_bytes(bytes: &[u8], name: &str, assets_dir: &Path) -> Result<ImportReport> {
    let package = Package::read(bytes)?;
    let rels = package.relationships("")?;
    let presentation_part = rels
        .values()
        .find(|r| r.kind.ends_with("/officeDocument"))
        .and_then(|r| r.target.clone())
        .unwrap_or_else(|| "ppt/presentation.xml".into());
    let doc = package.xml(&presentation_part)?;
    let root = doc.root_element();
    if root.tag_name().name() != "presentation" {
        return Err(Error::Invalid("main part is not a presentation".into()));
    }
    let size =
        child(root, "sldSz").ok_or_else(|| Error::Invalid("slide size is missing".into()))?;
    let width = number(size, "cx")? / 12700.0;
    let height = number(size, "cy")? / 12700.0;
    if !(1.0..=32768.0).contains(&width) || !(1.0..=32768.0).contains(&height) {
        return Err(Error::Invalid("invalid slide size".into()));
    }
    let rels = package.relationships(&presentation_part)?;
    fs::create_dir_all(assets_dir)?;
    let assets_dir = fs::canonicalize(assets_dir)?;
    // A private staging directory is removed on every failed conversion. Untrusted package names
    // never become filesystem paths. A successful report only references this unique directory.
    let stage = tempfile::Builder::new()
        .prefix("pptx-")
        .tempdir_in(&assets_dir)?;
    let mut context = Context {
        package: &package,
        assets_dir: stage.path(),
        assets: BTreeMap::new(),
        warnings: BTreeSet::new(),
        theme: Theme::default(),
        width,
        height,
        object_count: 0,
    };
    if package.files.keys().any(|p| p.ends_with("vbaProject.bin")) {
        context.warn("Embedded VBA macros are not imported or executed");
    }
    let mut slides = Vec::new();
    for id in child(root, "sldIdLst")
        .into_iter()
        .flat_map(|n| n.children().filter(|n| n.has_tag_name("sldId")))
    {
        if slides.len() >= 4096 {
            return Err(Error::Limit("more than 4096 slides"));
        }
        let rid = relationship_id(id, "id")
            .ok_or_else(|| Error::Invalid("slide relationship Id is missing".into()))?;
        let part = relationship_target(&rels, rid, "slide")?;
        slides.push(context.slide(part, slides.len() + 1, child(root, "defaultTextStyle"))?);
    }
    if slides.is_empty() {
        return Err(Error::Invalid("presentation contains no slides".into()));
    }
    let presentation = Presentation {
        copyright: Default::default(),
        announcement: false,
        id: new_id(),
        name: name.to_owned(),
        category: "PowerPoint".into(),
        slides,
        arrangements: vec![],
        selected_arrangement: None,
        source_path: None,
    };
    let check = Workspace {
        presentations: vec![presentation.clone()],
        ..Workspace::default()
    };
    check.validate().map_err(Error::Invalid)?;
    let extracted_assets = context.assets.values().cloned().collect();
    let warnings = context.warnings.into_iter().collect();
    if !context.assets.is_empty() {
        let _ = stage.keep();
    }
    Ok(ImportReport {
        presentation,
        warnings,
        extracted_assets,
    })
}
struct Context<'a> {
    package: &'a Package,
    assets_dir: &'a Path,
    assets: BTreeMap<String, PathBuf>,
    warnings: BTreeSet<String>,
    theme: Theme,
    width: f32,
    height: f32,
    object_count: usize,
}
impl Context<'_> {
    fn warn(&mut self, message: impl Into<String>) {
        self.warnings.insert(message.into());
    }
    fn asset(&mut self, part: &str) -> Result<Option<String>> {
        if let Some(path) = self.assets.get(part) {
            return Ok(Some(path.to_string_lossy().into()));
        }
        let ext = Path::new(part)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp"].contains(&ext.as_str()) {
            self.warn(format!(
                "Unsupported picture format .{ext} was skipped (SVG/EMF/WMF are not rasterized)"
            ));
            return Ok(None);
        }
        let bytes = self
            .package
            .files
            .get(part)
            .ok_or_else(|| Error::MissingPart(part.into()))?;
        let path = self
            .assets_dir
            .join(format!("image-{}.{ext}", self.assets.len() + 1));
        fs::write(&path, bytes)?;
        self.assets.insert(part.into(), path.clone());
        Ok(Some(path.to_string_lossy().into()))
    }
    fn slide(
        &mut self,
        part: &str,
        index: usize,
        default_style: Option<Node<'_, '_>>,
    ) -> Result<Slide> {
        let package = self.package;
        let doc = package.xml(part)?;
        let root = doc.root_element();
        let rels = package.relationships(part)?;
        let layout_part = rels
            .values()
            .find(|r| r.kind.ends_with("/slideLayout"))
            .and_then(|r| r.target.as_deref());
        let layout_doc = layout_part.map(|p| package.xml(p)).transpose()?;
        let layout_rels = layout_part
            .map(|p| package.relationships(p))
            .transpose()?
            .unwrap_or_default();
        let master_part = layout_rels
            .values()
            .find(|r| r.kind.ends_with("/slideMaster"))
            .and_then(|r| r.target.as_deref());
        let master_doc = master_part.map(|p| package.xml(p)).transpose()?;
        let master_rels = master_part
            .map(|p| package.relationships(p))
            .transpose()?
            .unwrap_or_default();
        let theme_part = master_rels
            .values()
            .find(|r| r.kind.ends_with("/theme"))
            .and_then(|r| r.target.as_deref());
        self.theme = theme_part
            .map(|p| package.xml(p))
            .transpose()?
            .map(|d| Theme::from_xml(d.root_element()))
            .unwrap_or_default();
        let master = master_doc.as_ref().map(|d| d.root_element());
        let layout = layout_doc.as_ref().map(|d| d.root_element());
        if let Some(map) = master.and_then(|n| child(n, "clrMap")) {
            for a in map.attributes() {
                self.theme
                    .color_map
                    .insert(a.name().into(), a.value().into());
            }
        }
        let mut slide = Slide {
            behavior: Default::default(),
            id: new_id(),
            name: child(root, "cSld")
                .and_then(|n| n.attribute("name"))
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Slide {index}")),
            group: "PowerPoint".into(),
            width: self.width,
            height: self.height,
            background: [255; 4],
            objects: vec![],
            notes: String::new(),
            transition_ms: 0,
            media: None,
        };
        for source in [master, layout, Some(root)].into_iter().flatten() {
            if let Some(bg) = child(source, "cSld").and_then(|n| child(n, "bg")) {
                if let Some(color) = bg
                    .descendants()
                    .find(|n| n.has_tag_name("solidFill"))
                    .and_then(|n| self.theme.color(n))
                {
                    slide.background = color;
                } else if bg
                    .descendants()
                    .any(|n| n.has_tag_name("blipFill") || n.has_tag_name("bgRef"))
                {
                    self.warn("Picture and theme-referenced slide backgrounds are not converted");
                } else if bg.descendants().any(|n| n.has_tag_name("gradFill")) {
                    self.warn("Gradient slide backgrounds are not converted");
                }
            }
        }
        let defaults = TextDefaults {
            size: 24.0,
            font: self.theme.minor_font.clone(),
            color: self
                .theme
                .colors
                .get("dk1")
                .copied()
                .unwrap_or([0, 0, 0, 255]),
            ..Default::default()
        };
        let defaults = default_style
            .map(|n| text::list_defaults(n, 0, &defaults, &self.theme))
            .unwrap_or(defaults);
        if root
            .descendants()
            .chain(layout.into_iter().flat_map(|n| n.descendants()))
            .any(|n| matches!(n.tag_name().name(), "lumMod" | "lumOff" | "tint" | "shade"))
        {
            self.warn("Theme color tint, shade and luminance use a simplified RGB approximation");
        }
        let mut templates = BTreeMap::new();
        for source in [master, layout].into_iter().flatten() {
            if let Some(tree) = child(source, "cSld").and_then(|n| child(n, "spTree")) {
                for shape in tree.children().filter(|n| n.has_tag_name("sp")) {
                    if let Some(key) = shapes::placeholder(shape) {
                        let slot = match key.kind.as_str() {
                            "title" | "ctrTitle" => "titleStyle",
                            "body" | "obj" => "bodyStyle",
                            _ => "otherStyle",
                        };
                        let master_defaults = master
                            .and_then(|n| child(n, "txStyles"))
                            .and_then(|n| child(n, slot))
                            .map(|n| text::list_defaults(n, 0, &defaults, &self.theme))
                            .unwrap_or_else(|| defaults.clone());
                        let inherited = templates.get(&key).cloned().unwrap_or(shapes::Template {
                            rect: None,
                            defaults: master_defaults,
                        });
                        let value = shapes::template(shape, inherited, &self.theme)?;
                        templates.insert(key, value);
                    }
                }
            }
        }
        if root.attribute("showMasterSp") != Some("0") {
            for (source, source_part, source_rels) in [
                (master, master_part, &master_rels),
                (layout, layout_part, &layout_rels),
            ] {
                if let (Some(source), Some(source_part)) = (source, source_part)
                    && let Some(tree) = child(source, "cSld").and_then(|n| child(n, "spTree"))
                {
                    self.shapes(
                        tree,
                        source_part,
                        source_rels,
                        &templates,
                        &defaults,
                        shapes::Transform::root(),
                        true,
                        0,
                        &mut slide.objects,
                    )?;
                }
            }
        }
        if let Some(tree) = child(root, "cSld").and_then(|n| child(n, "spTree")) {
            self.shapes(
                tree,
                part,
                &rels,
                &templates,
                &defaults,
                shapes::Transform::root(),
                false,
                0,
                &mut slide.objects,
            )?;
        }
        if let Some(transition) = child(root, "transition") {
            if transition.children().any(|n| n.has_tag_name("fade")) {
                slide.transition_ms = match transition.attribute("spd") {
                    Some("slow") => 1000,
                    Some("fast") => 250,
                    _ => 500,
                };
            } else {
                self.warn(
                    "Only fade transitions are converted; other slide transitions are omitted",
                );
            }
            if transition.attribute("advTm").is_some() {
                self.warn("PowerPoint automatic slide advance is not converted into timeline cues");
            }
        }
        if root.descendants().any(|n| n.has_tag_name("timing")) {
            self.warn("PowerPoint build animations and timings are not imported");
        }
        if let Some(notes) = rels
            .values()
            .find(|r| r.kind.ends_with("/notesSlide"))
            .and_then(|r| r.target.as_deref())
        {
            let doc = package.xml(notes)?;
            let mut paragraphs = Vec::new();
            for shape in doc.descendants().filter(|n| n.has_tag_name("sp")) {
                let kind = shape
                    .descendants()
                    .find(|n| n.has_tag_name("ph"))
                    .and_then(|n| n.attribute("type"))
                    .unwrap_or("body");
                if kind == "body" {
                    for p in shape.descendants().filter(|n| n.has_tag_name("p")) {
                        let value = p
                            .descendants()
                            .filter(|n| n.has_tag_name("t"))
                            .filter_map(|n| n.text())
                            .collect::<String>();
                        if !value.is_empty() {
                            paragraphs.push(value);
                        }
                    }
                }
            }
            slide.notes = paragraphs.join("\n");
        }
        Ok(slide)
    }
}
#[derive(Clone)]
struct TextDefaults {
    size: f32,
    font: String,
    color: Color,
    bold: bool,
    italic: bool,
    align: TextAlign,
}
impl Default for TextDefaults {
    fn default() -> Self {
        Self {
            size: 24.0,
            font: "Arial".into(),
            color: [0, 0, 0, 255],
            bold: false,
            italic: false,
            align: TextAlign::Left,
        }
    }
}
#[derive(Clone)]
struct Theme {
    colors: BTreeMap<String, Color>,
    color_map: BTreeMap<String, String>,
    major_font: String,
    minor_font: String,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            colors: BTreeMap::from([
                ("dk1".into(), [0, 0, 0, 255]),
                ("lt1".into(), [255; 4]),
                ("dk2".into(), [32, 32, 32, 255]),
                ("lt2".into(), [240, 240, 240, 255]),
            ]),
            color_map: BTreeMap::from([
                ("bg1".into(), "lt1".into()),
                ("tx1".into(), "dk1".into()),
                ("bg2".into(), "lt2".into()),
                ("tx2".into(), "dk2".into()),
            ]),
            major_font: "Arial".into(),
            minor_font: "Arial".into(),
        }
    }
}
impl Theme {
    fn from_xml(root: Node<'_, '_>) -> Self {
        let mut theme = Self::default();
        if let Some(scheme) = root.descendants().find(|n| n.has_tag_name("clrScheme")) {
            for entry in scheme.children().filter(Node::is_element) {
                if let Some(color) = entry
                    .children()
                    .find(Node::is_element)
                    .and_then(|n| theme.color(n))
                {
                    theme.colors.insert(entry.tag_name().name().into(), color);
                }
            }
        }
        for (parent, target) in [
            ("majorFont", &mut theme.major_font),
            ("minorFont", &mut theme.minor_font),
        ] {
            if let Some(font) = root
                .descendants()
                .find(|n| n.has_tag_name(parent))
                .and_then(|n| child(n, "latin"))
                .and_then(|n| n.attribute("typeface"))
            {
                *target = font.into();
            }
        }
        theme
    }
    fn color(&self, node: Node<'_, '_>) -> Option<Color> {
        let n = if node.has_tag_name("solidFill") {
            node.children().find(Node::is_element)?
        } else {
            node
        };
        let val = n.attribute("val").or_else(|| n.attribute("lastClr"))?;
        let mut color = match n.tag_name().name() {
            "srgbClr" => parse_hex(val)?,
            "sysClr" => parse_hex(n.attribute("lastClr")?)?,
            "schemeClr" => {
                let key = self.color_map.get(val).map(String::as_str).unwrap_or(val);
                *self.colors.get(key)?
            }
            "prstClr" => match val {
                "white" => [255; 4],
                "black" => [0, 0, 0, 255],
                "red" => [255, 0, 0, 255],
                "blue" => [0, 0, 255, 255],
                "green" => [0, 128, 0, 255],
                "yellow" => [255, 255, 0, 255],
                _ => return None,
            },
            _ => return None,
        };
        for effect in n.children().filter(Node::is_element) {
            let value = effect
                .attribute("val")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(100000.0)
                / 100000.0;
            match effect.tag_name().name() {
                "alpha" => color[3] = (255.0 * value.clamp(0.0, 1.0)) as u8,
                "tint" => {
                    for c in &mut color[..3] {
                        *c = (*c as f32 + (255.0 - *c as f32) * value).clamp(0.0, 255.0) as u8
                    }
                }
                "shade" | "lumMod" => {
                    for c in &mut color[..3] {
                        *c = (*c as f32 * value).clamp(0.0, 255.0) as u8
                    }
                }
                "lumOff" => {
                    for c in &mut color[..3] {
                        *c = (*c as f32 + 255.0 * value).clamp(0.0, 255.0) as u8
                    }
                }
                _ => {}
            }
        }
        Some(color)
    }
    fn font(&self, name: &str) -> String {
        match name {
            "+mj-lt" => self.major_font.clone(),
            "+mn-lt" => self.minor_font.clone(),
            _ => name.to_owned(),
        }
    }
}
fn parse_hex(s: &str) -> Option<Color> {
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    Some([
        u8::from_str_radix(&s[..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..6], 16).ok()?,
        255,
    ])
}
fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}
fn number(node: Node<'_, '_>, name: &str) -> Result<f32> {
    let value = node
        .attribute(name)
        .ok_or_else(|| Error::Invalid(format!("missing {name} coordinate")))?
        .parse::<f32>()
        .map_err(|_| Error::Invalid("invalid coordinate".into()))?;
    if !value.is_finite() || value.abs() > 1e12 {
        return Err(Error::Invalid("coordinate is out of range".into()));
    }
    Ok(value)
}
fn relationship_id<'a, 'i>(node: Node<'a, 'i>, local: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == local && a.namespace().is_some_and(|s| s.ends_with("/relationships")))
        .map(|a| a.value())
}
fn relationship_target<'a>(
    rels: &'a BTreeMap<String, Relationship>,
    rid: &str,
    kind: &str,
) -> Result<&'a str> {
    let relation = rels
        .get(rid)
        .ok_or_else(|| Error::Invalid("missing relationship Id".into()))?;
    if !relation.kind.ends_with(&format!("/{kind}")) {
        return Err(Error::Invalid(
            "relationship type does not match referenced part".into(),
        ));
    }
    relation.target.as_deref().ok_or_else(|| {
        Error::Invalid("required internal relationship points outside package".into())
    })
}
