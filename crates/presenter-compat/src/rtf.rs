//! Text extraction deliberately keeps the original RTF in the native envelope.
use crate::{CompatError, Result};
#[derive(Clone)]
struct State {
    skip: bool,
    uc: usize,
    codepage: u16,
}
pub fn decode(input: &[u8]) -> Result<String> {
    if !input.starts_with(b"{\\rtf") {
        return Err(CompatError::Unsupported("text payload is not RTF".into()));
    }
    let mut stack = vec![];
    let mut state = State {
        skip: false,
        uc: 1,
        codepage: 1252,
    };
    let mut out = String::new();
    let mut at = 0;
    let mut fallback = 0;
    let mut units = vec![];
    fn flush(units: &mut Vec<u16>, out: &mut String) {
        if !units.is_empty() {
            out.push_str(&String::from_utf16_lossy(units));
            units.clear();
        }
    }
    while at < input.len() {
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
                state = stack
                    .pop()
                    .ok_or_else(|| CompatError::Malformed("unbalanced RTF group".into()))?;
            }
            b'\\' => {
                let c = *input
                    .get(at)
                    .ok_or_else(|| CompatError::Malformed("truncated RTF escape".into()))?;
                at += 1;
                if matches!(c, b'\\' | b'{' | b'}') {
                    if fallback > 0 {
                        fallback -= 1;
                    } else if !state.skip {
                        flush(&mut units, &mut out);
                        out.push(c as char);
                    }
                    continue;
                }
                if c == b'*' {
                    state.skip = true;
                    continue;
                }
                if c == b'\'' {
                    if at + 2 > input.len() {
                        return Err(CompatError::Malformed("truncated RTF hex".into()));
                    }
                    let hex = std::str::from_utf8(&input[at..at + 2])
                        .map_err(|_| CompatError::Malformed("RTF hex".into()))?;
                    let byte = u8::from_str_radix(hex, 16)
                        .map_err(|_| CompatError::Malformed("RTF hex".into()))?;
                    at += 2;
                    if fallback > 0 {
                        fallback -= 1;
                    } else if !state.skip {
                        flush(&mut units, &mut out);
                        let enc = if state.codepage == 1251 {
                            encoding_rs::WINDOWS_1251
                        } else {
                            encoding_rs::WINDOWS_1252
                        };
                        out.push_str(&enc.decode_without_bom_handling(&[byte]).0);
                    }
                    continue;
                }
                if !c.is_ascii_alphabetic() {
                    if !state.skip && fallback == 0 {
                        flush(&mut units, &mut out);
                        match c {
                            b'~' => out.push('\u{a0}'),
                            b'_' => out.push('\u{2011}'),
                            b'-' => {}
                            _ => {}
                        }
                    }
                    continue;
                }
                let start = at - 1;
                while at < input.len() && input[at].is_ascii_alphabetic() {
                    at += 1;
                }
                let word = &input[start..at];
                let negative = input.get(at) == Some(&b'-');
                if negative {
                    at += 1;
                }
                let digits = at;
                while at < input.len() && input[at].is_ascii_digit() {
                    at += 1;
                }
                let number = std::str::from_utf8(&input[digits..at])
                    .unwrap_or("")
                    .parse::<i64>()
                    .unwrap_or(0)
                    * if negative { -1 } else { 1 };
                if input.get(at) == Some(&b' ') {
                    at += 1;
                }
                match word {
                    b"fonttbl" | b"colortbl" | b"stylesheet" | b"info" | b"pict" | b"object"
                    | b"header" | b"footer" | b"fldinst" | b"listtable" | b"listoverridetable"
                    | b"xmlopen" | b"xmlclose" => state.skip = true,
                    b"ansicpg" => state.codepage = number as u16,
                    b"uc" => state.uc = number.clamp(0, 32) as usize,
                    b"u" => {
                        if !state.skip {
                            units.push(number as u16);
                            fallback = state.uc;
                        }
                    }
                    b"bin" => {
                        let count = usize::try_from(number)
                            .map_err(|_| CompatError::Malformed("RTF binary size".into()))?;
                        at = at
                            .checked_add(count)
                            .filter(|end| *end <= input.len())
                            .ok_or_else(|| CompatError::Malformed("RTF binary payload".into()))?;
                    }
                    b"par" | b"line" if !state.skip => {
                        flush(&mut units, &mut out);
                        out.push('\n');
                    }
                    b"tab" if !state.skip => {
                        flush(&mut units, &mut out);
                        out.push('\t');
                    }
                    b"emdash" if !state.skip => {
                        flush(&mut units, &mut out);
                        out.push('—');
                    }
                    b"endash" if !state.skip => {
                        flush(&mut units, &mut out);
                        out.push('–');
                    }
                    _ => {}
                }
            }
            b'\r' | b'\n' => {}
            _ => {
                if fallback > 0 {
                    fallback -= 1;
                } else if !state.skip {
                    flush(&mut units, &mut out);
                    if b < 128 {
                        out.push(b as char);
                    } else {
                        let enc = if state.codepage == 1251 {
                            encoding_rs::WINDOWS_1251
                        } else {
                            encoding_rs::WINDOWS_1252
                        };
                        out.push_str(&enc.decode_without_bom_handling(&[b]).0);
                    }
                }
            }
        }
    }
    flush(&mut units, &mut out);
    if !stack.is_empty() {
        return Err(CompatError::Malformed("unbalanced RTF groups".into()));
    }
    Ok(out)
}
pub fn encode(text: &str) -> Vec<u8> {
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\uc1 ");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            '\t' => out.push_str("\\tab "),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{}?", *unit as i16));
                }
            }
        }
    }
    out.push('}');
    out.into_bytes()
}
/// Editing an imported rich RTF run would flatten information we do not model.
/// Our canonical uniform RTF can be rewritten; all other RTF stays byte-exact.
pub fn can_rewrite(input: &[u8], plain: &str) -> bool {
    input == encode(plain)
}
/// Uniform text carries style in both the RTF and protobuf attribute records.
pub fn encode_rich(text: &presenter_core::RichText) -> Vec<u8> {
    let prefix = b"{\\rtf1\\ansi\\ansicpg1252\\uc1 ";
    fn escaped(value: &str, prefix: &[u8]) -> String {
        let body = encode(value);
        String::from_utf8(body[prefix.len()..body.len() - 1].to_vec()).unwrap()
    }
    type Style = (presenter_core::Color, f32, bool, bool);
    let base = (text.color, text.font_size, text.bold, text.italic);
    let mut boundaries = vec![0, text.text.len()];
    for span in &text.spans {
        boundaries.extend([span.start, span.end]);
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    let mut chunks: Vec<(std::ops::Range<usize>, Style)> = vec![];
    for range in boundaries.windows(2) {
        let [start, end] = [range[0], range[1]];
        if start == end
            || !text.text.is_char_boundary(start)
            || !text.text.is_char_boundary(end)
            || end > text.text.len()
        {
            continue;
        }
        let mut style = base;
        for span in &text.spans {
            if span.start <= start && span.end >= end {
                if let Some(v) = span.color {
                    style.0 = v;
                }
                if let Some(v) = span.font_size {
                    style.1 = v;
                }
                if let Some(v) = span.bold {
                    style.2 = v;
                }
                if let Some(v) = span.italic {
                    style.3 = v;
                }
            }
        }
        if let Some((range, previous)) = chunks.last_mut()
            && *previous == style
        {
            range.end = end;
        } else {
            chunks.push((start..end, style));
        }
    }
    let mut colors = vec![text.color];
    for (_, style) in &chunks {
        if !colors.contains(&style.0) {
            colors.push(style.0);
        }
    }
    let font = escaped(&text.font_family, prefix).replace(';', "\\'3b");
    let palette = colors
        .iter()
        .map(|c| format!("\\red{}\\green{}\\blue{};", c[0], c[1], c[2]))
        .collect::<String>();
    let align = match text.align {
        presenter_core::TextAlign::Left => "\\ql",
        presenter_core::TextAlign::Center => "\\qc",
        presenter_core::TextAlign::Right => "\\qr",
        presenter_core::TextAlign::Justify => "\\qj",
    };
    let mut out = format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\uc1{{\\fonttbl{{\\f0\\fnil {font};}}}}{{\\colortbl;{palette}}}\\f0\\fs{}\\cf1{align}\\sl{}\\slmult1\\b{}\\i{} ",
        (text.font_size * 2.).round() as u32,
        (text.line_height * 240.).round() as u32,
        u8::from(text.bold),
        u8::from(text.italic)
    );
    if text.effects.underline {
        out.push_str("\\ul ");
    }
    if text.effects.strikethrough {
        out.push_str("\\strike ");
    }
    for (range, style) in chunks {
        let (color, size, bold, italic) = style;
        let segment = escaped(&text.text[range], prefix);
        if style == base {
            out.push_str(&segment);
        } else {
            let index = colors.iter().position(|c| *c == color).unwrap() + 1;
            out.push_str(&format!(
                "{{\\cf{index}\\fs{}\\b{}\\i{} {segment}}}",
                (size * 2.).round() as u32,
                u8::from(bold),
                u8::from(italic)
            ));
        }
    }
    out.push('}');
    out.into_bytes()
}
pub fn can_rewrite_rich(input: &[u8], text: &presenter_core::RichText) -> bool {
    can_rewrite(input, &text.text) || input == encode_rich(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_and_destinations() {
        let r=br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\uc1 \u1044?\u1086?\u1073?\u1088?\u1086? \u-10179?\u-8704?\par \{test\}}";
        assert_eq!(decode(r).unwrap(), "Добро 😀\n{test}");
    }
    #[test]
    fn canonical_roundtrip() {
        let s = "Кириллица 😀\\ { }\nsecond\tline";
        assert_eq!(decode(&encode(s)).unwrap(), s);
    }
    #[test]
    fn malformed() {
        assert!(decode(br"{\rtf1 missing").is_err());
        assert!(decode(br"{\rtf1 \'ff").is_err());
    }
}
