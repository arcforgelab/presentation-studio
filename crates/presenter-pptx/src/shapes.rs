use crate::*;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Placeholder {
    idx: String,
    pub(crate) kind: String,
}
pub(crate) fn placeholder(node: Node<'_, '_>) -> Option<Placeholder> {
    let p = node.descendants().find(|n| n.has_tag_name("ph"))?;
    Some(Placeholder {
        idx: p.attribute("idx").unwrap_or("0").into(),
        kind: p.attribute("type").unwrap_or("obj").into(),
    })
}
#[derive(Clone)]
pub(crate) struct Template {
    pub rect: Option<Rect>,
    pub defaults: TextDefaults,
}
pub(crate) fn template(
    shape: Node<'_, '_>,
    mut inherited: Template,
    theme: &Theme,
) -> Result<Template> {
    if let Some(xfrm) = child(shape, "spPr").and_then(|n| child(n, "xfrm")) {
        inherited.rect = Some(rect(xfrm, Transform::root())?);
    }
    if let Some(body) = child(shape, "txBody") {
        if let Some(list) = child(body, "lstStyle") {
            inherited.defaults = text::list_defaults(list, 0, &inherited.defaults, theme);
        }
        if let Some(p) = child(body, "p").and_then(|n| child(n, "pPr")) {
            let fake = text::paragraph(p, &inherited.defaults, theme);
            inherited.defaults = fake;
        }
    }
    Ok(inherited)
}
#[derive(Clone, Copy)]
pub(crate) struct Transform {
    sx: f32,
    sy: f32,
    tx: f32,
    ty: f32,
}
impl Transform {
    pub fn root() -> Self {
        Self {
            sx: 1.0 / 12700.0,
            sy: 1.0 / 12700.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
    fn group(self, node: Node<'_, '_>) -> Result<Self> {
        let off = child(node, "off");
        let ext = child(node, "ext");
        let coff = child(node, "chOff");
        let cext = child(node, "chExt");
        if let (Some(off), Some(ext), Some(coff), Some(cext)) = (off, ext, coff, cext) {
            let cw = number(cext, "cx")?;
            let ch = number(cext, "cy")?;
            if cw <= 0.0 || ch <= 0.0 {
                return Err(Error::Invalid("group child size must be positive".into()));
            }
            let sx = number(ext, "cx")? / cw;
            let sy = number(ext, "cy")? / ch;
            Ok(Self {
                sx: self.sx * sx,
                sy: self.sy * sy,
                tx: self.tx + self.sx * (number(off, "x")? - sx * number(coff, "x")?),
                ty: self.ty + self.sy * (number(off, "y")? - sy * number(coff, "y")?),
            })
        } else {
            Ok(self)
        }
    }
}
fn rect(xfrm: Node<'_, '_>, map: Transform) -> Result<Rect> {
    let off =
        child(xfrm, "off").ok_or_else(|| Error::Invalid("shape position is missing".into()))?;
    let ext = child(xfrm, "ext").ok_or_else(|| Error::Invalid("shape size is missing".into()))?;
    if number(ext, "cx")? < 0.0 || number(ext, "cy")? < 0.0 {
        return Err(Error::Invalid("negative shape extents".into()));
    }
    let value = Rect {
        x: map.tx + map.sx * number(off, "x")?,
        y: map.ty + map.sy * number(off, "y")?,
        width: (map.sx * number(ext, "cx")?).abs(),
        height: (map.sy * number(ext, "cy")?).abs(),
    };
    if ![value.x, value.y, value.width, value.height]
        .into_iter()
        .all(f32::is_finite)
        || value.width > 32768.0
        || value.height > 32768.0
    {
        return Err(Error::Invalid("shape transform is out of range".into()));
    }
    Ok(value)
}
fn object(name: &str, rect: Rect, rotation: f32, content: ObjectContent) -> SlideObject {
    SlideObject {
        builds: Default::default(),
        appearance: Default::default(),
        id: new_id(),
        name: name.into(),
        rect,
        rotation,
        visible: true,
        fill: None,
        content,
    }
}
impl Context<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shapes(
        &mut self,
        tree: Node<'_, '_>,
        part: &str,
        rels: &BTreeMap<String, Relationship>,
        templates: &BTreeMap<Placeholder, Template>,
        defaults: &TextDefaults,
        map: Transform,
        decorative_only: bool,
        depth: usize,
        out: &mut Vec<SlideObject>,
    ) -> Result<()> {
        if depth > 32 {
            return Err(Error::Limit("group nesting exceeds 32 levels"));
        }
        for shape in tree.children().filter(Node::is_element) {
            let kind = shape.tag_name().name();
            if ["nvGrpSpPr", "grpSpPr", "extLst"].contains(&kind) {
                continue;
            }
            if decorative_only && placeholder(shape).is_some() {
                continue;
            }
            if kind == "grpSp" {
                let mut next = map;
                if let Some(xfrm) = child(shape, "grpSpPr").and_then(|n| child(n, "xfrm")) {
                    next = map.group(xfrm)?;
                    if xfrm.attribute("rot").is_some_and(|s| s != "0")
                        || xfrm.attribute("flipH") == Some("1")
                        || xfrm.attribute("flipV") == Some("1")
                    {
                        self.warn("Group rotations and reflections are not converted");
                    }
                }
                self.shapes(
                    shape,
                    part,
                    rels,
                    templates,
                    defaults,
                    next,
                    decorative_only,
                    depth + 1,
                    out,
                )?;
                continue;
            }
            if kind == "graphicFrame" {
                let unsupported = if shape.descendants().any(|n| n.has_tag_name("tbl")) {
                    "tables"
                } else if shape.descendants().any(|n| n.has_tag_name("chart")) {
                    "charts"
                } else {
                    "SmartArt, OLE or graphic frames"
                };
                self.warn(format!("Unsupported PowerPoint {unsupported} were skipped"));
                continue;
            }
            if !["sp", "pic", "cxnSp"].contains(&kind) {
                self.warn(format!("Unsupported slide object {kind} was skipped"));
                continue;
            }
            self.object_count += 1;
            if self.object_count > 100_000 {
                return Err(Error::Limit("more than 100000 slide objects"));
            }
            let name = shape
                .descendants()
                .find(|n| n.has_tag_name("cNvPr"))
                .and_then(|n| n.attribute("name"))
                .unwrap_or("Object");
            let template = placeholder(shape).and_then(|key| {
                templates
                    .get(&key)
                    .or_else(|| {
                        templates
                            .iter()
                            .find(|(k, _)| k.idx == key.idx)
                            .map(|(_, v)| v)
                    })
                    .cloned()
            });
            let sppr = child(shape, "spPr");
            let xfrm = sppr.and_then(|n| child(n, "xfrm"));
            let bounds = if let Some(xfrm) = xfrm {
                rect(xfrm, map)?
            } else if let Some(value) = template.as_ref().and_then(|t| t.rect) {
                value
            } else {
                self.warn(
                    "An object without geometry or a matching layout placeholder was skipped",
                );
                continue;
            };
            let rotation = xfrm
                .and_then(|n| n.attribute("rot"))
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|f| f.is_finite())
                .unwrap_or(0.0)
                / 60000.0;
            if xfrm.is_some_and(|n| {
                n.attribute("flipH") == Some("1") || n.attribute("flipV") == Some("1")
            }) {
                self.warn("Shape and picture reflections are not converted");
            }
            if shape.descendants().any(|n| {
                n.has_tag_name("videoFile")
                    || n.has_tag_name("audioFile")
                    || n.has_tag_name("oleObj")
            }) {
                self.warn("Embedded video, audio and OLE are not imported; only a saved picture preview may be retained");
            }
            if kind == "pic" {
                if let Some(fill) = child(shape, "blipFill") {
                    if child(fill, "srcRect").is_some() {
                        self.warn("Picture crop is not converted; the complete image is retained");
                    }
                    if let Some(blip) = child(fill, "blip") {
                        let embedded = relationship_id(blip, "embed");
                        if let Some(id) = embedded {
                            let relationship = rels.get(id).ok_or_else(|| {
                                Error::Invalid("picture relationship Id is missing".into())
                            })?;
                            if !relationship.kind.ends_with("/image") {
                                return Err(Error::Invalid(
                                    "picture relationship is not an image".into(),
                                ));
                            }
                            if let Some(target) = &relationship.target {
                                if let Some(path) = self.asset(target)? {
                                    let opacity = child(blip, "alphaModFix")
                                        .and_then(|n| n.attribute("amt"))
                                        .and_then(|s| s.parse::<f32>().ok())
                                        .map(|a| (a / 100000.0).clamp(0.0, 1.0))
                                        .unwrap_or(1.0);
                                    out.push(object(
                                        name,
                                        bounds,
                                        rotation,
                                        ObjectContent::Image { path, opacity },
                                    ));
                                }
                            } else {
                                self.warn(
                                    "External picture relationships are not fetched or imported",
                                );
                            }
                        } else {
                            self.warn("Linked or missing pictures are not fetched or imported");
                        }
                    }
                }
                continue;
            }
            let geometry = sppr
                .and_then(|n| child(n, "prstGeom"))
                .and_then(|n| n.attribute("prst"));
            let shape_kind = match geometry {
                Some("ellipse") => ShapeKind::Ellipse,
                Some("line") => ShapeKind::Line,
                Some("roundRect") => ShapeKind::RoundedRectangle { radius: 17 },
                Some("triangle") => ShapeKind::Triangle,
                Some("rtTriangle") => ShapeKind::RightTriangle,
                Some("diamond") => ShapeKind::Diamond,
                Some("pentagon") => ShapeKind::Polygon { sides: 5 },
                Some("hexagon") => ShapeKind::Polygon { sides: 6 },
                Some("heptagon") => ShapeKind::Polygon { sides: 7 },
                Some("octagon") => ShapeKind::Polygon { sides: 8 },
                Some("decagon") => ShapeKind::Polygon { sides: 10 },
                Some("dodecagon") => ShapeKind::Polygon { sides: 12 },
                Some("rightArrow") => ShapeKind::Arrow,
                Some("leftRightArrow") => ShapeKind::DoubleArrow,
                Some("star4") => ShapeKind::Star {
                    points: 4,
                    depth: 40,
                },
                Some("star5") => ShapeKind::Star {
                    points: 5,
                    depth: 38,
                },
                Some("star6") => ShapeKind::Star {
                    points: 6,
                    depth: 58,
                },
                Some("star7") => ShapeKind::Star {
                    points: 7,
                    depth: 55,
                },
                Some("star8") => ShapeKind::Star {
                    points: 8,
                    depth: 60,
                },
                Some("star10") => ShapeKind::Star {
                    points: 10,
                    depth: 60,
                },
                Some("star12") => ShapeKind::Star {
                    points: 12,
                    depth: 60,
                },
                Some("star16") => ShapeKind::Star {
                    points: 16,
                    depth: 65,
                },
                Some("star24") => ShapeKind::Star {
                    points: 24,
                    depth: 70,
                },
                Some("star32") => ShapeKind::Star {
                    points: 32,
                    depth: 70,
                },
                Some("rect") | None => {
                    if kind == "cxnSp" {
                        ShapeKind::Line
                    } else {
                        ShapeKind::Rectangle
                    }
                }
                Some(_) => {
                    self.warn(
                        "Unsupported preset geometry is approximated by an editable rectangle",
                    );
                    ShapeKind::Rectangle
                }
            };
            if shape_kind.is_extended()
                && sppr
                    .and_then(|n| child(n, "prstGeom"))
                    .and_then(|n| child(n, "avLst"))
                    .is_some_and(|n| n.children().any(|c| c.is_element()))
            {
                self.warn(
                    "Custom preset adjustments are approximated using the default editable shape",
                );
            }
            if sppr.is_some_and(|n| child(n, "custGeom").is_some()) {
                self.warn("Custom shape geometry is approximated by an editable rectangle");
            }
            let style = child(shape, "style");
            let style_color = |name: &str| {
                style
                    .and_then(|n| child(n, name))
                    .filter(|n| n.attribute("idx") != Some("0"))
                    .and_then(|n| n.children().find(Node::is_element))
                    .and_then(|n| self.theme.color(n))
            };
            let style_fill = style_color("fillRef");
            let style_stroke = style_color("lnRef");
            let fill = sppr
                .and_then(|n| child(n, "solidFill"))
                .and_then(|n| self.theme.color(n))
                .or(style_fill)
                .unwrap_or([0; 4]);
            if sppr.is_some_and(|n| {
                child(n, "gradFill").is_some()
                    || child(n, "pattFill").is_some()
                    || child(n, "blipFill").is_some()
            }) {
                self.warn("Gradient, patterned and picture shape fills are not converted");
            }
            let line = sppr.and_then(|n| child(n, "ln"));
            let stroke = line
                .and_then(|n| child(n, "solidFill"))
                .and_then(|n| self.theme.color(n))
                .or(style_stroke)
                .unwrap_or([0; 4]);
            if style.is_some() {
                self.warn("Theme shape style effects are simplified to solid fill and line colors");
            }
            let stroke_width = line
                .and_then(|n| n.attribute("w"))
                .and_then(|s| s.parse::<f32>().ok())
                .map(|v| v / 12700.0)
                .unwrap_or(1.0);
            if fill[3] != 0 || stroke[3] != 0 || shape_kind == ShapeKind::Line {
                out.push(object(
                    name,
                    bounds,
                    rotation,
                    ObjectContent::Shape {
                        shape: shape_kind,
                        fill,
                        stroke,
                        stroke_width,
                    },
                ));
            }
            if let Some(body) = child(shape, "txBody") {
                let mut inherited = template
                    .as_ref()
                    .map(|t| t.defaults.clone())
                    .unwrap_or_else(|| defaults.clone());
                if let Some(fontref) = style.and_then(|n| child(n, "fontRef")) {
                    inherited.font = if fontref.attribute("idx") == Some("major") {
                        self.theme.major_font.clone()
                    } else {
                        self.theme.minor_font.clone()
                    };
                    if let Some(color) = fontref
                        .children()
                        .find(Node::is_element)
                        .and_then(|n| self.theme.color(n))
                    {
                        inherited.color = color;
                    }
                }
                let (mut text, warnings) = text::body(body, &inherited, &self.theme);
                for warning in warnings {
                    self.warn(warning);
                }
                if text.text.is_empty() {
                    continue;
                }
                let font_scale = (map.sy * 12700.0).abs();
                text.font_size *= font_scale;
                for span in &mut text.spans {
                    if let Some(size) = &mut span.font_size {
                        *size *= font_scale;
                    }
                }
                let mut text_bounds = bounds;
                let bodypr = child(body, "bodyPr");
                let inset = |name: &str, default: f32| {
                    bodypr
                        .and_then(|n| n.attribute(name))
                        .and_then(|s| s.parse::<f32>().ok())
                        .filter(|f| f.is_finite())
                        .unwrap_or(default)
                        / 12700.0
                };
                let left = inset("lIns", 91440.0);
                let right = inset("rIns", 91440.0);
                let top = inset("tIns", 45720.0);
                let bottom = inset("bIns", 45720.0);
                text_bounds.x += left;
                text_bounds.y += top;
                text_bounds.width = (text_bounds.width - left - right).max(0.0);
                text_bounds.height = (text_bounds.height - top - bottom).max(0.0);
                if bodypr.and_then(|n| n.attribute("anchor")) != Some("ctr") {
                    self.warn("Non-centered PowerPoint vertical text alignment is currently centered in the converted text box");
                }
                if bodypr.is_some_and(|n| {
                    n.attribute("vert").is_some_and(|v| v != "horz")
                        || n.attribute("numCol").is_some_and(|v| v != "1")
                }) {
                    self.warn("Vertical text and multiple text columns are not converted");
                }
                if bodypr.is_some_and(|n| {
                    child(n, "normAutofit").is_some() || child(n, "spAutoFit").is_some()
                }) {
                    self.warn(
                        "PowerPoint text autofit is not converted; saved font sizes are used",
                    );
                }
                out.push(object(
                    name,
                    text_bounds,
                    rotation,
                    ObjectContent::Text { text },
                ));
            }
            if shape
                .descendants()
                .any(|n| n.has_tag_name("effectLst") || n.has_tag_name("effectDag"))
            {
                self.warn("Shape shadows, glows, 3D and other effects are not converted");
            }
        }
        let _ = part;
        Ok(())
    }
}
