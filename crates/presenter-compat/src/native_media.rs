use crate::{CompatError, Result, id, require_scalar_wire, uuid, wire::Message};
use presenter_core::{MediaAsset, MediaKind, ObjectContent, ObjectFill};

pub(crate) fn read_fill(element: &Message) -> Result<Option<ObjectFill>> {
    let fill = element.child(9)?;
    if fill.uint(4) == 0 {
        return Ok(None);
    }
    if let Some(ObjectContent::Image { path, .. }) = read_image(element)? {
        return Ok(Some(ObjectFill::Image { path, opacity: 1. }));
    }
    if fill.field(1).is_some() {
        return Ok(Some(ObjectFill::Solid {
            color: crate::color_field(&fill, 1, [0, 0, 0, 255])?,
        }));
    }
    Ok(None)
}
pub(crate) fn new_fill(element: &mut Message, fill: &ObjectFill) -> Result<()> {
    match fill {
        ObjectFill::Solid { color } => {
            let mut f = Message::default();
            f.set_uint(4, 1);
            f.set_child(1, &crate::color_message(*color));
            element.set_child(9, &f);
        }
        ObjectFill::Image { path, opacity } => {
            if *opacity != 1. {
                return Err(CompatError::Unsupported(
                    "native image fill opacity is shared with text element opacity".into(),
                ));
            }
            // The fill belongs to an existing text element. Creating it must not
            // replace that element's global opacity or its native path geometry.
            let mut temporary = Message::default();
            new_image(&mut temporary, path, 1.);
            element.set_child(9, &temporary.child(9)?);
        }
    }
    Ok(())
}
pub(crate) fn patch_fill(
    element: &mut Message,
    new: Option<&ObjectFill>,
    old: Option<&ObjectFill>,
) -> Result<()> {
    if new == old {
        return Ok(());
    }
    match (new, old) {
        (None, _) => {
            let mut fill = element.child(9)?;
            require_scalar_wire(&fill, 4, 0)?;
            fill.set_uint(4, 0);
            element.set_child(9, &fill);
        }
        (Some(ObjectFill::Solid { color }), Some(ObjectFill::Solid { color: old_color })) => {
            let mut fill = element.child(9)?;
            let mut c = fill.child(1)?;
            for (i, v) in color.iter().enumerate() {
                if v != &old_color[i] {
                    require_scalar_wire(&c, i as u32 + 1, 5)?;
                    c.set_float(i as u32 + 1, *v as f32 / 255.);
                }
            }
            fill.set_child(1, &c);
            if fill.uint(4) != 1 {
                require_scalar_wire(&fill, 4, 0)?;
                fill.set_uint(4, 1);
            }
            element.set_child(9, &fill);
        }
        (
            Some(ObjectFill::Image { path, opacity }),
            Some(ObjectFill::Image {
                opacity: old_opacity,
                ..
            }),
        ) => {
            if opacity != old_opacity {
                return Err(CompatError::Unsupported(
                    "native image fill opacity is shared with text element opacity".into(),
                ));
            }
            let global = element.double(5, 1.);
            patch_image(element, path, global as f32)?;
        }
        (Some(fill), None) if element.child(9)?.fields.is_empty() => new_fill(element, fill)?,
        _ => {
            return Err(CompatError::Unsupported(
                "changing native fill kind could discard unmodeled fill properties".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn url_path(url: &Message) -> String {
    let absolute = url.text(1);
    let value = if !absolute.is_empty() {
        absolute
    } else {
        let relative = url.text(2);
        if !relative.is_empty() {
            relative
        } else {
            url.child(4).map(|m| m.text(2)).unwrap_or_default()
        }
    };
    let stripped = value
        .strip_prefix("file://localhost")
        .or_else(|| value.strip_prefix("file://"))
        .unwrap_or(&value);
    percent_encoding::percent_decode_str(stripped)
        .decode_utf8_lossy()
        .into_owned()
}
fn ensure_can_relocate(url: &Message) -> Result<()> {
    require_scalar_wire(url, 1, 2)?;
    fn known(message: &Message, fields: &[(u32, u8)]) -> bool {
        message
            .fields
            .iter()
            .all(|f| fields.contains(&(f.number, f.kind)))
    }
    if url.all(2).any(|f| f.kind != 2) {
        return Err(CompatError::Unsupported(
            "relocating media would discard an unknown URL wire field".into(),
        ));
    }
    for field in url.all(4) {
        let local = Message::parse(&field.value)?;
        if field.kind != 2 || !known(&local, &[(1, 0), (2, 2)]) {
            return Err(CompatError::Unsupported(
                "relocating media would discard unknown local URL fields".into(),
            ));
        }
    }
    for field in url.all(5) {
        let external = Message::parse(&field.value)?;
        if field.kind != 2 || !known(&external, &[(1, 2), (2, 2), (3, 2)]) {
            return Err(CompatError::Unsupported(
                "relocating media would discard unknown external URL fields".into(),
            ));
        }
        for mac in external.all(1) {
            if !known(&Message::parse(&mac.value)?, &[(1, 2)]) {
                return Err(CompatError::Unsupported(
                    "relocating media would discard unknown volume URL fields".into(),
                ));
            }
        }
        for win in external.all(2) {
            if !known(&Message::parse(&win.value)?, &[(1, 2), (2, 2), (3, 0)]) {
                return Err(CompatError::Unsupported(
                    "relocating media would discard unknown volume URL fields".into(),
                ));
            }
        }
    }
    Ok(())
}
fn set_url(url: &mut Message, path: &str) {
    url.clear(2);
    url.clear(4);
    url.clear(5);
    url.set_text(
        1,
        &format!(
            "file://{}",
            percent_encoding::utf8_percent_encode(path, percent_encoding::CONTROLS)
                .to_string()
                .replace(' ', "%20")
        ),
    );
}
/// Portable known URL fields. Unknown fields inside a kept local root survive;
/// discarding an external-volume union with unknown fields is refused.
pub(crate) fn set_relative_url(url: &mut Message, path: &str) -> Result<()> {
    let mut local = url.child(4)?;
    if url.field(1).is_none()
        && url.field(5).is_none()
        && url.text(2) == path
        && url.uint(3) == 0
        && local.uint(1) == 12
        && local.text(2) == path
    {
        return Ok(());
    }
    require_scalar_wire(url, 1, 2)?;
    if url.field(5).is_some() {
        ensure_can_relocate(url)?;
    }
    if local.uint(1) != 12 {
        require_scalar_wire(&local, 1, 0)?;
        local.set_uint(1, 12);
    } // ROOT_CURRENT_RESOURCE
    if local.text(2) != path {
        require_scalar_wire(&local, 2, 2)?;
        local.set_text(2, path);
    }
    url.clear(1);
    url.clear(5);
    if url.text(2) != path {
        require_scalar_wire(url, 2, 2)?;
        url.set_text(2, path);
    }
    if url.uint(3) != 0 {
        require_scalar_wire(url, 3, 0)?;
        url.set_uint(3, 0);
    } // No originating-platform-specific absolute path.
    url.set_child(4, &local);
    Ok(())
}
pub(crate) fn read_media(action: &Message) -> Result<Option<MediaAsset>> {
    if action.field(20).is_none() {
        return Ok(None);
    }
    let mt = action.child(20)?;
    let m = mt.child(5)?;
    let kind = if m.field(5).is_some() || mt.field(6).is_some() {
        MediaKind::Image
    } else if m.field(6).is_some() || mt.field(7).is_some() {
        MediaKind::Video
    } else if m.field(4).is_some() || mt.field(8).is_some() {
        MediaKind::Audio
    } else {
        return Ok(None);
    };
    let path = url_path(&m.child(2)?);
    if path.is_empty() {
        return Ok(None);
    }
    let normalized_path = path.replace('\\', "/");
    let name = std::path::Path::new(&normalized_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Media")
        .to_string();
    let audio = match kind {
        MediaKind::Video => m.child(6)?.child(2)?,
        MediaKind::Audio => m.child(4)?.child(1)?,
        _ => Message::default(),
    };
    Ok(Some(MediaAsset {
        markers: Vec::new(),
        presentation: Default::default(),
        id: id(&m, 1)?,
        name,
        path,
        kind,
        looping: mt.child(7)?.uint(1) == 1,
        muted: audio.double(1, 1.) == 0.,
    }))
}
pub(crate) fn read_image(element: &Message) -> Result<Option<ObjectContent>> {
    let fill = element.child(9)?;
    if fill.field(3).is_none() {
        return Ok(None);
    }
    let m = fill.child(3)?;
    if m.field(5).is_none() {
        return Ok(None);
    }
    let path = url_path(&m.child(2)?);
    if path.is_empty() {
        return Ok(None);
    }
    Ok(Some(ObjectContent::Image {
        path,
        opacity: element.double(5, 1.) as f32,
    }))
}
pub(crate) fn patch_image(element: &mut Message, path: &str, opacity: f32) -> Result<()> {
    let mut fill = element.child(9)?;
    let mut media = fill.child(3)?;
    let mut url = media.child(2)?;
    if url_path(&url) != path {
        ensure_can_relocate(&url)?;
        set_url(&mut url, path);
    }
    media.set_child(2, &url);
    fill.set_child(3, &media);
    element.set_child(9, &fill);
    if element.double(5, 1.) as f32 != opacity {
        require_scalar_wire(element, 5, 1)?;
        element.set_double(5, opacity as f64);
    }
    Ok(())
}
pub(crate) fn new_image(element: &mut Message, path: &str, opacity: f32) {
    let mut fill = Message::default();
    fill.set_uint(4, 1);
    let mut media = Message::default();
    media.set_child(1, &uuid(&presenter_core::new_id()));
    let mut url = Message::default();
    set_url(&mut url, path);
    media.set_child(2, &url);
    media.set_child(5, &Message::default());
    fill.set_child(3, &media);
    element.set_child(9, &fill);
    element.set_double(5, opacity as f64);
    let mut p = Message::default();
    let mut shape = Message::default();
    shape.set_uint(1, 1);
    p.set_child(3, &shape);
    element.set_child(8, &p);
}
pub(crate) fn new_action(media: &MediaAsset) -> Message {
    let mut action = Message::default();
    action.set_child(1, &uuid(&presenter_core::new_id()));
    action.set_uint(6, 1);
    action.set_uint(9, 2);
    let mut mt = Message::default();
    let mut m = Message::default();
    m.set_child(1, &uuid(&media.id));
    let mut url = Message::default();
    set_url(&mut url, &media.path);
    m.set_child(2, &url);
    let mut properties = Message::default();
    match media.kind {
        MediaKind::Image => {
            m.set_child(5, &properties);
            mt.set_child(6, &Message::default());
        }
        MediaKind::Video => {
            let mut audio = Message::default();
            audio.set_double(1, if media.muted { 0. } else { 1. });
            properties.set_child(2, &audio);
            m.set_child(6, &properties);
            let mut video = Message::default();
            video.set_uint(1, u64::from(media.looping));
            mt.set_child(7, &video);
        }
        MediaKind::Audio => {
            let mut audio = Message::default();
            audio.set_double(1, if media.muted { 0. } else { 1. });
            properties.set_child(1, &audio);
            m.set_child(4, &properties);
            mt.set_child(8, &Message::default());
        }
    }
    mt.set_child(5, &m);
    action.set_child(20, &mt);
    action
}
pub(crate) fn patch_action(action: &mut Message, new: &MediaAsset, old: &MediaAsset) -> Result<()> {
    if new.kind != old.kind || new.id != old.id {
        return Err(CompatError::Unsupported(
            "changing native media kind or identifier".into(),
        ));
    }
    let mut mt = action.child(20)?;
    let mut m = mt.child(5)?;
    if new.path != old.path {
        let mut url = m.child(2)?;
        ensure_can_relocate(&url)?;
        set_url(&mut url, &new.path);
        m.set_child(2, &url);
    }
    if new.looping != old.looping {
        if new.kind != MediaKind::Video {
            return Err(CompatError::Unsupported(
                "native non-video loop setting".into(),
            ));
        }
        let mut video = mt.child(7)?;
        require_scalar_wire(&video, 1, 0)?;
        video.set_uint(1, u64::from(new.looping));
        mt.set_child(7, &video);
    }
    if new.muted != old.muted {
        let (a, b) = match new.kind {
            MediaKind::Video => (6, 2),
            MediaKind::Audio => (4, 1),
            _ => return Err(CompatError::Unsupported("image audio settings".into())),
        };
        let mut properties = m.child(a)?;
        let mut audio = properties.child(b)?;
        require_scalar_wire(&audio, 1, 1)?;
        audio.set_double(1, if new.muted { 0. } else { 1. });
        properties.set_child(b, &audio);
        m.set_child(a, &properties);
    }
    mt.set_child(5, &m);
    action.set_child(20, &mt);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opacity_edits_retain_unknown_relative_url_data_and_relocation_refuses_loss() {
        let mut element = Message::default();
        new_image(&mut element, "/old/image.png", 1.);
        let mut fill = element.child(9).unwrap();
        let mut media = fill.child(3).unwrap();
        let mut url = media.child(2).unwrap();
        let mut local = Message::default();
        local.set_uint(1, 10);
        local.set_text(2, "image.png");
        local.push(999, 2, vec![0, 255, 1]);
        url.set_child(4, &local);
        media.set_child(2, &url);
        fill.set_child(3, &media);
        element.set_child(9, &fill);
        patch_image(&mut element, "/old/image.png", 0.5).unwrap();
        assert_eq!(
            element
                .child(9)
                .unwrap()
                .child(3)
                .unwrap()
                .child(2)
                .unwrap()
                .child(4)
                .unwrap()
                .encode(),
            local.encode()
        );
        assert!(matches!(
            patch_image(&mut element, "/new/image.png", 0.5),
            Err(CompatError::Unsupported(_))
        ));
    }
    #[test]
    fn text_image_fill_relocation_preserves_global_opacity_and_media_extensions() {
        let mut element = Message::default();
        new_fill(
            &mut element,
            &ObjectFill::Image {
                path: "/old/image.png".into(),
                opacity: 1.,
            },
        )
        .unwrap();
        element.set_double(5, 0.123456789);
        let mut fill = element.child(9).unwrap();
        let mut media = fill.child(3).unwrap();
        media.push(900, 2, vec![255, 0, 1]);
        fill.set_child(3, &media);
        element.set_child(9, &fill);
        let old = read_fill(&element).unwrap();
        assert_eq!(
            old,
            Some(ObjectFill::Image {
                path: "/old/image.png".into(),
                opacity: 1.
            })
        );
        patch_fill(
            &mut element,
            Some(&ObjectFill::Image {
                path: "/new/image.png".into(),
                opacity: 1.,
            }),
            old.as_ref(),
        )
        .unwrap();
        assert_eq!(element.double(5, 1.), 0.123456789);
        assert_eq!(
            element
                .child(9)
                .unwrap()
                .child(3)
                .unwrap()
                .field(900)
                .unwrap()
                .raw,
            media.field(900).unwrap().raw
        );
        assert!(
            patch_fill(
                &mut element,
                Some(&ObjectFill::Image {
                    path: "/new/image.png".into(),
                    opacity: 0.5
                }),
                old.as_ref()
            )
            .is_err()
        );
    }

    #[test]
    fn future_loop_volume_and_url_scalars_survive_independent_edits() {
        let media = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: "media".into(),
            name: "clip.mp4".into(),
            path: "/old/clip.mp4".into(),
            kind: MediaKind::Video,
            looping: false,
            muted: false,
        };
        for case in 0..3 {
            let mut action = new_action(&media);
            let mut mt = action.child(20).unwrap();
            let mut source = mt.child(5).unwrap();
            match case {
                0 => {
                    let mut video = mt.child(7).unwrap();
                    video.set_text(1, "future loop");
                    mt.set_child(7, &video);
                }
                1 => {
                    let mut video = source.child(6).unwrap();
                    let mut audio = video.child(2).unwrap();
                    audio.set_text(1, "future volume");
                    video.set_child(2, &audio);
                    source.set_child(6, &video);
                }
                _ => {
                    let mut url = source.child(2).unwrap();
                    url.set_uint(1, 7);
                    url.set_text(2, "/old/clip.mp4");
                    source.set_child(2, &url);
                }
            }
            mt.set_child(5, &source);
            action.set_child(20, &mt);
            let raw = action.encode();
            let old = read_media(&action).unwrap().unwrap();
            patch_action(&mut action, &old, &old).unwrap();
            assert_eq!(action.encode(), raw);
            let mut independent = old.clone();
            if case == 0 {
                independent.muted = true;
            } else {
                independent.looping = true;
            }
            let mut copy = action.clone();
            patch_action(&mut copy, &independent, &old).unwrap();
            if case == 0 {
                assert_eq!(
                    copy.child(20).unwrap().child(7).unwrap().encode(),
                    mt.child(7).unwrap().encode()
                );
            } else {
                assert_eq!(
                    copy.child(20).unwrap().child(5).unwrap().encode(),
                    source.encode()
                );
            }
            let mut changed = old.clone();
            match case {
                0 => changed.looping = true,
                1 => changed.muted = true,
                _ => changed.path = "/new/clip.mp4".into(),
            };
            assert!(matches!(
                patch_action(&mut action, &changed, &old),
                Err(CompatError::Unsupported(_))
            ));
            assert_eq!(action.encode(), raw);
        }
    }

    #[test]
    fn opacity_and_fill_components_change_only_the_requested_native_scalars() {
        let mut element = Message::default();
        new_image(&mut element, "/old/photo.png", 1.);
        element.set_text(5, "future opacity");
        let opacity = element.field(5).unwrap().raw.clone();
        let raw = element.encode();
        patch_image(&mut element, "/old/photo.png", 1.).unwrap();
        assert_eq!(element.encode(), raw);
        patch_image(&mut element, "/new/photo.png", 1.).unwrap();
        assert_eq!(element.field(5).unwrap().raw, opacity);
        assert!(matches!(
            patch_image(&mut element, "/new/photo.png", 0.5),
            Err(CompatError::Unsupported(_))
        ));

        let mut element = Message::default();
        element.set_text(5, "future opacity");
        let mut path = Message::default();
        path.push(999, 2, vec![255]);
        element.set_child(8, &path);
        let opacity = element.field(5).unwrap().raw.clone();
        let path = element.field(8).unwrap().raw.clone();
        new_fill(
            &mut element,
            &ObjectFill::Image {
                path: "/new/background.png".into(),
                opacity: 1.,
            },
        )
        .unwrap();
        assert_eq!(element.field(5).unwrap().raw, opacity);
        assert_eq!(element.field(8).unwrap().raw, path);

        let mut element = Message::default();
        new_fill(
            &mut element,
            &ObjectFill::Solid {
                color: [0, 0, 0, 255],
            },
        )
        .unwrap();
        let mut fill = element.child(9).unwrap();
        let mut color = fill.child(1).unwrap();
        color.set_text(1, "future red");
        let future = color.field(1).unwrap().raw.clone();
        fill.set_child(1, &color);
        element.set_child(9, &fill);
        let old = read_fill(&element).unwrap();
        let raw = element.encode();
        patch_fill(&mut element, old.as_ref(), old.as_ref()).unwrap();
        assert_eq!(element.encode(), raw);
        patch_fill(
            &mut element,
            Some(&ObjectFill::Solid {
                color: [0, 0, 20, 255],
            }),
            old.as_ref(),
        )
        .unwrap();
        assert_eq!(
            element
                .child(9)
                .unwrap()
                .child(1)
                .unwrap()
                .field(1)
                .unwrap()
                .raw,
            future
        );
        let old = read_fill(&element).unwrap();
        assert!(matches!(
            patch_fill(
                &mut element,
                Some(&ObjectFill::Solid {
                    color: [20, 0, 20, 255]
                }),
                old.as_ref()
            ),
            Err(CompatError::Unsupported(_))
        ));
    }

    #[test]
    fn portable_relative_url_preserves_untouched_platform_and_refuses_changed_roots() {
        for case in 0..3 {
            let mut url = Message::default();
            url.set_text(2, "old.pro");
            let mut local = Message::default();
            local.set_uint(1, 12);
            local.set_text(2, "old.pro");
            match case {
                0 => local.set_text(1, "future root"),
                1 => local.set_uint(2, 77),
                _ => url.set_text(3, "future platform"),
            };
            url.set_child(4, &local);
            let raw = url.encode();
            if case < 2 {
                assert!(matches!(
                    set_relative_url(&mut url, "new.pro"),
                    Err(CompatError::Unsupported(_))
                ));
                assert_eq!(url.encode(), raw);
            } else {
                set_relative_url(&mut url, "old.pro").unwrap();
                assert_eq!(url.encode(), raw);
                let field = url.field(3).unwrap().raw.clone();
                set_relative_url(&mut url, "new.pro").unwrap();
                assert_eq!(url.field(3).unwrap().raw, field);
            }
        }
    }
}
