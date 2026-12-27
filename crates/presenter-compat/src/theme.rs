//! Installed ProPresenter themes are `Template.Document` protobufs, usually named `Theme`.
//! The presentation projection is deliberately separate from the original native envelope.
use crate::{CompatError, MAX_DOCUMENT, ProDocument, Result, id, nested, uuid, wire::Message};
use presenter_core::Presentation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeKind {
    Presentation,
    Theme,
}
impl NativeKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Presentation => "pro",
            Self::Theme => "proTheme",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ThemeEnvelope {
    message: Message,
}

pub(crate) fn is_theme(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_DOCUMENT {
        return false;
    }
    let Ok(root) = Message::parse(bytes) else {
        return false;
    };
    // Presentation field 3 is a UTF-8 name, whereas Template.Document field 3
    // contains base_slide(1). Requiring the nested slide UUID and dimensions
    // avoids treating arbitrary UTF-8 or playlist documents as a theme.
    root.field(13).is_none()
        && root.all(3).next().is_some()
        && root.all(3).all(|f| {
            f.kind == 2
                && Message::parse(&f.value)
                    .and_then(|m| m.child(1))
                    .is_ok_and(|base| {
                        base.field(6).is_some()
                            && base.child(7).is_ok_and(|u| !u.text(1).is_empty())
                    })
        })
}

pub(crate) fn parse(bytes: &[u8], name: &str) -> Result<ProDocument> {
    if !is_theme(bytes) {
        return Err(CompatError::Malformed(
            "not a native Template.Document theme".into(),
        ));
    }
    let theme = Message::parse(bytes)?;
    let mut root = Message::default();
    let first = Message::parse(&theme.all(3).next().unwrap().value)?.child(1)?;
    root.set_child(2, &uuid(&format!("theme-{}", id(&first, 7)?)));
    root.set_text(3, name);
    root.set_text(6, "Theme");
    for field in theme.all(3) {
        let template = Message::parse(&field.value)?;
        let base = template.child(1)?;
        let slide_id = id(&base, 7)?;
        let mut presentation_slide = Message::default();
        presentation_slide.set_child(1, &base);
        let mut slide_type = Message::default();
        slide_type.set_child(2, &presentation_slide);
        let mut action = Message::default();
        action.set_child(23, &slide_type);
        let mut cue = Message::default();
        cue.set_child(1, &uuid(&format!("{slide_id}-template-cue")));
        cue.set_uint(12, 1);
        cue.set_text(2, &template.text(2));
        cue.push(10, 2, action.encode());
        for action in template.all(3) {
            if Message::parse(&action.value)?.field(23).is_some() {
                return Err(CompatError::Unsupported(
                    "theme action embeds a second slide".into(),
                ));
            }
            cue.push(10, 2, action.value.clone());
        }
        root.push(13, 2, cue.encode());
    }
    let mut doc = ProDocument::parse_presentation(&root.encode())?;
    doc.source = bytes.to_vec();
    doc.theme = Some(ThemeEnvelope { message: theme });
    doc.warnings.push("Native theme imported as editable template slides. Builds, data links, scrolling, effects and unsupported typography remain in its original envelope; full theme application behavior requires native-app comparison.".into());
    Ok(doc)
}

impl ThemeEnvelope {
    pub(crate) fn export(
        &self,
        new: &Presentation,
        old: &Presentation,
        projected: &Message,
    ) -> Result<Vec<u8>> {
        let mut root = self.message.clone();
        for (index, (new, old)) in new.slides.iter().zip(&old.slides).enumerate() {
            if new.behavior != old.behavior
                || new.notes != old.notes
                || new.transition_ms != old.transition_ms
            {
                return Err(CompatError::Unsupported(
                    "theme slide behavior, notes or transition changes are not represented by Template.Slide"
                        .into(),
                ));
            }
            let cue = Message::parse(&projected.all(13).nth(index).unwrap().value)?;
            let slide = nested(
                Message::parse(&cue.all(10).next().unwrap().value)?,
                &[23, 2, 1],
            )?;
            let mut template = Message::parse(&root.all(3).nth(index).unwrap().value)?;
            template.set_child(1, &slide);
            if new.name != old.name {
                crate::require_scalar_wire(&template, 2, 2)?;
                template.set_text(2, &new.name);
            }
            for (action_index, action) in cue.all(10).skip(1).enumerate() {
                template.replace_occurrence(3, action_index, action.value.clone())?;
            }
            root.replace_occurrence(3, index, template.encode())?;
        }
        Ok(root.encode())
    }
}

/// Create an installed theme payload (`Template.Document`). A `.proTheme` archive
/// wrapper and native application's import behavior require separate validation.
pub fn export_theme(presentation: &Presentation) -> Result<Vec<u8>> {
    if presentation.announcement {
        return Err(CompatError::Unsupported(
            "A theme cannot specify an announcement destination".into(),
        ));
    }
    if !presentation.arrangements.is_empty() {
        return Err(CompatError::Unsupported(
            "theme arrangements are not part of Template.Document".into(),
        ));
    }
    if presentation
        .slides
        .iter()
        .any(|s| !s.notes.is_empty() || s.transition_ms != 350)
    {
        return Err(CompatError::Unsupported(
            "new theme slide notes or per-slide transition".into(),
        ));
    }
    let source = Message::parse(&crate::export_new(presentation)?)?;
    let mut theme = Message::default();
    for field in source.all(13) {
        let cue = Message::parse(&field.value)?;
        let action = Message::parse(&cue.all(10).next().unwrap().value)?;
        let mut template = Message::default();
        template.set_child(1, &nested(action, &[23, 2, 1])?);
        template.set_text(2, &cue.text(2));
        for action in cue.all(10).skip(1) {
            template.push(3, 2, action.value.clone());
        }
        theme.push(3, 2, template.encode());
    }
    if presentation.slides.is_empty() {
        return Err(CompatError::Unsupported("empty native theme".into()));
    }
    Ok(theme.encode())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn synthetic() -> Vec<u8> {
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let presentation = Message::parse(&crate::export_presentation(&p).unwrap()).unwrap();
        let mut theme = Message::default();
        theme.push(999, 2, vec![255, 0, 1]);
        for cue in presentation.all(13) {
            let cue = Message::parse(&cue.value).unwrap();
            let action = Message::parse(&cue.all(10).next().unwrap().value).unwrap();
            let mut slide = Message::default();
            slide.set_child(1, &nested(action, &[23, 2, 1]).unwrap());
            slide.set_text(2, &cue.text(2));
            slide.push(998, 2, vec![0, 255, 2]);
            theme.push(3, 2, slide.encode());
        }
        theme.encode()
    }
    #[test]
    fn theme_noop_exact_and_geometry_keeps_unknowns() {
        let raw = synthetic();
        let doc = ProDocument::parse_theme(&raw, "Example Theme").unwrap();
        assert_eq!(doc.kind(), NativeKind::Theme);
        assert_eq!(doc.kind().extension(), "proTheme");
        let mut p = doc.presentation();
        assert_eq!(p.category, "Theme");
        assert_eq!(doc.export(&p).unwrap(), raw);
        p.slides[0].objects[0].rect.x = 127.;
        p.slides[0].name = "Edited template".into();
        let out = doc.export(&p).unwrap();
        let before = Message::parse(&raw).unwrap();
        let after = Message::parse(&out).unwrap();
        assert_eq!(
            before.field(999).unwrap().raw,
            after.field(999).unwrap().raw
        );
        let a = Message::parse(&after.all(3).next().unwrap().value).unwrap();
        let b = Message::parse(&before.all(3).next().unwrap().value).unwrap();
        assert_eq!(a.field(998).unwrap().raw, b.field(998).unwrap().raw);
        let imported = ProDocument::parse_theme(&out, "Example Theme")
            .unwrap()
            .presentation();
        assert_eq!(imported.slides[0].objects[0].rect.x, 127.);
        assert_eq!(imported.slides[0].name, "Edited template");
    }
    #[test]
    fn theme_refuses_unrepresented_changes_and_detects_type() {
        let doc = ProDocument::parse(&synthetic()).unwrap();
        let mut p = doc.presentation();
        p.slides[0].notes = "not stored".into();
        assert!(doc.export(&p).is_err());
        let mut p = doc.presentation();
        p.arrangements.push(presenter_core::Arrangement {
            id: presenter_core::new_id(),
            name: "Cannot be represented".into(),
            groups: vec![],
        });
        assert!(doc.export(&p).is_err());
        p.selected_arrangement = Some(p.arrangements[0].id.clone());
        assert!(doc.export(&p).is_err());
        assert_eq!(
            doc.export(&doc.presentation()).unwrap(),
            doc.original_bytes()
        );
        assert!(!is_theme(
            &crate::export_presentation(&presenter_core::Workspace::demo().presentations[0])
                .unwrap()
        ));
    }
}
