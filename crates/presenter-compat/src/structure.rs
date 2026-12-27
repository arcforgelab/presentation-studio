//! Structural changes in native documents. Match by UUID, never by a row's
//! current position. Opaque siblings retain their original wire representations.
use super::*;
use std::collections::HashSet;

fn unsupported(reason: &str) -> CompatError {
    CompatError::Unsupported(reason.into())
}

pub(super) fn order_changed(a: &Presentation, b: &Presentation) -> bool {
    !a.slides
        .iter()
        .map(|s| (&s.id, &s.group))
        .eq(b.slides.iter().map(|s| (&s.id, &s.group)))
}

fn children(message: &Message, number: u32) -> Result<Vec<Message>> {
    require_scalar_wire(message, number, 2)?;
    message
        .all(number)
        .map(|f| Message::parse(&f.value))
        .collect()
}

/// Replace repeated fields in place, preserving the sequence of all unrelated
/// fields and byte-for-byte encodings of untouched messages moved between rows.
fn replace_children(message: &mut Message, number: u32, values: Vec<Message>) -> Result<()> {
    require_scalar_wire(message, number, 2)?;
    let mut source: HashMap<Vec<u8>, Vec<wire::Field>> = HashMap::new();
    for field in message.all(number) {
        source
            .entry(field.value.clone())
            .or_default()
            .push(field.clone());
    }
    for fields in source.values_mut() {
        fields.reverse();
    }
    let mut replacement = values.into_iter().map(|m| {
        let bytes = m.encode();
        if let Some(original) = source.get_mut(&bytes).and_then(Vec::pop) {
            return original;
        }
        let mut item = Message::default();
        item.push(number, 2, bytes);
        item.fields.remove(0)
    });
    let mut fields = vec![];
    let mut at = None;
    for original in std::mem::take(&mut message.fields) {
        if original.number == number {
            if let Some(next) = replacement.next() {
                fields.push(next);
            }
            at = Some(fields.len());
        } else {
            fields.push(original);
        }
    }
    let index = at.unwrap_or(fields.len());
    fields.splice(index..index, replacement);
    message.fields = fields;
    Ok(())
}

pub(super) fn remap_cues(
    doc: &ProDocument,
    new: &Presentation,
    allow_removals: bool,
) -> Result<Vec<u8>> {
    let mut root = doc.message.clone();
    let cues = children(&root, 13)?;
    // Some native cues are entirely opaque or trigger several slides. Keeping
    // them in place is unambiguous for content edits, but not for reordering.
    if cues.len() != doc.bindings.len() || doc.bindings.iter().enumerate().any(|(i, b)| b.cue != i)
    {
        return Err(unsupported(
            "cue order contains non-slide or multi-slide actions",
        ));
    }
    let mut by_slide = HashMap::new();
    let mut cue_ids = HashSet::new();
    for (old, cue) in doc.presentation.slides.iter().zip(cues) {
        let cue_id = id(&cue, 1)?;
        if !cue_ids.insert(cue_id.clone()) || by_slide.insert(&old.id, (cue_id, cue)).is_some() {
            return Err(unsupported("ambiguous cue or slide UUID"));
        }
    }
    let mut groups = children(&root, 12)?;
    let mut group_ids = HashSet::new();
    let mut groups_by_name = HashMap::new();
    let mut references = HashMap::new();
    for (index, g) in groups.iter().enumerate() {
        let meta = g.child(1)?;
        if groups_by_name.insert(meta.text(2), index).is_some() || !group_ids.insert(id(&meta, 1)?)
        {
            return Err(unsupported(
                "duplicate native groups make structural edits ambiguous",
            ));
        }
        for reference in children(g, 2)? {
            let identifier = reference.text(1);
            if !cue_ids.contains(&identifier) || references.insert(identifier, reference).is_some()
            {
                return Err(unsupported(
                    "a native cue has multiple groups or a dangling reference",
                ));
            }
        }
    }
    let mut next_groups: Vec<Vec<Message>> = vec![vec![]; groups.len()];
    let mut next_cues = Vec::with_capacity(new.slides.len());
    for slide in &new.slides {
        let (cue_id, cue) = if let Some(entry) = by_slide.remove(&slide.id) {
            entry
        } else {
            let cue_id = new_id();
            let cue = encode_cue(slide, &cue_id)?;
            (cue_id, cue)
        };
        let has_group = references.contains_key(&cue_id);
        if !slide.group.is_empty() || has_group || groups_by_name.contains_key("") {
            let index = if let Some(index) = groups_by_name.get(&slide.group) {
                *index
            } else {
                let mut group = Message::default();
                let mut meta = Message::default();
                meta.set_child(1, &uuid(&new_id()));
                meta.set_text(2, &slide.group);
                group.set_child(1, &meta);
                groups.push(group);
                next_groups.push(vec![]);
                let index = groups.len() - 1;
                groups_by_name.insert(slide.group.clone(), index);
                index
            };
            next_groups[index].push(references.remove(&cue_id).unwrap_or_else(|| uuid(&cue_id)));
        }
        next_cues.push(cue);
    }
    if !by_slide.is_empty() {
        if !allow_removals {
            return Err(unsupported(
                "removing native slides requires an explicit editor deletion",
            ));
        }
        if next_cues.is_empty() {
            return Err(unsupported("deleting the final native slide"));
        }
        let removed: HashSet<_> = by_slide.values().map(|(id, _)| id.as_str()).collect();
        let timeline = root.child(17)?;
        for field in [1, 11] {
            for cue in children(&timeline, field)? {
                if removed.contains(cue.child(2)?.text(1).as_str()) {
                    return Err(unsupported("a timeline still targets the deleted slide"));
                }
            }
        }
        for cue in &next_cues {
            if removed.contains(cue.child(4)?.text(1).as_str()) {
                return Err(unsupported("another cue still targets the deleted slide"));
            }
        }
        // Deletion must not remove hidden commands that are absent from the editor.
        for (_, cue) in by_slide.values() {
            for action in children(cue, 10)? {
                if action.field(23).is_none() && native_media::read_media(&action)?.is_none() {
                    return Err(unsupported(
                        "deleted slide has additional actions not visible in the editor",
                    ));
                }
            }
        }
    }
    for (group, refs) in groups.iter_mut().zip(next_groups) {
        replace_children(group, 2, refs)?;
    }
    replace_children(&mut root, 12, groups)?;
    replace_children(&mut root, 13, next_cues)?;
    Ok(root.encode())
}

pub(super) fn patch_objects(
    base: &mut Message,
    new: &Slide,
    old: &Slide,
    b: &Binding,
    allow_removals: bool,
) -> Result<()> {
    if new.objects == old.objects {
        return Ok(());
    }
    if new
        .objects
        .iter()
        .map(|o| &o.id)
        .eq(old.objects.iter().map(|o| &o.id))
    {
        for ((obj, prior), ei) in new.objects.iter().zip(&old.objects).zip(&b.elements) {
            if obj == prior {
                continue;
            }
            let field = base
                .all(1)
                .nth(*ei)
                .ok_or_else(|| unsupported("missing native element"))?;
            let mut wrapper = Message::parse(&field.value)?;
            let mut element = wrapper.child(1)?;
            patch_object(&mut element, obj, prior)?;
            native_builds::patch(&mut wrapper, obj, &prior.builds)?;
            wrapper.set_child(1, &element);
            base.replace_occurrence(1, *ei, wrapper.encode())?;
        }
        return Ok(());
    }
    let wrappers = children(base, 1)?;
    let mut mapped = HashMap::new();
    let mut opaque = HashSet::new();
    let indices: HashSet<_> = b.elements.iter().copied().collect();
    for (i, wrapper) in wrappers.iter().enumerate() {
        if !indices.contains(&i) {
            opaque.insert(wrapper.child(1)?.child(1)?.text(1));
        }
    }
    for (obj, index) in old.objects.iter().zip(&b.elements) {
        if mapped
            .insert(
                &obj.id,
                (
                    obj,
                    wrappers
                        .get(*index)
                        .ok_or_else(|| unsupported("invalid object binding"))?,
                ),
            )
            .is_some()
        {
            return Err(unsupported("duplicate source object identifier"));
        }
    }
    let mut seen = HashSet::new();
    let mut next = Vec::with_capacity(new.objects.len());
    for object in &new.objects {
        if object.id.is_empty() || !seen.insert(&object.id) || opaque.contains(&object.id) {
            return Err(unsupported(
                "invalid, duplicate or opaque object identifier",
            ));
        }
        let wrapper = if let Some((old, wrapper)) = mapped.remove(&object.id) {
            let mut wrapper = wrapper.clone();
            if object != old {
                let mut element = wrapper.child(1)?;
                patch_object(&mut element, object, old)?;
                native_builds::patch(&mut wrapper, object, &old.builds)?;
                wrapper.set_child(1, &element);
            }
            wrapper
        } else {
            encode_object(object)?
        };
        next.push(wrapper);
    }
    if !mapped.is_empty() {
        if !allow_removals {
            return Err(unsupported(
                "removing native objects requires an explicit editor deletion",
            ));
        }
        for reference in children(base, 2)? {
            if mapped.contains_key(&reference.text(1)) {
                return Err(unsupported(
                    "object is referenced by the native build order",
                ));
            }
        }
        if mapped
            .values()
            .any(|(_, wrapper)| [2, 3, 6, 7, 9].iter().any(|n| wrapper.field(*n).is_some()))
        {
            return Err(unsupported(
                "deleted object contains native builds, data links or scrolling",
            ));
        }
    }
    let mut next = next.into_iter();
    let mut result = vec![];
    for (i, wrapper) in wrappers.into_iter().enumerate() {
        if indices.contains(&i) {
            if let Some(object) = next.next() {
                result.push(object);
            }
        } else {
            result.push(wrapper);
        }
    }
    result.extend(next);
    replace_children(base, 1, result)
}

pub(super) fn check_media_removal(cue: &Message, index: usize) -> Result<()> {
    let actions = children(cue, 10)?;
    let action = actions
        .get(index)
        .ok_or_else(|| unsupported("missing media action"))?;
    if actions.iter().filter(|a| a.field(20).is_some()).count() != 1
        || cue.child(6)?.text(1) == id(action, 1)?
        || action.child(20)?.field(4).is_some()
    {
        return Err(unsupported(
            "media is linked to effects, other actions or cue completion",
        ));
    }
    Ok(())
}

fn update_color(parent: &mut Message, number: u32, color: Color) -> Result<()> {
    let mut value = parent.child(number)?;
    for (i, part) in color.into_iter().enumerate() {
        let field = i as u32 + 1;
        require_scalar_wire(&value, field, 5)?;
        if (value.float(field, 0.).clamp(0., 1.) * 255.).round() as u8 != part {
            value.set_float(field, part as f32 / 255.);
        }
    }
    parent.set_child(number, &value);
    Ok(())
}

pub(super) fn write_shape(
    element: &mut Message,
    shape: ShapeKind,
    fill: Color,
    stroke: Color,
    width: f32,
    previous: Option<&ObjectContent>,
) -> Result<()> {
    if shape == ShapeKind::Line || shape.is_extended() {
        return Err(unsupported("native custom line paths"));
    }
    let prior = previous.and_then(|value| match value {
        ObjectContent::Shape {
            shape,
            fill,
            stroke,
            stroke_width,
        } => Some((shape, *fill, *stroke, *stroke_width)),
        _ => None,
    });
    if prior.is_none_or(|p| *p.0 != shape) {
        let mut path = element.child(8)?;
        if path.field(2).is_some() {
            return Err(unsupported("changing a native custom Bezier path"));
        }
        let mut geometry = path.child(3)?;
        require_scalar_wire(&geometry, 1, 0)?;
        geometry.set_uint(1, if shape == ShapeKind::Ellipse { 2 } else { 1 });
        path.set_child(3, &geometry);
        element.set_child(8, &path);
    }
    if prior.is_none_or(|p| p.1 != fill) {
        let mut color = element.child(9)?;
        if [2, 3, 5].iter().any(|n| color.field(*n).is_some()) {
            return Err(unsupported("changing a non-solid native fill"));
        }
        require_scalar_wire(&color, 4, 0)?;
        color.set_uint(4, u64::from(fill[3] != 0));
        update_color(&mut color, 1, fill)?;
        element.set_child(9, &color);
    }
    if prior.is_some_and(|p| p.2 != stroke || p.3 != width) || (prior.is_none() && width > 0.) {
        let mut outline = element.child(10)?;
        require_scalar_wire(&outline, 5, 0)?;
        require_scalar_wire(&outline, 2, 1)?;
        outline.set_uint(5, u64::from(width > 0.));
        outline.set_double(2, width as f64);
        update_color(&mut outline, 3, stroke)?;
        element.set_child(10, &outline);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::{MediaAsset, MediaKind, Workspace};
    fn example() -> (ProDocument, Presentation) {
        let p = Workspace::demo().presentations.remove(0);
        let mut root = Message::parse(&export_new(&p).unwrap()).unwrap();
        root.push(520, 2, b"root-extension".to_vec());
        let mut cue = Message::parse(&root.all(13).next().unwrap().value).unwrap();
        cue.set_text(521, "cue-extension");
        let mut action = cue.child(10).unwrap();
        let mut base = nested(action.clone(), &[23, 2, 1]).unwrap();
        let mut wrapper = base.child(1).unwrap();
        wrapper.set_text(522, "wrapper-extension");
        let mut element = wrapper.child(1).unwrap();
        element.set_text(523, "element-extension");
        wrapper.set_child(1, &element);
        base.set_child(1, &wrapper);
        set_nested(&mut action, &[23, 2, 1], base).unwrap();
        cue.set_child(10, &action);
        root.replace_occurrence(13, 0, cue.encode()).unwrap();
        let mut group = root.child(12).unwrap();
        group.set_text(524, "group-extension");
        let mut reference = Message::parse(&group.all(2).next().unwrap().value).unwrap();
        reference.set_text(525, "reference-extension");
        group.replace_occurrence(2, 0, reference.encode()).unwrap();
        root.set_child(12, &group);
        let doc = ProDocument::parse(&root.encode()).unwrap();
        let p = doc.presentation();
        (doc, p)
    }
    #[test]
    fn insert_reorder_regroup_and_object_edits_keep_raw_uuid_and_extensions() {
        let (doc, mut p) = example();
        let old_id = doc.message.all(13).next().unwrap().value.clone();
        let old_id = Message::parse(&old_id).unwrap().child(1).unwrap();
        let original = p.slides[0].objects[0].id.clone();
        p.slides.swap(0, 1);
        p.slides
            .insert(0, Slide::text("intro", "На сцене", "Новая"));
        p.slides[2].group = "Новая".into();
        let original_idx = 2;
        let old_object = &mut p.slides[original_idx].objects[0];
        old_object.rect.x = 320.;
        let mut inserted = old_object.clone();
        inserted.id = new_id();
        inserted.content = ObjectContent::Shape {
            shape: ShapeKind::Ellipse,
            fill: [4, 26, 57, 255],
            stroke: [245, 224, 125, 255],
            stroke_width: 12.,
        };
        p.slides[original_idx].objects.insert(0, inserted);
        let bytes = doc.export(&p).unwrap();
        let next = ProDocument::parse(&bytes).unwrap();
        let mut parsed = next.presentation();
        assert_eq!(
            parsed.slides.iter().map(|s| &s.id).collect::<Vec<_>>(),
            p.slides.iter().map(|s| &s.id).collect::<Vec<_>>()
        );
        assert_eq!(parsed.slides[2].objects[1].id, original);
        assert_eq!(parsed.slides[2].objects[1].rect.x, 320.);
        assert_eq!(
            parsed.slides[2].objects[0].content,
            p.slides[2].objects[0].content
        );
        assert_eq!(parsed.slides[2].group, "Новая");
        assert_eq!(next.message.text(520), "root-extension");
        let cue = children(&next.message, 13).unwrap().pop().unwrap();
        assert_eq!(cue.child(1).unwrap().encode(), old_id.encode());
        assert_eq!(cue.text(521), "cue-extension");
        let base = nested(cue.child(10).unwrap(), &[23, 2, 1]).unwrap();
        let wrapper = children(&base, 1).unwrap().pop().unwrap();
        assert_eq!(wrapper.text(522), "wrapper-extension");
        assert_eq!(wrapper.child(1).unwrap().text(523), "element-extension");
        let groups = children(&next.message, 12).unwrap();
        assert_eq!(groups[0].text(524), "group-extension");
        assert_eq!(
            children(&groups[1], 2).unwrap()[1].text(525),
            "reference-extension"
        );
        assert_eq!(next.export(&parsed).unwrap(), bytes);
        parsed.slides[2].objects.swap(1, 0);
        if let ObjectContent::Shape {
            shape,
            fill,
            stroke_width,
            ..
        } = &mut parsed.slides[2].objects[1].content
        {
            *shape = ShapeKind::Rectangle;
            *fill = [3, 8, 83, 255];
            *stroke_width = 4.;
        }
        let updated = ProDocument::parse(&next.export_edited(&parsed).unwrap())
            .unwrap()
            .presentation();
        assert_eq!(updated.slides[2].objects, parsed.slides[2].objects);
    }
    #[test]
    fn editor_deletion_keeps_unrelated_data_and_refuses_deleted_timeline_targets() {
        let (doc, mut p) = example();
        p.slides.pop();
        assert!(doc.export(&p).is_err());
        let edited = doc.export_edited(&p).unwrap();
        let parsed = ProDocument::parse(&edited).unwrap();
        assert_eq!(parsed.presentation().slides.len(), 1);
        assert_eq!(parsed.message.text(520), "root-extension");
        assert_eq!(
            parsed
                .message
                .child(12)
                .unwrap()
                .child(2)
                .unwrap()
                .text(525),
            "reference-extension"
        );
        let mut native = doc.message.clone();
        let second = children(&native, 13).unwrap().pop().unwrap();
        let mut target = Message::default();
        target.set_child(2, &second.child(1).unwrap());
        let mut timeline = Message::default();
        timeline.set_child(11, &target);
        native.set_child(17, &timeline);
        let doc = ProDocument::parse(&native.encode()).unwrap();
        assert!(
            doc.export_edited(&p)
                .unwrap_err()
                .to_string()
                .contains("timeline")
        );
    }
    #[test]
    fn add_then_remove_media_without_touching_slide_action_or_opaque_objects() {
        let (doc, mut p) = example();
        let asset = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: "clip.mp4".into(),
            path: "/event/clip.mp4".into(),
            kind: MediaKind::Video,
            looping: true,
            muted: true,
        };
        p.slides[0].media = Some(asset.clone());
        let changed = ProDocument::parse(&doc.export(&p).unwrap()).unwrap();
        assert_eq!(changed.presentation().slides[0].media, Some(asset));
        p.slides[0].media = None;
        let restored = changed.export_edited(&p).unwrap();
        assert_eq!(restored, doc.original_bytes());
    }
    #[test]
    fn object_delete_checks_build_order_and_preserves_unknown_wrappers() {
        let (doc, mut p) = example();
        let mut root = doc.message.clone();
        let mut cue = children(&root, 13).unwrap().remove(0);
        let mut action = cue.child(10).unwrap();
        let mut base = nested(action.clone(), &[23, 2, 1]).unwrap();
        let mut opaque = Message::default();
        opaque.set_text(782, "unknown");
        base.push(1, 2, opaque.encode());
        let update =
            |root: &mut Message, cue: &mut Message, action: &mut Message, base: &Message| {
                set_nested(action, &[23, 2, 1], base.clone()).unwrap();
                cue.set_child(10, action);
                root.replace_occurrence(13, 0, cue.encode()).unwrap();
                ProDocument::parse(&root.encode()).unwrap()
            };
        let without_build = update(&mut root, &mut cue, &mut action, &base);
        let obj = p.slides[0].objects.remove(0);
        let result = ProDocument::parse(&without_build.export_edited(&p).unwrap()).unwrap();
        let cue0 = children(&result.message, 13).unwrap().remove(0);
        let retained = nested(cue0.child(10).unwrap(), &[23, 2, 1, 1]).unwrap();
        assert_eq!(retained.text(782), "unknown");
        base.set_child(2, &uuid(&obj.id));
        let with_build = update(&mut root, &mut cue, &mut action, &base);
        assert!(with_build.export_edited(&p).is_err());
    }
}
