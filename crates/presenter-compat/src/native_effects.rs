//! Paragraph and shadow changes do not rewrite the RTF or other attributes.
use super::*;
use presenter_core::{LineTransform, TextEffects};
pub(super) fn capital(c: TextCapitalization) -> u64 {
    match c {
        TextCapitalization::None => 0,
        TextCapitalization::AllCaps => 1,
        TextCapitalization::TitleCase => 3,
        TextCapitalization::StartCase => 4,
    }
}
fn transform(c: LineTransform) -> u64 {
    match c {
        LineTransform::None => 0,
        LineTransform::SingleLine => 1,
        LineTransform::WordPerLine => 2,
        LineTransform::CharacterPerLine => 3,
        LineTransform::Replace => 4,
    }
}
pub(super) fn decode(t: &Message, a: &Message) -> TextEffects {
    let default = TextEffects::default();
    let get = |m: &Message, n, d: f32| {
        let v = m.double(n, f64::from(d)) as f32;
        if v.is_finite() { v } else { d }
    };
    let mut fx = TextEffects {
        tracking: get(a, 7, 0.),
        underline: a.child(4).is_ok_and(|v| v.uint(1) != 0),
        strikethrough: a.child(9).is_ok_and(|v| v.uint(1) != 0),
        outline_width: get(a, 11, 0.).abs(),
        outline_color: color_field(a, 12, default.outline_color).unwrap_or(default.outline_color),
        transform: match t.uint(10) {
            1 => LineTransform::SingleLine,
            2 => LineTransform::WordPerLine,
            3 => LineTransform::CharacterPerLine,
            4 => LineTransform::Replace,
            _ => LineTransform::None,
        },
        ..default
    };
    if t.field(11).is_some() && t.text(11).len() <= 1024 {
        fx.delimiter = t.text(11);
    }
    if let Ok(sh) = t.child(4) {
        fx.shadow = sh.uint(7) != 0;
        fx.shadow_angle = get(&sh, 2, fx.shadow_angle);
        fx.shadow_offset = get(&sh, 3, fx.shadow_offset);
        fx.shadow_radius = get(&sh, 4, fx.shadow_radius);
        fx.shadow_color = color_field(&sh, 5, fx.shadow_color).unwrap_or(fx.shadow_color);
        fx.shadow_opacity = get(&sh, 6, fx.shadow_opacity).clamp(0., 1.);
    }
    fx
}
fn update_color(m: &mut Message, n: u32, a: Color, b: Color) -> Result<()> {
    if a != b {
        let mut color = m.child(n)?;
        for i in 0..4 {
            let k = i as u32 + 1;
            if a[i] != b[i] || m.field(n).is_none() {
                require_scalar_wire(&color, k, 5)?;
                color.set_float(k, f32::from(a[i]) / 255.);
            }
        }
        m.set_child(n, &color);
    }
    Ok(())
}
pub(super) fn patch(t: &mut Message, n: &TextEffects, o: &TextEffects) -> Result<()> {
    if n == o {
        return Ok(());
    }
    if n.transform != o.transform {
        require_scalar_wire(t, 10, 0)?;
        if t.uint(10) > 4 {
            return Err(CompatError::Unsupported(
                "unrecognized line transformation".into(),
            ));
        }
        t.set_uint(10, transform(n.transform));
    }
    if n.delimiter != o.delimiter
        || n.transform == LineTransform::Replace && o.transform != n.transform
    {
        require_scalar_wire(t, 11, 2)?;
        t.set_text(11, &n.delimiter);
    }
    if n.shadow != o.shadow
        || n.shadow_angle != o.shadow_angle
        || n.shadow_offset != o.shadow_offset
        || n.shadow_radius != o.shadow_radius
        || n.shadow_opacity != o.shadow_opacity
        || n.shadow_color != o.shadow_color
    {
        let mut shadow = t.child(4)?;
        let initialize = t.field(4).is_none() || n.shadow && !o.shadow;
        for (k, a, b) in [
            (2, n.shadow_angle, o.shadow_angle),
            (3, n.shadow_offset, o.shadow_offset),
            (4, n.shadow_radius, o.shadow_radius),
            (6, n.shadow_opacity, o.shadow_opacity),
        ] {
            if a != b || initialize && shadow.field(k).is_none() {
                require_scalar_wire(&shadow, k, 1)?;
                shadow.set_double(k, f64::from(a));
            }
        }
        if n.shadow != o.shadow {
            require_scalar_wire(&shadow, 7, 0)?;
            shadow.set_uint(7, u64::from(n.shadow));
        }
        if shadow.field(5).is_none() {
            shadow.set_child(5, &color_message(n.shadow_color));
        } else {
            update_color(&mut shadow, 5, n.shadow_color, o.shadow_color)?;
        }
        t.set_child(4, &shadow);
    }
    if n.underline != o.underline
        || n.strikethrough != o.strikethrough
        || n.tracking != o.tracking
        || n.outline_width != o.outline_width
        || n.outline_color != o.outline_color
    {
        let mut a = t.child(3)?;
        for (k, new, old) in [
            (4, n.underline, o.underline),
            (9, n.strikethrough, o.strikethrough),
        ] {
            if new != old {
                let mut line = a.child(k)?;
                require_scalar_wire(&line, 1, 0)?;
                line.set_uint(1, u64::from(new));
                a.set_child(k, &line);
            }
        }
        if n.tracking != o.tracking {
            require_scalar_wire(&a, 7, 1)?;
            a.set_double(7, n.tracking as f64);
        }
        if n.outline_width != o.outline_width {
            require_scalar_wire(&a, 11, 1)?;
            a.set_double(11, n.outline_width as f64);
        }
        if a.field(12).is_none() && n.outline_width > 0. {
            a.set_child(12, &color_message(n.outline_color));
        } else {
            update_color(&mut a, 12, n.outline_color, o.outline_color)?;
        }
        t.set_child(3, &a);
    }
    Ok(())
}
