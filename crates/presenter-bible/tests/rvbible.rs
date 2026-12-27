//! Synthetic local packages. No supplied translations are part of the repository.
use presenter_bible::BibleLibrary;
use rusqlite::{Connection, MAIN_DB};
use std::io::{Cursor, Write};
use std::path::Path;
use zip::{ZipWriter, write::SimpleFileOptions};

fn write_archive(file: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    std::fs::write(file, zip.finish().unwrap().into_inner()).unwrap();
}

const INFO: &str = "<RVBibleMetdata><name>Test edition</name><abbreviation>TEST+</abbreviation><licenseType>0</licenseType></RVBibleMetdata>";
const META: &str = r#"<DBLMetadata>
<bookNames><book code="JHN"><short>Книга для проверки</short><abbr>Уч.</abbr></book></bookNames>
<contents><bookList default="yes"><books><book code="JHN"/></books></bookList></contents>
</DBLMetadata>"#;
const JHN: &str = r#"<usx version="2.0"><book code="JHN">Example</book>
<para style="mt">Heading</para><chapter number="3"/>
<para style="p"><verse number="16"/>Первый <char style="em">текст</char><note>editorial</note>.</para>
<para style="s1">Divider</para><para style="p"><verse number="17"/>Другая строка.</para>
<para style="q1">Продолжение.<verse eid="JHN 3:17"/></para></usx>"#;

#[test]
fn usx_aliases_parallel_codes_inline_text_and_mirror_folders() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Новый перевод.RVBIBLE");
    write_archive(
        &file,
        &[
            ("rvmetadata.xml", INFO.as_bytes()),
            ("metadata.xml", META.as_bytes()),
            ("USX/JHN.usx", JHN.as_bytes()),
            ("USX_1/JHN.usx", JHN.as_bytes()),
        ],
    );
    let db = BibleLibrary::open(root.path()).unwrap();
    let installed = db.import_file(&file).unwrap();
    assert_eq!(installed.id, "TEST+");
    assert_eq!(installed.verse_count, 2);
    assert_eq!(db.import_file(&file).unwrap(), installed);
    assert_eq!(db.translations().unwrap().len(), 1);
    let list = db.passage(&installed.id, "Ин", 3, 16, 17).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].text, "Первый текст.");
    assert_eq!(list[1].text, "Другая строка. Продолжение.");
    assert_eq!(
        db.book_code(&installed.id, &list[0].book)
            .unwrap()
            .as_deref(),
        Some("JOH")
    );
    for alias in ["John", "JHN", "Иоанна", "Уч.", "Книга для проверки"] {
        assert_eq!(db.passage(&installed.id, alias, 3, 16, 17).unwrap(), list);
    }
    assert!(db.search(&installed.id, "editorial", 5).unwrap().is_empty());
    assert_eq!(db.search(&installed.id, "текст", 5).unwrap(), list[..1]);
}

fn sql() -> Vec<u8> {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE ZBIBLE(Z_PK INTEGER PRIMARY KEY,ZBIBLE_ABBREVIATION TEXT);
    INSERT INTO ZBIBLE VALUES (44,'TEST+');
    CREATE TABLE ZBOOK(Z_PK INTEGER PRIMARY KEY,ZBOOK_INDEX INTEGER,ZBOOK_NAME TEXT,ZTOBIBLE INTEGER);
    INSERT INTO ZBOOK VALUES (7,2,'Ikkinchi',44),(9,1,'Qo‘shiq',44);
    CREATE TABLE ZCHAPTER(Z_PK INTEGER PRIMARY KEY,ZCHAPTER_NUMBER INTEGER,ZTOBOOK INTEGER);
    INSERT INTO ZCHAPTER VALUES (22,1,7),(33,1,9);
    CREATE TABLE ZVERSE(ZTOCHAPTER INTEGER,ZVERSE_NUMBER INTEGER,ZVERSE_CONTENT TEXT);
    INSERT INTO ZVERSE VALUES (22,1,'Test'),(33,3,'Koʻrinish'),(33,2,''),(33,1,'Avval');").unwrap();
    c.serialize(MAIN_DB).unwrap().to_vec()
}

#[test]
fn sqlite_read_only_book_order_real_numbers_and_uzbek_typography() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Тест с пробелами.rvbible");
    write_archive(
        &file,
        &[
            ("rvmetadata.xml", INFO.as_bytes()),
            ("Имя файла.sqlite3", &sql()),
        ],
    );
    let before = std::fs::read(&file).unwrap();
    let db = BibleLibrary::open(root.path()).unwrap();
    let tr = db.import_file(&file).unwrap();
    assert_eq!(tr.verse_count, 3);
    let index = db.index(&tr.id).unwrap();
    assert_eq!(index[0].name, "Qo‘shiq");
    assert_eq!(index[0].chapters[0].verses, [1, 3]);
    let list = db.passage(&tr.id, "qo'shiq", 1, 1, 3).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        db.adjacent(&tr.id, &list[0], true).unwrap(),
        Some(list[1].clone())
    );
    assert_eq!(list[1].text, "Koʻrinish");
    for q in ["ko'rinish", "KO‘RINISH", "koʼrinish", "Koʻrinish"] {
        assert_eq!(db.search(&tr.id, q, 1).unwrap(), list[1..]);
    }
    assert_eq!(before, std::fs::read(&file).unwrap());
}

#[test]
fn invalid_sources_never_replace_an_installed_translation() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("bad.rvbible");
    let db = BibleLibrary::open(root.path()).unwrap();
    write_archive(
        &file,
        &[("rvmetadata.xml", INFO.as_bytes()), ("db.sqlite3", &sql())],
    );
    let orig = db.import_file(&file).unwrap();
    for (name, payload) in [
        ("USX_1/JHN.usx", "different"),
        ("../bad.usx", "invalid"),
        (
            "license.xml",
            "<license><allowOffline>false</allowOffline></license>",
        ),
        ("db.sqlite3", "not a database"),
        ("USX/GEN.usx", JHN),
    ] {
        write_archive(
            &file,
            &[
                ("rvmetadata.xml", INFO.as_bytes()),
                ("metadata.xml", META.as_bytes()),
                ("USX/JHN.usx", JHN.as_bytes()),
                (name, payload.as_bytes()),
            ],
        );
        assert!(db.import_file(&file).is_err(), "{name}");
    }
    for info in [
        INFO.replace(">0<", ">1<"),
        INFO.replace("TEST+", "russyn"),
        "<!DOCTYPE test><test/>".into(),
    ] {
        write_archive(
            &file,
            &[("rvmetadata.xml", info.as_bytes()), ("db.sqlite3", &sql())],
        );
        assert!(db.import_file(&file).is_err());
    }
    for content in [sql()[..165].to_vec(), vec![1, 2, 3]] {
        write_archive(
            &file,
            &[
                ("rvmetadata.xml", INFO.as_bytes()),
                ("db.sqlite3", &content),
            ],
        );
        assert!(db.import_file(&file).is_err());
    }
    assert_eq!(db.translations().unwrap(), [orig]);
    assert_eq!(db.search("TEST+", "Avval", 10).unwrap().len(), 1);
    assert!(!root.path().join("db.sqlite3").exists());
}
