//! Modeled RTF character styles and conservative text replacement.
//! Original controls/destinations remain in the native byte envelope.
use crate::{CompatError, Result};
use presenter_core::{Color, RichText, TextSpan};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    size: f32,
    color: Color,
    // Properties without a model are compared to prevent rewriting mixed runs.
    opaque: BTreeMap<Vec<u8>, i64>,
}
impl Style {
    fn base(text: &RichText) -> Self {
        Self {
            bold: text.bold,
            italic: text.italic,
            size: text.font_size,
            color: text.color,
            opaque: BTreeMap::new(),
        }
    }
}
#[derive(Clone)]
struct State {
    skip: bool,
    uc: usize,
    codepage: u16,
    style: Style,
}
struct Decoded {
    text: String,
    runs: Vec<(Range<usize>, Style)>,
    visible: Vec<Range<usize>>,
    complex: bool,
}
impl Decoded {
    fn push(&mut self, s: &str, style: &Style) {
        if s.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(s);
        if let Some((range, prior)) = self.runs.last_mut()
            && prior == style
        {
            range.end = self.text.len();
        } else {
            self.runs.push((start..self.text.len(), style.clone()));
        }
    }
    fn flush(&mut self, units: &mut Vec<u16>, style: &Style) {
        if !units.is_empty() {
            self.push(&String::from_utf16_lossy(units), style);
            units.clear();
        }
    }
}
fn colors(input: &[u8]) -> Vec<Option<Color>> {
    let Some(start) = input.windows(10).position(|w| w == b"{\\colortbl") else {
        return vec![];
    };
    let end = input[start..]
        .iter()
        .position(|b| *b == b'}')
        .map(|i| i + start)
        .unwrap_or(input.len());
    input[start + 10..end]
        .split(|b| *b == b';')
        .map(|entry| {
            let mut color = [0, 0, 0, 255];
            let mut present = false;
            for (component, word) in [b"\\red".as_slice(), b"\\green", b"\\blue"]
                .into_iter()
                .enumerate()
            {
                if let Some(i) = entry.windows(word.len()).position(|w| w == word) {
                    let n = entry[i + word.len()..]
                        .iter()
                        .take_while(|b| b.is_ascii_digit())
                        .copied()
                        .collect::<Vec<_>>();
                    color[component] = std::str::from_utf8(&n)
                        .unwrap_or("")
                        .parse::<u16>()
                        .unwrap_or(0)
                        .min(255) as u8;
                    present = true;
                }
            }
            present.then_some(color)
        })
        .collect()
}
fn character_control(word: &[u8]) -> bool {
    matches!(
        word,
        b"f" | b"ul"
            | b"ulc"
            | b"ulnone"
            | b"strike"
            | b"striked"
            | b"caps"
            | b"scaps"
            | b"outl"
            | b"up"
            | b"nosupersub"
            | b"super"
            | b"sub"
            | b"highlight"
            | b"cb"
            | b"expnd"
            | b"expndtw"
            | b"kerning"
            | b"strokec"
            | b"strokewidth"
            | b"CocoaLigature"
    )
}
fn paragraph_control(word: &[u8]) -> bool {
    matches!(
        word,
        b"qc"
            | b"ql"
            | b"qr"
            | b"qj"
            | b"sl"
            | b"slmult"
            | b"slleading"
            | b"li"
            | b"ri"
            | b"fi"
            | b"ls"
            | b"ilvl"
            | b"sb"
            | b"sa"
            | b"tx"
            | b"partightenfactor"
            | b"pardirnatural"
            | b"pardeftab"
    )
}
fn global_header_control(word: &[u8]) -> bool {
    matches!(
        word,
        b"rtf"
            | b"ansi"
            | b"mac"
            | b"pc"
            | b"pca"
            | b"deff"
            | b"adeff"
            | b"deflang"
            | b"deflangfe"
            | b"adeflang"
            | b"viewkind"
            | b"viewscale"
            | b"viewzk"
            | b"viewbksp"
            | b"deftab"
            | b"paperw"
            | b"paperh"
            | b"margl"
            | b"margr"
            | b"margt"
            | b"margb"
            | b"cocoartf"
            | b"cocoasubrtf"
            | b"cocoatextscaling"
            | b"cocoaplatform"
    )
}
fn parse(input: &[u8], base: &RichText) -> Result<Decoded> {
    if !input.starts_with(b"{\\rtf") {
        return Err(CompatError::Unsupported("text payload is not RTF".into()));
    }
    let palette = colors(input);
    let mut state = State {
        skip: false,
        uc: 1,
        codepage: 1252,
        style: Style::base(base),
    };
    let mut stack = vec![];
    let mut decoded = Decoded {
        text: String::new(),
        runs: vec![],
        visible: vec![],
        complex: false,
    };
    let mut at = 0;
    let mut fallback = 0;
    let mut units = vec![];
    let mut unit_style = state.style.clone();
    while at < input.len() {
        let start = at;
        let b = input[at];
        at += 1;
        match b {
            b'{' => {
                if stack.len() > 128 {
                    return Err(CompatError::Malformed("RTF nesting limit".into()));
                }
                stack.push(state.clone());
            }
            b'}' => {
                decoded.flush(&mut units, &unit_style);
                state = stack
                    .pop()
                    .ok_or_else(|| CompatError::Malformed("unbalanced RTF group".into()))?;
            }
            b'\\' => {
                let c = *input
                    .get(at)
                    .ok_or_else(|| CompatError::Malformed("truncated RTF escape".into()))?;
                at += 1;
                if c == b'*' {
                    state.skip = true;
                    continue;
                }
                if matches!(c, b'\\' | b'{' | b'}' | b'\'') || !c.is_ascii_alphabetic() {
                    let mut literal = None;
                    if c == b'\'' {
                        let hex = input
                            .get(at..at + 2)
                            .ok_or_else(|| CompatError::Malformed("RTF hex".into()))?;
                        at += 2;
                        let byte = u8::from_str_radix(
                            std::str::from_utf8(hex)
                                .map_err(|_| CompatError::Malformed("RTF hex".into()))?,
                            16,
                        )
                        .map_err(|_| CompatError::Malformed("RTF hex".into()))?;
                        let enc = if state.codepage == 1251 {
                            encoding_rs::WINDOWS_1251
                        } else {
                            encoding_rs::WINDOWS_1252
                        };
                        literal = Some(enc.decode_without_bom_handling(&[byte]).0.into_owned());
                    } else if matches!(c, b'\\' | b'{' | b'}') {
                        literal = Some((c as char).to_string());
                    } else if c == b'~' {
                        literal = Some("\u{a0}".into());
                    } else if c == b'_' {
                        literal = Some("\u{2011}".into());
                    }
                    if !state.skip && literal.is_none() {
                        // Unknown control symbols may be positional (for example an
                        // optional hyphen). They cannot be moved behind replacement text.
                        decoded.complex = true;
                    }
                    if fallback > 0 {
                        fallback -= 1;
                        decoded.visible.push(start..at);
                    } else if !state.skip
                        && let Some(s) = literal
                    {
                        decoded.flush(&mut units, &unit_style);
                        decoded.push(&s, &state.style);
                        decoded.visible.push(start..at);
                    }
                    continue;
                }
                let ws = at - 1;
                while at < input.len() && input[at].is_ascii_alphabetic() {
                    at += 1;
                }
                let word = &input[ws..at];
                let neg = input.get(at) == Some(&b'-');
                if neg {
                    at += 1;
                }
                let ns = at;
                while at < input.len() && input[at].is_ascii_digit() {
                    at += 1;
                }
                let has_number = ns != at;
                let n = std::str::from_utf8(&input[ns..at])
                    .unwrap_or("")
                    .parse::<i64>()
                    .unwrap_or(0)
                    * if neg { -1 } else { 1 };
                if input.get(at) == Some(&b' ') {
                    at += 1;
                }
                match word {
                    b"fonttbl" | b"colortbl" | b"stylesheet" | b"info" | b"pict" | b"object"
                    | b"header" | b"footer" | b"fldinst" | b"listtable" | b"listoverridetable"
                    | b"xmlopen" | b"xmlclose" => state.skip = true,
                    b"ansicpg" => state.codepage = n as u16,
                    b"uc" => state.uc = n.clamp(0, 32) as usize,
                    b"u" if !state.skip => {
                        if unit_style != state.style {
                            decoded.flush(&mut units, &unit_style);
                        }
                        unit_style = state.style.clone();
                        units.push(n as u16);
                        fallback = state.uc;
                        decoded.visible.push(start..at);
                    }
                    b"bin" => {
                        let count = usize::try_from(n)
                            .map_err(|_| CompatError::Malformed("RTF binary size".into()))?;
                        at = at
                            .checked_add(count)
                            .filter(|end| *end <= input.len())
                            .ok_or_else(|| CompatError::Malformed("RTF binary payload".into()))?;
                        decoded.complex = true;
                    }
                    _ if state.skip => {}
                    b"b" | b"i" | b"fs" | b"cf" | b"plain" => {
                        decoded.flush(&mut units, &unit_style);
                        match word {
                            b"b" => state.style.bold = !has_number || n != 0,
                            b"i" => state.style.italic = !has_number || n != 0,
                            b"fs" if n > 0 => state.style.size = n as f32 / 2.,
                            b"cf" => {
                                if let Some(Some(c)) =
                                    usize::try_from(n).ok().and_then(|i| palette.get(i))
                                {
                                    state.style.color = [c[0], c[1], c[2], base.color[3]];
                                }
                            }
                            b"plain" => state.style = Style::base(base),
                            _ => {}
                        }
                    }
                    b"par" | b"line" | b"tab" | b"emdash" | b"endash" => {
                        decoded.flush(&mut units, &unit_style);
                        let s = match word {
                            b"par" | b"line" => "\n",
                            b"tab" => "\t",
                            b"emdash" => "—",
                            _ => "–",
                        };
                        decoded.push(s, &state.style);
                        decoded.visible.push(start..at);
                    }
                    b"field" | b"fldrslt" | b"listtext" => decoded.complex = true,
                    b"pard" => {
                        decoded.flush(&mut units, &unit_style);
                        // Paragraph reset must restore its opaque formatting as well.
                        // Keeping the old alignment here would make qc -> pard look uniform.
                        state
                            .style
                            .opaque
                            .retain(|word, _| !paragraph_control(word));
                    }
                    // Known formatting controls without a Core model are compared as
                    // opaque state. A parameterless toggle means ON, never the same as 0.
                    word if character_control(word) || paragraph_control(word) => {
                        decoded.flush(&mut units, &unit_style);
                        state
                            .style
                            .opaque
                            .insert(word.to_vec(), if has_number { n } else { 1 });
                    }
                    word if global_header_control(word) && decoded.visible.is_empty() => {}
                    _ => {
                        decoded.flush(&mut units, &unit_style);
                        state
                            .style
                            .opaque
                            .insert(word.to_vec(), if has_number { n } else { 1 });
                        // Unknown commands can consume characters, delimit runs or carry
                        // position-dependent vendor semantics. Equal visible modeled style
                        // is not proof that replacing those positions is safe. Starred and
                        // recognized skipped destinations were handled above.
                        decoded.complex = true;
                    }
                }
            }
            b'\r' | b'\n' => {}
            _ => {
                if fallback > 0 {
                    fallback -= 1;
                    decoded.visible.push(start..at);
                } else if !state.skip {
                    decoded.flush(&mut units, &unit_style);
                    let s = if b < 128 {
                        (b as char).to_string()
                    } else {
                        let enc = if state.codepage == 1251 {
                            encoding_rs::WINDOWS_1251
                        } else {
                            encoding_rs::WINDOWS_1252
                        };
                        enc.decode_without_bom_handling(&[b]).0.into_owned()
                    };
                    decoded.push(&s, &state.style);
                    decoded.visible.push(start..at);
                }
            }
        }
    }
    decoded.flush(&mut units, &unit_style);
    if !stack.is_empty() {
        return Err(CompatError::Malformed("unbalanced RTF groups".into()));
    }
    Ok(decoded)
}

pub(crate) fn decode_rich(input: &[u8], base: &RichText) -> Result<RichText> {
    let decoded = parse(input, base)?;
    let mut rich = base.clone();
    rich.text = decoded.text;
    rich.spans.clear();
    for (range, style) in decoded.runs {
        let span = TextSpan {
            start: range.start,
            end: range.end,
            color: (style.color != base.color).then_some(style.color),
            font_size: (style.size != base.font_size).then_some(style.size),
            bold: (style.bold != base.bold).then_some(style.bold),
            italic: (style.italic != base.italic).then_some(style.italic),
        };
        if span.color.is_some()
            || span.font_size.is_some()
            || span.bold.is_some()
            || span.italic.is_some()
        {
            rich.spans.push(span);
        }
    }
    Ok(rich)
}

/// Replace only visible text tokens. Every original formatting control, metadata
/// destination and byte outside those tokens is retained. Mixed character runs,
/// fields and lists are refused because their positions carry additional meaning.
pub(crate) fn replace_uniform(
    input: &[u8],
    old: &RichText,
    new: &RichText,
) -> Result<Option<Vec<u8>>> {
    let mut old_style = old.clone();
    old_style.text.clear();
    old_style.spans.clear();
    old_style.fit = presenter_core::TextFit::None;
    old_style.vertical_align = presenter_core::TextVerticalAlign::default();
    old_style.insets = presenter_core::TextInsets::default();
    old_style.capitalization = presenter_core::TextCapitalization::None;
    let mut new_style = new.clone();
    new_style.text.clear();
    new_style.spans.clear();
    new_style.fit = presenter_core::TextFit::None;
    new_style.vertical_align = presenter_core::TextVerticalAlign::default();
    new_style.insets = presenter_core::TextInsets::default();
    new_style.capitalization = presenter_core::TextCapitalization::None;
    if old_style != new_style || !old.spans.is_empty() || !new.spans.is_empty() {
        return Ok(None);
    }
    let decoded = parse(input, old)?;
    if decoded.text != old.text
        || decoded.runs.len() != 1
        || decoded.complex
        || decoded.visible.is_empty()
    {
        return Ok(None);
    }
    let escaped = super::rtf::encode(&new.text);
    let prefix = b"{\\rtf1\\ansi\\ansicpg1252\\uc1 ";
    // Explicitly scope uc1 so the inserted fallback bytes are valid even if the
    // imported document uses uc0 or another Unicode fallback count.
    let mut replacement = b"{\\uc1 ".to_vec();
    replacement.extend_from_slice(&escaped[prefix.len()..]);
    let mut out = Vec::with_capacity(input.len() + replacement.len());
    let mut at = 0;
    for (i, range) in decoded.visible.iter().enumerate() {
        out.extend_from_slice(&input[at..range.start]);
        if i == 0 {
            out.extend_from_slice(&replacement);
        }
        at = range.end;
    }
    out.extend_from_slice(&input[at..]);
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_rtf_ranges_surrogates_color_and_group_restore() {
        let base = RichText {
            font_size: 48.,
            color: [255; 4],
            ..Default::default()
        };
        let source=br"{\rtf0\ansi\ansicpg1251{\fonttbl\f0\fnil Arial;}{\colortbl;\red255\green255\blue255;\red255\green0\blue0;}\uc1\f0\fs96\cf1 A {\b\i\fs120\cf2 \u1041?\u-10179?\u-8704?}\b0  tail}";
        let rich = decode_rich(source, &base).unwrap();
        assert_eq!(rich.text, "A Б😀 tail");
        let span = &rich.spans[0];
        assert_eq!(&rich.text[span.start..span.end], "Б😀");
        assert_eq!(span.bold, Some(true));
        assert_eq!(span.italic, Some(true));
        assert_eq!(span.font_size, Some(60.));
        assert_eq!(span.color, Some([255, 0, 0, 255]));
        assert_eq!(rich.spans.len(), 1);
    }
    #[test]
    fn canonical_overlapping_ranges_preserve_effective_style() {
        let mut rich = RichText {
            text: "Привет 😀 world".into(),
            font_size: 48.,
            ..Default::default()
        };
        rich.spans = vec![
            TextSpan {
                start: 0,
                end: rich.text.len(),
                bold: Some(true),
                italic: None,
                color: None,
                font_size: None,
            },
            TextSpan {
                start: 13,
                end: 17,
                bold: None,
                italic: Some(true),
                color: Some([255, 0, 0, 255]),
                font_size: Some(60.),
            },
        ];
        assert_eq!(&rich.text[13..17], "😀");
        let raw = crate::rtf::encode_rich(&rich);
        let decoded = decode_rich(&raw, &rich).unwrap();
        assert_eq!(decoded.text, rich.text);
        let emoji = decoded
            .spans
            .iter()
            .find(|s| s.start == 13 && s.end == 17)
            .unwrap();
        assert_eq!(emoji.bold, Some(true));
        assert_eq!(emoji.italic, Some(true));
        assert_eq!(emoji.color, Some([255, 0, 0, 255]));
    }
    #[test]
    fn uniform_text_edit_retains_unknown_destinations_and_controls() {
        let base = RichText {
            text: "Old\ntext".into(),
            font_size: 48.,
            bold: false,
            color: [255; 4],
            ..Default::default()
        };
        let source=br"{\rtf0\ansi\uc0{\*\customnative abc123}{\fonttbl\f0 Arial;}\fs96\b0\kerning0 Old\line text}";
        let new = RichText {
            text: "Новый 😀\nтекст {one}".into(),
            ..base.clone()
        };
        let out = replace_uniform(source, &base, &new).unwrap().unwrap();
        assert!(
            out.windows(b"{\\*\\customnative abc123}".len())
                .any(|w| w == b"{\\*\\customnative abc123}")
        );
        assert!(out.windows(b"\\kerning0".len()).any(|w| w == b"\\kerning0"));
        assert_eq!(crate::rtf::decode(&out).unwrap(), new.text);
        assert_eq!(decode_rich(&out, &new).unwrap().text, new.text);
    }
    #[test]
    fn uniform_replacement_refuses_mixed_unknown_font_or_field_runs() {
        let base = RichText {
            text: "one two".into(),
            ..Default::default()
        };
        let new = RichText {
            text: "changed".into(),
            ..base.clone()
        };
        for source in [
            br"{\rtf1\f0 one \f1 two}".as_slice(),
            br"{\rtf1 one {\field{\fldrslt two}}}",
        ] {
            assert!(replace_uniform(source, &base, &new).unwrap().is_none());
        }
    }
}

#[cfg(test)]
mod opaque_safety_tests {
    use super::*;
    fn edited(source: &[u8]) -> Option<Vec<u8>> {
        let mut old = RichText::default();
        old.text = decode_rich(source, &old).unwrap().text;
        replace_uniform(
            source,
            &old,
            &RichText {
                text: "replacement".into(),
                ..old.clone()
            },
        )
        .unwrap()
    }
    #[test]
    fn unmodeled_toggles_and_generic_unknown_controls_cannot_flatten_mixed_runs() {
        for source in [
            br"{\rtf1\caps one \caps0 two}".as_slice(),
            br"{\rtf1\scaps one \scaps0 two}",
            br"{\rtf1\strike one \strike0 two}",
            br"{\rtf1\vendorToggle one \vendorToggle0 two}",
            br"{\rtf1\vendorToggle1 all text}",
            br"{\rtf1 one\-two}",
            br"{\rtf1\qc one \pard two}",
        ] {
            assert!(
                edited(source).is_none(),
                "unsafe replacement accepted: {}",
                String::from_utf8_lossy(source)
            );
        }
    }
    #[test]
    fn known_uniform_opaque_state_and_skipped_vendor_destinations_are_preserved() {
        for source in [br"{\rtf1\caps all text}".as_slice(), br"{\rtf1\scaps all text}", br"{\rtf1\strike all text}", br"{\rtf1{\*\vendorToggle\vendorUnknown123 opaque metadata}\pard\qc one\par\pard\qc two}"] {
            let out = edited(source).expect("uniform known formatting should remain editable"); assert_eq!(crate::rtf::decode(&out).unwrap(), "replacement");
            assert!(out.windows(4).any(|w| w == b"rtf1"));
            if source.windows(13).any(|w| w == b"vendorUnknown") { assert!(out.windows(16).any(|w| w == b"vendorUnknown123")); }
        }
    }
    #[test]
    fn opaque_style_and_unknown_destinations_survive_group_restore_without_rewrite() {
        let source = br"{\rtf1\caps one {\caps0 two} three}";
        let old = RichText {
            text: "one two three".into(),
            ..Default::default()
        };
        assert_eq!(decode_rich(source, &old).unwrap().text, old.text);
        assert!(
            replace_uniform(
                source,
                &old,
                &RichText {
                    text: "changed".into(),
                    ..old.clone()
                }
            )
            .unwrap()
            .is_none()
        );
        // No-op native export bypasses replacement and preserves all unknown commands.
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides.truncate(1);
        if let presenter_core::ObjectContent::Text { text } = &mut p.slides[0].objects[0].content {
            text.text = old.text;
        }
        let mut root =
            crate::wire::Message::parse(&crate::export_presentation(&p).unwrap()).unwrap();
        let mut cue = root.child(13).unwrap();
        let mut action = cue.child(10).unwrap();
        let mut slide_type = action.child(23).unwrap();
        let mut ps = slide_type.child(2).unwrap();
        let mut base = ps.child(1).unwrap();
        let mut wrapper = base.child(1).unwrap();
        let mut graphic = wrapper.child(1).unwrap();
        let mut text = graphic.child(13).unwrap();
        text.set(5, 2, source.to_vec());
        graphic.set_child(13, &text);
        wrapper.set_child(1, &graphic);
        base.set_child(1, &wrapper);
        ps.set_child(1, &base);
        slide_type.set_child(2, &ps);
        action.set_child(23, &slide_type);
        cue.set_child(10, &action);
        root.set_child(13, &cue);
        let bytes = root.encode();
        let native = crate::ProDocument::parse(&bytes).unwrap();
        assert_eq!(native.export(&native.presentation()).unwrap(), bytes);
    }
}
