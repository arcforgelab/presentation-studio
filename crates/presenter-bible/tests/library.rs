use presenter_bible::{BibleLibrary, Verse};
use std::{fs, path::Path};
fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
#[test]
fn zefania_mixed_styles_cyrillic_entities_aliases_and_reopen() {
    let d = tempfile::tempdir().unwrap();
    {
        let b = BibleLibrary::open(d.path()).unwrap();
        let t = b.import_file(&fixture("synthetic-zefania.xml")).unwrap();
        assert_eq!(t.id, "synthetic-zef");
        assert_eq!(t.verse_count, 3);
        let span = b
            .span(&t.id, ("уч", 1, 2), ("Учебная книга", 2, 1))
            .unwrap();
        assert_eq!(span.len(), 2);
        assert_eq!(span[1].chapter, 2);
        assert!(b.span(&t.id, ("уч", 2, 1), ("уч", 1, 2)).is_err());
        assert!(
            b.span(&t.id, ("уч", 2, 1), ("уч", 4, 1))
                .unwrap()
                .is_empty()
        );
        let verses = b.passage(&t.id, "уЧ", 1, 1, 2).unwrap();
        assert_eq!(verses[0].text, "Учебный свет & цвет освещает путь.");
        assert_eq!(
            verses[1].text,
            "Это вымышленный текст примечание автора для проверки импорта."
        );
        assert_eq!(verses[0].reference(), "Учебная книга 1:1");
        assert_eq!(
            b.passage(&t.id, "1", 2, 1, 1).unwrap()[0].text,
            "Знаки < > & остаются текстом."
        );
        assert_eq!(
            b.search(&t.id, "све цвет", 5).unwrap(),
            vec![verses[0].clone()]
        );
        assert!(b.search(&t.id, "\" OR *", 5).unwrap().is_empty());
    }
    let b = BibleLibrary::open(d.path()).unwrap();
    assert_eq!(b.translations().unwrap()[0].verse_count, 3);
    assert_eq!(b.search("synthetic-zef", "вымышлен", 1).unwrap().len(), 1);
}
#[test]
fn osis_containers_and_book_title_alias() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    let t = b.import_file(&fixture("synthetic-osis.xml")).unwrap();
    assert_eq!(t.name, "Учебные контейнеры OSIS");
    let verses = b.passage(&t.id, "Test", 1, 1, 2).unwrap();
    assert_eq!(verses[0].book, "Книга примеров");
    assert_eq!(verses[0].text, "Первый разноцветный образец 😀.");
    assert_eq!(verses[1].text, "Второй образец с новой строкой.");
    assert_eq!(b.passage(&t.id, "книга ПРИМЕРОВ", 1, 1, 2).unwrap(), verses);
}
#[test]
fn osis_milestones_preserve_interleaved_text() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    let t = b.import_file(&fixture("synthetic-milestones.xml")).unwrap();
    let v = b.passage(&t.id, "demo", 1, 1, 2).unwrap();
    assert_eq!(v[0].text, "Синтетический первый текст.");
    assert_eq!(v[1].text, "Second <example>.");
}
#[test]
fn invalid_replacement_keeps_old_translation_and_search_index() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    let original = b.import_file(&fixture("synthetic-zefania.xml")).unwrap();
    let bad = d.path().join("bad.json");
    fs::write(&bad,br#"{"id":"synthetic-zef","name":"bad","verses":[{"book":"Book","chapter":1,"verse":1,"text":"one"},{"book":"Book","chapter":1,"verse":1,"text":"duplicate"}]}"#).unwrap();
    assert!(b.import_file(&bad).is_err());
    assert_eq!(b.translations().unwrap(), vec![original]);
    assert_eq!(b.search("synthetic-zef", "учебный", 10).unwrap().len(), 1);
}
#[test]
fn explicit_json_replacement_updates_fts_without_stale_results() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    let path = d.path().join("translation.json");
    let write = |text: &str| {
        fs::write(&path,serde_json::json!({"id":"custom","name":"Custom synthetic","verses":[{"book":"Demo","chapter":1,"verse":1,"text":text}]}).to_string()).unwrap()
    };
    write("before");
    b.import_file(&path).unwrap();
    write("after");
    b.import_file(&path).unwrap();
    assert!(b.search("custom", "before", 10).unwrap().is_empty());
    assert_eq!(b.search("custom", "after", 10).unwrap()[0].text, "after");
    assert!(b.passage("custom", "Demo", 1, 3, 1).is_err());
    assert!(b.search("missing", "after", 10).is_err());
    assert!(b.search("custom", "after", 0).unwrap().is_empty());
}
#[test]
fn rejects_doctype_entities_ranges_unclosed_and_nested_verses() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    for(index,xml)in [r#"<!DOCTYPE osis [<!ENTITY a SYSTEM "file:///etc/passwd">]><osis><osisText osisIDWork="bad"><verse osisID="Demo.1.1">&a;</verse></osisText></osis>"#,r#"<osis><osisText osisIDWork="bad"><verse osisID="Demo.1.1 Demo.1.2">bridge</verse></osisText></osis>"#,r#"<osis><osisText osisIDWork="bad"><verse osisID="Demo.1.1">unclosed"#,r#"<osis><osisText osisIDWork="bad"><verse osisID="Demo.1.1"><verse osisID="Demo.1.2">nested</verse></verse></osisText></osis>"#,r#"<osis><osisText osisIDWork="bad"><verse osisID="Demo.1.1" sID="Demo.1.1"/>orphan</osisText></osis>"#].iter().enumerate(){let path=d.path().join(format!("bad-{index}.xml"));fs::write(&path,xml).unwrap();assert!(b.import_file(&path).is_err(),"accepted bad {index}");}
    assert!(b.translations().unwrap().is_empty());
}
#[test]
fn import_size_bound_rejects_sparse_large_file() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("large.xml");
    fs::File::create(&path)
        .unwrap()
        .set_len(64 * 1024 * 1024 + 1)
        .unwrap();
    let b = BibleLibrary::open(&d.path().join("db")).unwrap();
    assert!(b.import_file(&path).is_err());
}
#[test]
fn verse_reference_is_user_readable() {
    let v = Verse {
        book: "Учебная книга".into(),
        chapter: 2,
        verse: 17,
        text: "Synthetic".into(),
    };
    assert_eq!(v.reference(), "Учебная книга 2:17");
}

#[test]
fn windows_1251_russian_xml_is_decoded_without_text_loss() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    let t = b.import_file(&fixture("synthetic-cp1251.xml")).unwrap();
    assert_eq!(t.name, "Учебная кодировка");
    assert_eq!(
        b.passage(&t.id, "Пример", 1, 1, 1).unwrap()[0].text,
        "Синтетический русский текст."
    );
}

#[test]
fn external_and_undefined_entities_are_never_resolved() {
    let d = tempfile::tempdir().unwrap();
    let b = BibleLibrary::open(d.path()).unwrap();
    for xml in [
        r#"<osis><osisText osisIDWork="entities"><verse osisID="Demo.1.1">before &unknown; after</verse></osisText></osis>"#,
        r#"<!DOCTYPE XMLBIBLE SYSTEM "https://example.invalid/bible.dtd"><XMLBIBLE bibleid="entities" biblename="bad"/>"#,
    ] {
        let path = d.path().join("bad.xml");
        fs::write(&path, xml).unwrap();
        assert!(b.import_file(&path).is_err());
    }
    assert!(b.translations().unwrap().is_empty());
}
