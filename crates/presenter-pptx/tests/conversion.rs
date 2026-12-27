use presenter_core::{ObjectContent, ShapeKind, Workspace};
use presenter_pptx::{import_bytes, import_path};
use std::{
    fs,
    io::{Cursor, Write},
};
use zip::{ZipWriter, write::SimpleFileOptions};
const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
fn archive(parts: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn s(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}
fn relations(entries: &[(&str, &str, &str, &str)]) -> Vec<u8> {
    s(&format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>",
        entries
            .iter()
            .map(|(id, kind, target, mode)| format!(
                "<Relationship Id=\"{id}\" Type=\"{REL}{kind}\" Target=\"{target}\" {mode}/>"
            ))
            .collect::<String>()
    ))
}
fn presentation(order: &str) -> Vec<u8> {
    s(&format!(
        "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"{NS}\"><p:sldIdLst>{order}</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/></p:presentation>"
    ))
}
fn slide(body: &str) -> Vec<u8> {
    s(&format!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{NS}\"><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>"
    ))
}
fn text_shape(text: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Lyrics\"/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"6350000\" cy=\"1270000\"/></a:xfrm></p:spPr><p:txBody><a:bodyPr anchor=\"ctr\" lIns=\"0\" rIns=\"0\" tIns=\"0\" bIns=\"0\"/><a:p><a:pPr algn=\"ctr\"><a:defRPr sz=\"2400\"/></a:pPr><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"
    )
}
fn base(
    slides: Vec<(&'static str, Vec<u8>)>,
    rels: Vec<u8>,
    order: &str,
) -> Vec<(&'static str, Vec<u8>)> {
    let mut parts = vec![
        (
            "[Content_Types].xml",
            s("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>"),
        ),
        (
            "_rels/.rels",
            relations(&[("root", "officeDocument", "ppt/presentation.xml", "")]),
        ),
        ("ppt/presentation.xml", presentation(order)),
        ("ppt/_rels/presentation.xml.rels", rels),
    ];
    parts.extend(slides);
    parts
}
#[test]
fn imports_slide_order_emu_geometry_and_editable_utf8_style_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let rich=text_shape("Hello ").replace("</a:r></a:p>","</a:r><a:r><a:rPr b=\"1\" i=\"1\" sz=\"3600\"><a:solidFill><a:srgbClr val=\"FF3300\"/></a:solidFill></a:rPr><a:t>Бог</a:t></a:r></a:p>");
    let bytes = archive(base(
        vec![
            ("ppt/slides/slide1.xml", slide(&rich)),
            ("ppt/slides/slide2.xml", slide(&text_shape("First"))),
        ],
        relations(&[
            ("r1", "slide", "slides/slide1.xml", ""),
            ("r2", "slide", "slides/slide2.xml", ""),
        ]),
        "<p:sldId id=\"257\" r:id=\"r2\"/><p:sldId id=\"256\" r:id=\"r1\"/>",
    ));
    let report = import_bytes(&bytes, "Service", dir.path()).unwrap();
    let p = report.presentation;
    assert_eq!(p.name, "Service");
    assert!(p.source_path.is_none());
    assert_eq!(p.slides[0].plain_text(), "First");
    assert_eq!((p.slides[0].width, p.slides[0].height), (960.0, 540.0));
    let object = &p.slides[1].objects[0];
    assert!((object.rect.x - 10.0).abs() < 0.01);
    assert!((object.rect.y - 20.0).abs() < 0.01);
    assert!((object.rect.width - 500.0).abs() < 0.01);
    let ObjectContent::Text { text } = &object.content else {
        panic!("text must stay editable")
    };
    assert_eq!(text.text, "Hello Бог");
    let span = &text.spans[1];
    assert_eq!((span.start, span.end), (6, 12));
    assert_eq!(span.bold, Some(true));
    assert_eq!(span.italic, Some(true));
    assert_eq!(span.font_size, Some(36.0));
    assert_eq!(span.color, Some([255, 51, 0, 255]));
    assert!(text.text.is_char_boundary(span.end));
    Workspace {
        presentations: vec![p],
        ..Workspace::default()
    }
    .validate()
    .unwrap();
    assert!(report.extracted_assets.is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
#[test]
fn imports_images_to_private_managed_directory_and_preserves_source_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut png = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 30, 40, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let picture = "<p:pic><p:nvPicPr><p:cNvPr id=\"3\" name=\"Photo\"/></p:nvPicPr><p:blipFill><a:blip r:embed=\"photo\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
    let bytes = archive(base(
        vec![
            ("ppt/slides/slide1.xml", slide(picture)),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                relations(&[("photo", "image", "../media/a%20b.png", "")]),
            ),
            ("ppt/media/a b.png", png.clone()),
        ],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        "<p:sldId id=\"256\" r:id=\"r1\"/>",
    ));
    let file = dir.path().join("source.pptx");
    fs::write(&file, &bytes).unwrap();
    let assets = dir.path().join("assets");
    let report = import_path(&file, &assets).unwrap();
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(report.extracted_assets.len(), 1);
    assert_eq!(fs::read(&report.extracted_assets[0]).unwrap(), png);
    // Windows canonical paths use a verbatim prefix. Resolve both sides and
    // require the actual file to be one private staging directory below assets.
    let extracted = fs::canonicalize(&report.extracted_assets[0]).unwrap();
    let root = fs::canonicalize(&assets).unwrap();
    let stage = extracted.parent().unwrap();
    assert_eq!(stage.parent(), Some(root.as_path()));
    assert!(
        stage
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("pptx-")
    );
    assert!(
        !report.extracted_assets[0]
            .to_string_lossy()
            .contains("a b.png")
    );
    assert!(matches!(
        report.presentation.slides[0].objects[0].content,
        ObjectContent::Image { .. }
    ));
}
#[test]
fn keeps_preset_geometry_editable_instead_of_flattening_it_into_boxes() {
    let dir = tempfile::tempdir().unwrap();
    let body = ["star5", "hexagon", "rtTriangle", "rightArrow", "diamond", "roundRect"]
        .iter().enumerate().map(|(i,preset)|format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{preset}"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="{preset}"/><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></p:spPr></p:sp>"#,i+1
        )).collect::<String>();
    let bytes = archive(base(
        vec![("ppt/slides/slide1.xml", slide(&body))],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        r#"<p:sldId id="256" r:id="r1"/>"#,
    ));
    let result = import_bytes(&bytes, "Geometry", dir.path()).unwrap();
    let kinds: Vec<_> = result.presentation.slides[0]
        .objects
        .iter()
        .filter_map(|o| match &o.content {
            ObjectContent::Shape { shape, .. } => Some(shape.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            ShapeKind::Star {
                points: 5,
                depth: 38
            },
            ShapeKind::Polygon { sides: 6 },
            ShapeKind::RightTriangle,
            ShapeKind::Arrow,
            ShapeKind::Diamond,
            ShapeKind::RoundedRectangle { radius: 17 }
        ]
    );
}
#[test]
fn editable_basic_shapes_and_unsupported_features_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let body = "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Circle\"/></p:nvSpPr><p:spPr><a:xfrm rot=\"5400000\"><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm><a:prstGeom prst=\"ellipse\"/><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill><a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill></a:ln></p:spPr></p:sp><p:graphicFrame><a:graphic><a:graphicData><a:tbl/></a:graphicData></a:graphic></p:graphicFrame>";
    let slide = String::from_utf8(slide(body))
        .unwrap()
        .replace("</p:sld>", "<p:timing/></p:sld>");
    let bytes = archive(base(
        vec![("ppt/slides/slide1.xml", s(&slide))],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        "<p:sldId id=\"256\" r:id=\"r1\"/>",
    ));
    let report = import_bytes(&bytes, "Shapes", dir.path()).unwrap();
    let object = &report.presentation.slides[0].objects[0];
    assert_eq!(object.rotation, 90.0);
    assert!(matches!(
        object.content,
        ObjectContent::Shape {
            shape: ShapeKind::Ellipse,
            fill: [255, 0, 0, 255],
            stroke: [0, 0, 255, 255],
            stroke_width: 2.0
        }
    ));
    assert!(report.warnings.iter().any(|w| w.contains("tables")));
    assert!(report.warnings.iter().any(|w| w.contains("animations")));
}
#[test]
fn inherits_placeholder_geometry_and_theme_run_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let body = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Body\"/><p:nvPr><p:ph idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr anchor=\"ctr\" lIns=\"0\" rIns=\"0\" tIns=\"0\" bIns=\"0\"/><a:p><a:r><a:t>Унаследовано</a:t></a:r></a:p></p:txBody></p:sp>";
    let layout=String::from_utf8(slide(&text_shape(""))).unwrap().replace("<p:nvSpPr>","<p:nvSpPr><p:nvPr><p:ph idx=\"1\" type=\"body\"/></p:nvPr>").replace("<p:txBody>","<p:txBody><a:lstStyle><a:lvl1pPr><a:defRPr sz=\"3200\" b=\"1\"><a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr></a:lstStyle>");
    let theme = "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:themeElements><a:clrScheme><a:accent1><a:srgbClr val=\"114477\"/></a:accent1></a:clrScheme><a:fontScheme><a:minorFont><a:latin typeface=\"Theme Sans\"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>";
    let bytes = archive(base(
        vec![
            ("ppt/slides/slide1.xml", slide(body)),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                relations(&[("layout", "slideLayout", "../slideLayouts/layout1.xml", "")]),
            ),
            ("ppt/slideLayouts/layout1.xml", s(&layout)),
            (
                "ppt/slideLayouts/_rels/layout1.xml.rels",
                relations(&[("master", "slideMaster", "../slideMasters/master1.xml", "")]),
            ),
            ("ppt/slideMasters/master1.xml", slide("")),
            (
                "ppt/slideMasters/_rels/master1.xml.rels",
                relations(&[("theme", "theme", "../theme/theme1.xml", "")]),
            ),
            ("ppt/theme/theme1.xml", s(theme)),
        ],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        "<p:sldId id=\"256\" r:id=\"r1\"/>",
    ));
    let report = import_bytes(&bytes, "Layout", dir.path()).unwrap();
    let o = &report.presentation.slides[0].objects[0];
    assert!((o.rect.x - 10.0).abs() < 0.01);
    let ObjectContent::Text { text } = &o.content else {
        panic!()
    };
    assert_eq!(text.font_size, 24.0); // layout's paragraph overrides list size
    assert_eq!(text.color, [17, 68, 119, 255]);
    assert!(text.bold);
    assert_eq!(text.font_family, "Theme Sans");
}
#[test]
fn rejects_zip_traversal_duplicate_names_and_xml_entities_without_writing_assets() {
    let dir = tempfile::tempdir().unwrap();
    for parts in [
        vec![("../escape", vec![])],
        vec![("/absolute", vec![])],
        vec![("ppt/a", vec![]), ("PPT/A", vec![])],
    ] {
        assert!(import_bytes(&archive(parts), "Bad", dir.path()).is_err());
    }
    let mut parts = base(
        vec![(
            "ppt/slides/slide1.xml",
            s("<!DOCTYPE s [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><s>&x;</s>"),
        )],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        "<p:sldId id=\"256\" r:id=\"r1\"/>",
    );
    assert!(import_bytes(&archive(parts.clone()), "Bad", dir.path()).is_err());
    parts.retain(|(p, _)| *p != "ppt/slides/slide1.xml");
    assert!(import_bytes(&archive(parts), "Bad", dir.path()).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
#[test]
fn external_images_are_never_fetched_and_failed_late_conversion_removes_staged_images() {
    let dir = tempfile::tempdir().unwrap();
    let picture = "<p:pic><p:blipFill><a:blip r:embed=\"photo\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
    let bytes = archive(base(
        vec![
            ("ppt/slides/slide1.xml", slide(picture)),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                relations(&[(
                    "photo",
                    "image",
                    "http://127.0.0.1:1/private",
                    "TargetMode=\"External\"",
                )]),
            ),
        ],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        "<p:sldId id=\"256\" r:id=\"r1\"/>",
    ));
    let report = import_bytes(&bytes, "External", dir.path()).unwrap();
    assert!(report.presentation.slides[0].objects.is_empty());
    assert!(report.extracted_assets.is_empty());
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("External picture"))
    );
    let bytes = archive(base(
        vec![
            ("ppt/slides/slide1.xml", slide(picture)),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                relations(&[("photo", "image", "../media/photo.png", "")]),
            ),
            ("ppt/media/photo.png", vec![1, 2, 3]),
        ],
        relations(&[
            ("r1", "slide", "slides/slide1.xml", ""),
            ("r2", "slide", "slides/missing.xml", ""),
        ]),
        "<p:sldId id=\"256\" r:id=\"r1\"/><p:sldId id=\"257\" r:id=\"r2\"/>",
    ));
    assert!(import_bytes(&bytes, "Bad", dir.path()).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn group_translation_scale_notes_and_fade_are_converted() {
    let dir = tempfile::tempdir().unwrap();
    let group = format!(
        "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"2540000\" cy=\"2540000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:grpSpPr>{}</p:grpSp>",
        text_shape("Group")
    );
    let slide = String::from_utf8(slide(&group)).unwrap().replace(
        "</p:sld>",
        "<p:transition spd=\"slow\"><p:fade/></p:transition></p:sld>",
    );
    let notes = String::from_utf8(crate::slide(&text_shape("Speaker notes")))
        .unwrap()
        .replace(
            "<p:nvSpPr>",
            "<p:nvSpPr><p:nvPr><p:ph type=\"body\"/></p:nvPr>",
        );
    let bytes = archive(base(
        vec![
            ("ppt/slides/slide1.xml", s(&slide)),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                relations(&[("notes", "notesSlide", "../notesSlides/notes1.xml", "")]),
            ),
            ("ppt/notesSlides/notes1.xml", s(&notes)),
        ],
        relations(&[("r1", "slide", "slides/slide1.xml", "")]),
        "<p:sldId id=\"256\" r:id=\"r1\"/>",
    ));
    let report = import_bytes(&bytes, "Group", dir.path()).unwrap();
    let slide = &report.presentation.slides[0];
    assert!((slide.objects[0].rect.x - 30.0).abs() < 0.01);
    assert!((slide.objects[0].rect.y - 60.0).abs() < 0.01);
    let ObjectContent::Text { text } = &slide.objects[0].content else {
        panic!()
    };
    assert_eq!(text.font_size, 48.0);
    assert_eq!(slide.notes, "Speaker notes");
    assert_eq!(slide.transition_ms, 1000);
}
