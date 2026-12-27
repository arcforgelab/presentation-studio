use presenter_compat::{CompatError, ProDocument};
use presenter_core::ObjectContent;
const FIXTURE: &[u8] = include_bytes!("fixtures/schema-basic.pro");
#[test]
fn reads_independently_encoded_schema_fixture() {
    let doc = ProDocument::parse(FIXTURE).unwrap();
    let p = doc.presentation();
    assert_eq!(p.id, "90e8f111-1111-4444-aaaa-111111111111");
    let s = &p.slides[0];
    assert_eq!(s.plain_text(), "Бог is good\nAll the time");
    assert_eq!(s.group, "Verse 1");
    assert_eq!(s.notes, "Notes for operator");
    assert_eq!(s.transition_ms, 500);
    assert_eq!(s.objects[0].rect.x, 80.);
    if let ObjectContent::Text { text } = &s.objects[0].content {
        assert_eq!(text.font_size, 64.);
        assert!(text.bold);
        // The RTF switches off bold after the Cyrillic word. Keep its UTF-8
        // byte range instead of rendering the entire object in the base style.
        assert!(
            text.spans
                .iter()
                .any(|s| s.start == 7 && s.bold == Some(false))
        );
    } else {
        panic!("expected text");
    }
    assert!(
        doc.warnings()
            .iter()
            .any(|w| w.contains("non-slide action"))
    );
    assert_eq!(doc.export(&p).unwrap(), FIXTURE);
}
#[test]
fn rich_native_text_is_not_silently_flattened() {
    let doc = ProDocument::parse(FIXTURE).unwrap();
    let mut p = doc.presentation();
    if let ObjectContent::Text { text } = &mut p.slides[0].objects[0].content {
        text.text = "Edited".into();
        text.spans.clear();
    }
    assert!(matches!(doc.export(&p), Err(CompatError::Unsupported(_))));
    p = doc.presentation();
    p.slides[0].objects[0].rect.x = 100.;
    p.slides[0].transition_ms = 750;
    let out = doc.export(&p).unwrap();
    let check = ProDocument::parse(&out).unwrap().presentation();
    assert_eq!(check.slides[0].objects[0].rect.x, 100.);
    assert_eq!(check.slides[0].transition_ms, 750);
    assert_eq!(check.slides[0].plain_text(), "Бог is good\nAll the time");
}

#[test]
fn extracts_and_relinks_native_package_images_and_looping_media() {
    use presenter_core::{MediaAsset, MediaKind, SlideObject};
    use std::{fs, io::Write};
    let d = tempfile::tempdir().unwrap();
    let mut p = presenter_core::Workspace::demo().presentations.remove(0);
    p.slides[0].media = Some(MediaAsset {
        markers: Vec::new(),
        presentation: Default::default(),
        id: presenter_core::new_id(),
        name: "Background".into(),
        path: "/Users/operator/Media/background.mp4".into(),
        kind: MediaKind::Video,
        looping: true,
        muted: true,
    });
    p.slides[0].objects.push(SlideObject {
        builds: Default::default(),
        appearance: Default::default(),
        id: presenter_core::new_id(),
        name: "Logo".into(),
        rect: Default::default(),
        rotation: 0.,
        visible: true,
        fill: None,
        content: ObjectContent::Image {
            path: "/Users/operator/Media/logo.png".into(),
            opacity: 0.8,
        },
    });
    let native = presenter_compat::export_presentation(&p).unwrap();
    let package = d.path().join("event.proBundle");
    let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
    for (name, data) in [
        ("Presentations/song.pro", native.as_slice()),
        ("Media/logo.png", b"image bytes".as_slice()),
        ("Media/background.mp4", b"video bytes".as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    let managed = d.path().join("managed");
    let report = presenter_compat::import_path_with_assets(&package, &managed).unwrap();
    assert_eq!(report.media.len(), 2);
    let slide = &report.presentations[0].slides[0];
    let media = slide.media.as_ref().unwrap();
    assert!(media.looping);
    assert!(media.muted);
    assert_eq!(fs::read(&media.path).unwrap(), b"video bytes");
    assert!(std::path::Path::new(&media.path).starts_with(&managed));
    if let ObjectContent::Image { path, opacity } = &slide.objects[1].content {
        assert_eq!(fs::read(path).unwrap(), b"image bytes");
        assert_eq!(*opacity, 0.8);
    } else {
        panic!("expected image");
    }
    let original = &report.native_documents[0];
    assert_eq!(original.original_bytes(), native);
    let edited = original.export(&report.presentations[0]).unwrap();
    let reparsed = ProDocument::parse(&edited).unwrap().presentation();
    assert_eq!(reparsed.slides[0].media.as_ref().unwrap().path, media.path);
}

#[test]
fn archive_media_import_failure_cleans_staging_directory() {
    use std::{fs, io::Write};
    let d = tempfile::tempdir().unwrap();
    let package = d.path().join("bad.proBundle");
    let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
    for (name, data) in [
        ("Media/logo.png", b"image".as_slice()),
        ("Presentations/bad.pro", b"malformed".as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    let managed = d.path().join("managed");
    assert!(presenter_compat::import_path_with_assets(&package, &managed).is_err());
    assert_eq!(fs::read_dir(managed).unwrap().count(), 0);
}

#[test]
fn zip_symlinks_and_case_collisions_are_rejected_before_asset_writes() {
    use std::{fs, io::Write};
    let d = tempfile::tempdir().unwrap();
    for symlink in [true, false] {
        let package = d.path().join(if symlink {
            "symlink.proBundle"
        } else {
            "collision.proBundle"
        });
        let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        if symlink {
            zip.add_symlink(
                "Media/link.png",
                "/etc/passwd",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        } else {
            for name in ["Media/logo.png", "media/LOGO.PNG"] {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(b"image").unwrap();
            }
        }
        zip.finish().unwrap();
        let managed = d.path().join("managed");
        assert!(matches!(
            presenter_compat::import_path_with_assets(&package, &managed),
            Err(CompatError::UnsafeArchive(_))
        ));
        assert_eq!(fs::read_dir(&managed).unwrap().count(), 0);
    }
}

#[test]
fn missing_uuid_is_rejected_instead_of_assigning_random_restart_identity() {
    let mut m = presenter_compat::wire::Message::parse(FIXTURE).unwrap();
    m.clear(2);
    assert!(matches!(
        ProDocument::parse(&m.encode()),
        Err(CompatError::Unsupported(_))
    ));
}
