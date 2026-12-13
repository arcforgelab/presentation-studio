use crate::{TextDefaults, Theme, child};
use presenter_core::{RichText, TextAlign, TextSpan};
use roxmltree::Node;
use std::collections::BTreeSet;
fn properties(node: Node<'_, '_>, base: &TextDefaults, theme: &Theme) -> TextDefaults {
    let mut style = base.clone();
    if let Some(size) = node
        .attribute("sz")
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|n| n.is_finite() && (10.0..=409600.0).contains(n))
    {
        style.size = size / 100.0;
    }
    for (name, target) in [("b", &mut style.bold), ("i", &mut style.italic)] {
        if let Some(value) = node.attribute(name) {
            *target = value == "1" || value == "true";
        }
    }
    if let Some(color) = child(node, "solidFill").and_then(|n| theme.color(n)) {
        style.color = color;
    }
    if let Some(font) = child(node, "latin").and_then(|n| n.attribute("typeface")) {
        style.font = theme.font(font);
    }
    style
}
pub(crate) fn paragraph(node: Node<'_, '_>, base: &TextDefaults, theme: &Theme) -> TextDefaults {
    let mut style = base.clone();
    if let Some(default) = child(node, "defRPr") {
        style = properties(default, &style, theme);
    }
    if let Some(align) = node.attribute("algn") {
        style.align = match align {
            "ctr" => TextAlign::Center,
            "r" => TextAlign::Right,
            _ => TextAlign::Left,
        };
    }
    style
}
pub(crate) fn list_defaults(
    node: Node<'_, '_>,
    level: usize,
    base: &TextDefaults,
    theme: &Theme,
) -> TextDefaults {
    let name = format!("lvl{}pPr", (level + 1).min(9));
    child(node, &name)
        .or_else(|| child(node, "defPPr"))
        .map(|n| paragraph(n, base, theme))
        .unwrap_or_else(|| base.clone())
}
pub(crate) fn body(
    body: Node<'_, '_>,
    base: &TextDefaults,
    theme: &Theme,
) -> (RichText, BTreeSet<String>) {
    let mut warnings = BTreeSet::new();
    let mut result = RichText {
        text: String::new(),
        font_family: base.font.clone(),
        font_size: base.size,
        color: base.color,
        bold: base.bold,
        italic: base.italic,
        align: base.align,
        line_height: 1.2,
        fit: presenter_core::TextFit::None,
        spans: vec![],
        ..Default::default()
    };
    let mut first = true;
    for p in body.children().filter(|n| n.has_tag_name("p")) {
        if !first {
            result.text.push('\n');
        }
        let props = child(p, "pPr");
        let level = props
            .and_then(|n| n.attribute("lvl"))
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let style = child(body, "lstStyle")
            .map(|n| list_defaults(n, level, base, theme))
            .unwrap_or_else(|| base.clone());
        let style = props.map(|n| paragraph(n, &style, theme)).unwrap_or(style);
        if first {
            result.font_family = style.font.clone();
            result.font_size = style.size;
            result.color = style.color;
            result.bold = style.bold;
            result.italic = style.italic;
            result.align = style.align;
        } else if result.align != style.align {
            warnings.insert(
                "Mixed paragraph alignments are flattened to the first paragraph alignment".into(),
            );
        }
        if let Some(props) = props {
            if props.attribute("marL").is_some() || props.attribute("indent").is_some() {
                warnings.insert("Paragraph indents and tab positions are not converted".into());
            }
            if props
                .children()
                .any(|n| n.has_tag_name("spcBef") || n.has_tag_name("spcAft"))
            {
                warnings.insert("Paragraph before/after spacing is not converted".into());
            }
            if let Some(bullet) = child(props, "buChar").and_then(|n| n.attribute("char")) {
                result.text.push_str(bullet);
                result.text.push(' ');
            }
            if child(props, "buAutoNum").is_some() {
                warnings.insert("Automatic paragraph numbering is not converted".into());
            }
            if let Some(spacing) = child(props, "lnSpc") {
                if let Some(percent) = child(spacing, "spcPct")
                    .and_then(|n| n.attribute("val"))
                    .and_then(|v| v.parse::<f32>().ok())
                {
                    let value = percent / 100000.0;
                    if first && value.is_finite() && (0.1..=10.0).contains(&value) {
                        result.line_height = value;
                    } else {
                        warnings.insert("Different paragraph line spacing is not preserved".into());
                    }
                } else {
                    warnings.insert("Fixed paragraph line spacing is not converted".into());
                }
            }
        }
        for run in p.children().filter(Node::is_element) {
            if run.has_tag_name("br") {
                result.text.push('\n');
                continue;
            }
            if !run.has_tag_name("r") && !run.has_tag_name("fld") {
                continue;
            }
            let style = child(run, "rPr")
                .map(|n| properties(n, &style, theme))
                .unwrap_or_else(|| style.clone());
            if style.font != result.font_family {
                warnings.insert(
                    "Different fonts within a text box use its first paragraph font".into(),
                );
            }
            if run.has_tag_name("fld") {
                warnings.insert("Dynamic fields are imported as their saved text".into());
            }
            if let Some(props) = child(run, "rPr") {
                if props.attribute("u").is_some_and(|v| v != "none")
                    || props.attribute("strike").is_some_and(|v| v != "noStrike")
                    || props.attribute("baseline").is_some()
                {
                    warnings.insert(
                        "Underline, strike-through and baseline offsets are not converted".into(),
                    );
                }
                if props.children().any(|n| n.has_tag_name("hlinkClick")) {
                    warnings.insert("Text hyperlinks are not imported or opened".into());
                }
            }
            let start = result.text.len();
            for t in run.children().filter(|n| n.has_tag_name("t")) {
                result.text.push_str(t.text().unwrap_or_default());
            }
            if result.text.len() > start {
                result.spans.push(TextSpan {
                    start,
                    end: result.text.len(),
                    color: Some(style.color),
                    font_size: Some(style.size),
                    bold: Some(style.bold),
                    italic: Some(style.italic),
                });
            }
        }
        first = false;
    }
    (result, warnings)
}
