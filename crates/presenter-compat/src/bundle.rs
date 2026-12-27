//! Portable ZIP payload containing one native presentation and recognized assets.
//! The ProPresenter application's native .proBundle wrapper is not yet qualified.
use crate::{CompatError, NativeKind, ProDocument, Result, native_media, wire::Message};
use presenter_core::Presentation;
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 4096;
const MAX_TOTAL: u64 = crate::archive::MAX_ARCHIVE;
#[derive(Debug)]
pub struct ExportBundleReport {
    pub media_files: usize,
    pub media_bytes: u64,
    pub warnings: Vec<String>,
}
struct Asset {
    source: PathBuf,
    name: String,
    file: fs::File,
    length: u64,
    modified: Option<std::time::SystemTime>,
}

/// Write one schema-based native presentation with relative media references and
/// streaming copies into a ZIP file. `.proBundle` native import remains unverified;
/// callers must communicate that limit. Failure leaves an existing destination
/// untouched. The destination is replaced only after the full ZIP is synced.
pub fn export_bundle(
    doc: &ProDocument,
    presentation: &Presentation,
    destination: &Path,
) -> Result<ExportBundleReport> {
    if doc.kind() != NativeKind::Presentation {
        return Err(CompatError::Unsupported(
            "theme package wrapping is separate from presentation bundles".into(),
        ));
    }
    let raw = doc.export_edited(presentation)?;
    let mut root = Message::parse(&raw)?;
    let mut assets: Vec<Asset> = vec![];
    let mut names: HashMap<PathBuf, String> = HashMap::new();
    let mut total = raw.len() as u64;
    let mut extension_metadata = false;
    visit_media(&mut root, &mut |media| {
        let mut url = media.child(2)?;
        let reference = native_media::url_path(&url);
        if reference.is_empty() {
            return Ok(());
        }
        let source =
            source_path(&reference, presentation.source_path.as_deref())?.canonicalize()?;
        let name = if let Some(name) = names.get(&source) {
            name.clone()
        } else {
            if assets.len() + 1 >= MAX_ENTRIES {
                return Err(CompatError::UnsafeArchive(
                    "bundle exceeds 4096 entries".into(),
                ));
            }
            let file = fs::File::open(&source)?;
            let meta = file.metadata()?;
            if !meta.is_file() || meta.len() > crate::archive::MAX_MEDIA {
                return Err(CompatError::UnsafeArchive(
                    "bundle asset is not a regular file or exceeds 16 GiB".into(),
                ));
            }
            total = total
                .checked_add(meta.len())
                .ok_or_else(|| CompatError::UnsafeArchive("bundle size overflow".into()))?;
            if total > MAX_TOTAL {
                return Err(CompatError::UnsafeArchive(
                    "bundle exceeds 64 GiB expanded size".into(),
                ));
            }
            let extension = source
                .extension()
                .and_then(|s| s.to_str())
                .filter(|s| {
                    !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                .unwrap_or("bin")
                .to_ascii_lowercase();
            let name = format!("Media/asset-{:04}.{extension}", assets.len() + 1);
            names.insert(source.clone(), name.clone());
            assets.push(Asset {
                source,
                name: name.clone(),
                file,
                length: meta.len(),
                modified: meta.modified().ok(),
            });
            name
        };
        if media.field(5).is_some() && media.child(5)?.fields.iter().any(|f| f.number != 1) {
            extension_metadata = true;
        }
        native_media::set_relative_url(&mut url, &name)?;
        media.set_child(2, &url);
        Ok(())
    })?;
    let native = root.encode();
    if native.len() > crate::MAX_DOCUMENT
        || total - raw.len() as u64 + native.len() as u64 > MAX_TOTAL
    {
        return Err(CompatError::UnsafeArchive(
            "bundle document exceeds expanded size bounds".into(),
        ));
    }
    // Verify the native projection after patching and before touching a destination.
    ProDocument::parse(&native)?;
    if let Ok(existing) = destination.canonicalize()
        && (assets.iter().any(|a| a.source == existing)
            || presentation
                .source_path
                .as_ref()
                .and_then(|p| Path::new(p).canonicalize().ok())
                .is_some_and(|p| p == existing))
    {
        return Err(CompatError::Unsupported(
            "bundle destination is also a source document or media dependency".into(),
        ));
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut zip = zip::ZipWriter::new(staged.as_file_mut());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o644);
        zip.start_file("presentation.pro", options)?;
        zip.write_all(&native)?;
        for asset in &mut assets {
            zip.start_file(
                &asset.name,
                options.large_file(asset.length >= u32::MAX as u64),
            )?;
            let copied = std::io::copy(&mut (&mut asset.file).take(asset.length + 1), &mut zip)?;
            let after = asset.file.metadata()?;
            if copied != asset.length
                || after.len() != asset.length
                || asset
                    .modified
                    .zip(after.modified().ok())
                    .is_some_and(|(before, after)| before != after)
            {
                return Err(CompatError::Unsupported(format!(
                    "asset changed while exporting: {}",
                    asset.source.display()
                )));
            }
        }
        zip.finish()?;
    }
    staged.as_file().sync_all()?;
    staged.persist(destination).map_err(|e| e.error)?;
    let mut warnings=vec!["Schema-based ZIP payload: opening this package in the source application has not been verified. The ZIP layout and ROOT_CURRENT_RESOURCE path use remain acceptance tests.".into(),"Recognized static image/fill/media-action dependencies are packed. Dependencies in unsupported native actions or opaque extensions remain in the original bytes and are not automatically discovered.".into()];
    #[cfg(unix)]
    if let Err(error) = fs::File::open(parent).and_then(|f| f.sync_all()) {
        warnings.push(format!(
            "Bundle replacement completed, but directory durability could not be confirmed: {error}"
        ));
    }
    if extension_metadata {
        warnings.push("Image metadata contains unmodeled extension fields. Their bytes are preserved; legacy paths inside those extensions are not rewritten.".into());
    }
    Ok(ExportBundleReport {
        media_files: assets.len(),
        media_bytes: assets.iter().map(|a| a.length).sum(),
        warnings,
    })
}
pub(crate) fn source_path(reference: &str, source_document: Option<&str>) -> Result<PathBuf> {
    let path = Path::new(reference);
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    if !path.is_absolute()
        && let Some(document) = source_document
    {
        let local = Path::new(document)
            .parent()
            .unwrap_or(Path::new("."))
            .join(path);
        if local.is_file() {
            return Ok(local);
        }
    }
    Err(CompatError::Io(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("bundle media dependency is missing: {reference}"),
    )))
}
fn static_media(media: &Message) -> bool {
    media.field(2).is_some() && [4, 5, 6].iter().any(|n| media.field(*n).is_some())
}
pub(crate) fn visit_media(
    root: &mut Message,
    visitor: &mut impl FnMut(&mut Message) -> Result<()>,
) -> Result<()> {
    for ci in 0..root.all(13).count() {
        let mut cue = Message::parse(&root.all(13).nth(ci).unwrap().value)?;
        for ai in 0..cue.all(10).count() {
            let mut action = Message::parse(&cue.all(10).nth(ai).unwrap().value)?;
            if action.field(20).is_some() {
                let mut media_action = action.child(20)?;
                let mut media = media_action.child(5)?;
                if static_media(&media) {
                    visitor(&mut media)?;
                    media_action.set_child(5, &media);
                    action.set_child(20, &media_action);
                }
            }
            if action.field(23).is_some() {
                let mut slide_type = action.child(23)?;
                if slide_type.field(2).is_some() {
                    let mut slide = slide_type.child(2)?;
                    let mut base = slide.child(1)?;
                    for ei in 0..base.all(1).count() {
                        let mut wrapper = Message::parse(&base.all(1).nth(ei).unwrap().value)?;
                        let mut element = wrapper.child(1)?;
                        let mut fill = element.child(9)?;
                        if fill.field(3).is_some() {
                            let mut media = fill.child(3)?;
                            if static_media(&media) {
                                visitor(&mut media)?;
                                fill.set_child(3, &media);
                                element.set_child(9, &fill);
                                wrapper.set_child(1, &element);
                                base.replace_occurrence(1, ei, wrapper.encode())?;
                            }
                        }
                    }
                    slide.set_child(1, &base);
                    slide_type.set_child(2, &slide);
                    action.set_child(23, &slide_type);
                }
            }
            cue.replace_occurrence(10, ai, action.encode())?;
        }
        root.replace_occurrence(13, ci, cue.encode())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::{MediaAsset, MediaKind, ObjectContent, ObjectFill, SlideObject, new_id};
    fn native(directory: &Path) -> ProDocument {
        fs::create_dir_all(directory.join("left space")).unwrap();
        fs::create_dir_all(directory.join("right")).unwrap();
        fs::write(directory.join("left space/scene.png"), b"left image").unwrap();
        fs::write(directory.join("right/scene.png"), b"right image").unwrap();
        fs::write(directory.join("loop.mp4"), b"video bytes").unwrap();
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides[0].objects[0].fill = Some(ObjectFill::Image {
            path: directory
                .join("left space/scene.png")
                .to_string_lossy()
                .into_owned(),
            opacity: 1.,
        });
        p.slides[0].objects.push(SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            id: new_id(),
            name: "Second image".into(),
            rect: Default::default(),
            rotation: 0.,
            visible: true,
            fill: None,
            content: ObjectContent::Image {
                path: directory
                    .join("right/scene.png")
                    .to_string_lossy()
                    .into_owned(),
                opacity: 0.75,
            },
        });
        let media = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: "Loop".into(),
            path: directory.join("loop.mp4").to_string_lossy().into_owned(),
            kind: MediaKind::Video,
            looping: true,
            muted: true,
        };
        p.slides[0].media = Some(media.clone());
        p.slides[1].media = Some(media);
        let mut root = Message::parse(&crate::export_new(&p).unwrap()).unwrap();
        root.push(900, 2, vec![255, 0, 1, 13]);
        visit_media(&mut root, &mut |media| {
            let mut url = media.child(2)?;
            url.push(700, 2, vec![255, 1, 0]);
            let mut local = Message::default();
            local.set_uint(1, 12);
            local.set_text(2, "historical/path");
            local.push(701, 2, vec![0, 255, 2]);
            url.set_child(4, &local);
            media.set_child(2, &url);
            if media.field(5).is_some() {
                let mut properties = media.child(5)?;
                properties.push(702, 2, vec![3, 255, 0]);
                media.set_child(5, &properties);
            }
            Ok(())
        })
        .unwrap();
        ProDocument::parse(&root.encode()).unwrap()
    }
    #[test]
    fn streaming_bundle_relative_urls_unknown_fields_and_managed_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let doc = native(d.path());
        let p = doc.presentation();
        let dest = d.path().join("event.proBundle");
        fs::write(&dest, b"previous bundle").unwrap();
        let report = export_bundle(&doc, &p, &dest).unwrap();
        assert_eq!(report.media_files, 3);
        assert_eq!(report.media_bytes, 10 + 11 + 11);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("unmodeled extension"))
        );
        let mut archive = zip::ZipArchive::new(fs::File::open(&dest).unwrap()).unwrap();
        assert_eq!(archive.len(), 4);
        let mut raw = vec![];
        archive
            .by_name("presentation.pro")
            .unwrap()
            .read_to_end(&mut raw)
            .unwrap();
        let mut root = Message::parse(&raw).unwrap();
        assert_eq!(
            root.field(900).unwrap().raw,
            Message::parse(doc.original_bytes())
                .unwrap()
                .field(900)
                .unwrap()
                .raw
        );
        let mut visited = 0;
        visit_media(&mut root, &mut |media| {
            visited += 1;
            let url = media.child(2)?;
            assert!(url.field(1).is_none());
            assert!(url.field(5).is_none());
            assert!(url.text(2).starts_with("Media/asset-"));
            assert!(!url.text(2).contains('\\'));
            assert_eq!(url.child(4)?.uint(1), 12);
            assert_eq!(url.child(4)?.text(2), url.text(2));
            assert_eq!(url.field(700).unwrap().value, vec![255, 1, 0]);
            assert_eq!(url.child(4)?.field(701).unwrap().value, vec![0, 255, 2]);
            if media.field(5).is_some() {
                assert_eq!(media.child(5)?.field(702).unwrap().value, vec![3, 255, 0]);
            }
            assert!(archive.by_name(&url.text(2)).is_ok());
            Ok(())
        })
        .unwrap();
        assert_eq!(visited, 4);
        let imported = crate::import_path_with_assets(&dest, &d.path().join("managed")).unwrap();
        assert_eq!(imported.media.len(), 3);
        let slide = &imported.presentations[0].slides[0];
        let Some(ObjectFill::Image { path, .. }) = &slide.objects[0].fill else {
            panic!()
        };
        assert_eq!(fs::read(path).unwrap(), b"left image");
        let ObjectContent::Image { path, .. } = &slide.objects[1].content else {
            panic!()
        };
        assert_eq!(fs::read(path).unwrap(), b"right image");
        let media = slide.media.as_ref().unwrap();
        assert_eq!(fs::read(&media.path).unwrap(), b"video bytes");
        assert!(media.looping);
        assert!(media.muted);
    }
    #[test]
    fn missing_oversized_and_unknown_external_dependencies_preserve_existing_destination() {
        let d = tempfile::tempdir().unwrap();
        let doc = native(d.path());
        let p = doc.presentation();
        let dest = d.path().join("event.zip");
        fs::write(&dest, b"keep this exact destination").unwrap();
        fs::remove_file(d.path().join("loop.mp4")).unwrap();
        assert!(export_bundle(&doc, &p, &dest).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"keep this exact destination");
        fs::File::create(d.path().join("loop.mp4"))
            .unwrap()
            .set_len(crate::archive::MAX_MEDIA + 1)
            .unwrap();
        assert!(export_bundle(&doc, &p, &dest).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"keep this exact destination");
        fs::write(d.path().join("loop.mp4"), b"video bytes").unwrap();
        let mut root = Message::parse(doc.original_bytes()).unwrap();
        visit_media(&mut root, &mut |media| {
            let mut url = media.child(2)?;
            let mut external = Message::default();
            external.push(999, 2, vec![255, 0, 1]);
            url.set_child(5, &external);
            media.set_child(2, &url);
            Ok(())
        })
        .unwrap();
        let doc = ProDocument::parse(&root.encode()).unwrap();
        assert!(export_bundle(&doc, &doc.presentation(), &dest).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"keep this exact destination");
        assert!(
            fs::read_dir(d.path()).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".tmp"))
        );
    }
    #[test]
    fn bundle_refuses_source_overwrite_and_theme_payload() {
        let d = tempfile::tempdir().unwrap();
        let doc = native(d.path());
        let p = doc.presentation();
        let source = d.path().join("loop.mp4");
        assert!(export_bundle(&doc, &p, &source).is_err());
        assert_eq!(fs::read(source).unwrap(), b"video bytes");
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides[0].notes.clear();
        let raw = crate::export_theme(&p).unwrap();
        let theme = ProDocument::parse(&raw).unwrap();
        let dest = d.path().join("theme.zip");
        fs::write(&dest, b"old").unwrap();
        assert!(export_bundle(&theme, &theme.presentation(), &dest).is_err());
        assert_eq!(fs::read(dest).unwrap(), b"old");
    }
}
