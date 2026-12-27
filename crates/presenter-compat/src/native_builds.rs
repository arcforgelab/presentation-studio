//! Basic whole-object builds. Effects, links and child builds on imported
//! objects stay in their source messages when editing timing or start options.
use super::*;
use presenter_core::{ObjectBuild, ObjectBuilds, StartBuild};
pub(super) fn read_order(base: &Message) -> HashMap<String, u32> {
    base.all(2)
        .enumerate()
        .filter_map(|(i, f)| {
            let id = Message::parse(&f.value).ok()?.text(1);
            (!id.is_empty()).then_some((id, i as u32))
        })
        .collect()
}
pub(super) fn decode(
    wrapper: &Message,
    order: &HashMap<String, u32>,
    position: usize,
) -> ObjectBuilds {
    let read = |number| {
        let m = wrapper.child(number).ok()?;
        let id = id(&m, 1).ok()?;
        let start = match m.uint(3) {
            0 => StartBuild::OnClick,
            1 => StartBuild::WithPrevious,
            2 => StartBuild::AfterPrevious,
            3 => StartBuild::WithSlide,
            _ => return None,
        };
        let delay = m.double(4, 0.);
        let transition = m.child(5).ok()?;
        let duration = transition.double(1, 0.);
        if !(0.0..=60.).contains(&duration) || !(0.0..=86400.).contains(&delay) {
            return None;
        }
        let rank = order
            .get(&id)
            .copied()
            .unwrap_or((order.len() + position * 2) as u32 + number - 2);
        Some(ObjectBuild {
            id,
            order: rank,
            start,
            duration_ms: (duration * 1000.).round() as u32,
            delay_ms: (delay * 1000.).round() as u32,
        })
    };
    ObjectBuilds {
        entrance: read(2),
        exit: read(3),
    }
}
pub(super) fn patch(wrapper: &mut Message, obj: &SlideObject, before: &ObjectBuilds) -> Result<()> {
    for (n, new, old) in [
        (2, &obj.builds.entrance, &before.entrance),
        (3, &obj.builds.exit, &before.exit),
    ] {
        if new == old {
            continue;
        }
        require_scalar_wire(wrapper, n, 2)?;
        if wrapper.field(n).is_some() && old.is_none() {
            return Err(CompatError::Unsupported(
                "cannot replace an unknown native build".into(),
            ));
        }
        let Some(new) = new else {
            let b = wrapper.child(n)?;
            let trans = b.child(5)?;
            if b.fields.iter().any(|f| f.number > 5)
                || trans.fields.iter().any(|f| f.number != 1)
                || wrapper.field(7).is_some()
            {
                return Err(CompatError::Unsupported(
                    "deleting this build would discard additional native animation data".into(),
                ));
            }
            wrapper.clear(n);
            continue;
        };
        let mut b = wrapper.child(n)?;
        if old.is_none() {
            b.set_child(1, &uuid(&new.id));
            b.set_child(2, &uuid(&obj.id));
        } else if old.as_ref().is_some_and(|v| v.id != new.id) {
            return Err(CompatError::Unsupported(
                "changing native build identity".into(),
            ));
        }
        if old.as_ref().is_none_or(|v| v.start != new.start) {
            require_scalar_wire(&b, 3, 0)?;
            b.set_uint(
                3,
                match new.start {
                    StartBuild::OnClick => 0,
                    StartBuild::WithPrevious => 1,
                    StartBuild::AfterPrevious => 2,
                    StartBuild::WithSlide => 3,
                },
            );
        }
        if old.as_ref().is_none_or(|v| v.delay_ms != new.delay_ms) {
            require_scalar_wire(&b, 4, 1)?;
            b.set_double(4, f64::from(new.delay_ms) / 1000.);
        }
        if old
            .as_ref()
            .is_none_or(|v| v.duration_ms != new.duration_ms)
        {
            let mut transition = b.child(5)?;
            require_scalar_wire(&transition, 1, 1)?;
            transition.set_double(1, f64::from(new.duration_ms) / 1000.);
            b.set_child(5, &transition);
        }
        wrapper.set_child(n, &b);
    }
    Ok(())
}
pub(super) fn patch_order(base: &mut Message, s: &Slide, old: Option<&Slide>) -> Result<()> {
    let after = s
        .ordered_builds()
        .into_iter()
        .map(|(_, _, b)| b.id.as_str())
        .collect::<Vec<_>>();
    let before = old
        .into_iter()
        .flat_map(Slide::ordered_builds)
        .map(|(_, _, b)| b.id.as_str())
        .collect::<Vec<_>>();
    if after == before {
        return Ok(());
    }
    require_scalar_wire(base, 2, 2)?;
    let mut messages = HashMap::new();
    for field in base.all(2) {
        let m = Message::parse(&field.value)?;
        let key = m.text(1);
        if !before.contains(&key.as_str()) || messages.insert(key, m).is_some() {
            return Err(CompatError::Unsupported(
                "cannot reorder unrecognized native build references".into(),
            ));
        }
    }
    base.clear(2);
    for id in after {
        base.push(
            2,
            2,
            messages.remove(id).unwrap_or_else(|| uuid(id)).encode(),
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_and_edited_effects_and_cues_round_trip() {
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.copyright.display = true;
        p.copyright.title = "Песня".into();
        p.copyright.year = 2024;
        p.copyright.album = "Альбом".into();
        let s = &mut p.slides[0];
        s.behavior = SlideBehavior {
            disabled: true,
            hot_key: Some('Y'),
            advance_ms: Some(2750),
            loop_to_first: true,
        };
        let o = &mut s.objects[0];
        o.builds.entrance = Some(ObjectBuild::new(0));
        o.builds.exit = Some(ObjectBuild {
            start: StartBuild::AfterPrevious,
            delay_ms: 230,
            ..ObjectBuild::new(1)
        });
        o.appearance.locked = true;
        o.appearance.aspect_locked = true;
        o.appearance.flip_vertical = true;
        o.appearance.opacity = 0.5;
        let ObjectContent::Text { text } = &mut o.content else {
            panic!()
        };
        text.align = TextAlign::Justify;
        text.effects.shadow = true;
        text.effects.outline_width = 3.;
        text.effects.underline = true;
        text.effects.tracking = 1.5;
        let raw = export_new(&p).unwrap();
        let parsed = ProDocument::parse(&raw).unwrap();
        let mut q = parsed.presentation();
        assert_eq!(p.copyright, q.copyright);
        assert_eq!(p.slides[0].behavior, q.slides[0].behavior);
        assert_eq!(p.slides[0].objects[0], q.slides[0].objects[0]);
        assert_eq!(parsed.export(&q).unwrap(), raw);
        q.slides[0].behavior = Default::default();
        let obj = &mut q.slides[0].objects[0];
        obj.appearance.flip_horizontal = true;
        obj.builds.exit = None;
        obj.builds.entrance.as_mut().unwrap().duration_ms = 1234;
        let ObjectContent::Text { text } = &mut obj.content else {
            panic!()
        };
        text.effects.shadow = false;
        text.effects.tracking = 0.;
        let edited = parsed.export(&q).unwrap();
        let back = ProDocument::parse(&edited).unwrap().presentation();
        assert_eq!(q.slides[0].objects, back.slides[0].objects);
        assert_eq!(back.slides[0].behavior, SlideBehavior::default());
    }
}
