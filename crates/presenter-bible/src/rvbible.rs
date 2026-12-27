//! Read local, unprotected RVBible editions. Never extract paths from an
//! archive, attach the supplied database to the library or execute its SQL.
use crate::{BibleError, Result, Source, Verse, synodal::BOOKS};
use roxmltree::{Document, Node, ParsingOptions};
use rusqlite::{Connection, MAIN_DB, limits::Limit};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read};

const MAX_UNPACKED: u64 = 96 * 1024 * 1024;
const MAX_XML: u64 = 8 * 1024 * 1024;

fn invalid(reason: &str) -> BibleError {
    BibleError::Invalid(format!("RVBible — {reason}"))
}

fn xml(bytes: &[u8]) -> Result<Document<'_>> {
    let utf8 = std::str::from_utf8(bytes).map_err(|_| invalid("expected UTF-8 XML"))?;
    Document::parse_with_options(
        utf8,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 150_000,
            ..Default::default()
        },
    )
    .map_err(|_| invalid("invalid XML or unsupported entities"))
}

fn child_text<'a>(parent: Node<'a, '_>, tag: &str) -> Option<&'a str> {
    parent
        .children()
        .find(|c| c.has_tag_name(tag))?
        .text()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn archive(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let bad_zip = |_| invalid("invalid or encrypted ZIP archive");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(bad_zip)?;
    if zip.len() > 512 || zip.has_overlapping_files().map_err(bad_zip)? {
        return Err(invalid("too many or overlapping entries"));
    }
    let mut entries = BTreeMap::new();
    let mut remaining = MAX_UNPACKED;
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(bad_zip)?;
        let name = file.name().to_ascii_lowercase();
        if file.enclosed_name().is_none()
            || file.is_symlink()
            || file.encrypted()
            || name.contains(['\\', ':', '\0'])
            || name.len() > 1024
            || name.split('/').any(|p| matches!(p, "." | ".."))
        {
            return Err(invalid("unsafe or protected archive entry"));
        }
        let size = file.size();
        if size > remaining {
            return Err(invalid("archive exceeds the uncompressed size limit"));
        }
        remaining -= size;
        if file.is_dir() {
            continue;
        }
        if !(name.ends_with(".sqlite3")
            || name.ends_with(".usx")
            || matches!(
                name.as_str(),
                "rvmetadata.xml" | "metadata.xml" | "license.xml"
            ))
        {
            continue;
        }
        if !name.ends_with(".sqlite3") && size > MAX_XML {
            return Err(invalid("oversized XML entry"));
        }
        let mut data = Vec::new();
        file.take(size + 1).read_to_end(&mut data)?;
        if data.len() as u64 != size || entries.insert(name, data).is_some() {
            return Err(invalid("duplicate or truncated archive entry"));
        }
    }
    Ok(entries)
}

pub(super) fn parse(bytes: &[u8]) -> Result<Source> {
    let files = archive(bytes)?;
    let info = xml(files
        .get("rvmetadata.xml")
        .ok_or_else(|| invalid("rvmetadata.xml is missing"))?)?;
    let root = info.root_element();
    // Both spellings occur in metadata. The first is used by the supplied files.
    if !matches!(root.tag_name().name(), "RVBibleMetdata" | "RVBibleMetadata") {
        return Err(invalid("invalid translation metadata"));
    }
    if child_text(root, "licenseType") != Some("0") {
        return Err(invalid("only unprotected local editions are supported"));
    }
    if let Some(data) = files.get("license.xml") {
        let license = xml(data)?;
        if !license
            .descendants()
            .any(|n| n.has_tag_name("allowOffline") && n.text().is_some_and(|t| t.trim() == "true"))
        {
            return Err(invalid("offline use unavailable"));
        }
    }
    let field = |key| {
        child_text(root, key).ok_or_else(|| invalid("translation name or abbreviation missing"))
    };
    let id = field("abbreviation")?.to_owned();
    if id.eq_ignore_ascii_case(crate::SYNODAL_ID) {
        return Err(invalid(
            "this identifier is reserved for the bundled edition",
        ));
    }
    let mut source = Source {
        id,
        name: field("name")?.to_owned(),
        verses: vec![],
        aliases: vec![],
    };
    let mut sqlite = files.iter().filter(|(k, _)| k.ends_with(".sqlite3"));
    let has_usx = files.keys().any(|k| k.ends_with(".usx"));
    match (sqlite.next(), sqlite.next(), has_usx) {
        (Some((_, data)), None, false) => read_sqlite(data, &mut source)?,
        (None, None, true) => read_usx(&files, &mut source)?,
        _ => return Err(invalid("expected one SQLite or USX edition")),
    }
    Ok(source)
}

// The bundled public domain edition and USX use different codes for some
// books. Use the same aliases for passage lookup and parallel translations.
fn canonical(code: &str) -> &str {
    match code {
        "SNG" => "SOL",
        "EZK" => "EZE",
        "JOL" => "JOE",
        "NAM" => "NAH",
        "MRK" => "MAR",
        "JHN" => "JOH",
        "PHP" => "PHI",
        "JAS" => "JAM",
        "1JN" => "1JO",
        "2JN" => "2JO",
        "3JN" => "3JO",
        _ => code,
    }
}
fn aliases(source: &mut Source, book: &str, row: &str) {
    for name in row.split('|') {
        source.aliases.push((name.to_owned(), book.to_owned()));
    }
}

fn read_sqlite(data: &[u8], source: &mut Source) -> Result<()> {
    if !data.starts_with(b"SQLite format 3\0") {
        return Err(invalid("unsupported or protected database"));
    }
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact(MAIN_DB, data, data.len(), true)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA temp_store=MEMORY;")?;
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1024 * 1024)?;
    let mut budget = 5000;
    db.progress_handler(
        10_000,
        Some(move || {
            budget -= 1;
            budget <= 0
        }),
    );
    // Do not query views or virtual tables. Only read fixed, known columns.
    let tables: i64 = db.query_row(
        "SELECT count(*) FROM pragma_table_list WHERE schema='main' AND type='table'
         AND upper(name) IN ('ZBOOK','ZCHAPTER','ZVERSE','ZBIBLE')",
        [],
        |r| r.get(0),
    )?;
    if tables != 4 {
        return Err(invalid("missing book, chapter or verse table"));
    }
    let editions: i64 = db.query_row("SELECT count(*) FROM ZBIBLE", [], |r| r.get(0))?;
    let (bible, abbr): (i64, String) =
        db.query_row("SELECT Z_PK,ZBIBLE_ABBREVIATION FROM ZBIBLE", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if editions != 1 || !abbr.trim().eq_ignore_ascii_case(&source.id) {
        return Err(invalid("inconsistent translation metadata"));
    }
    let mut books = BTreeMap::new();
    let mut q = db.prepare("SELECT ZBOOK_INDEX,ZBOOK_NAME,ZTOBIBLE FROM ZBOOK LIMIT 257")?;
    let mut rows = q.query([])?;
    while let Some(row) = rows.next()? {
        let index = row.get::<_, usize>(0)?;
        let name = row.get::<_, String>(1)?;
        if row.get::<_, i64>(2)? != bible
            || name.trim().is_empty()
            || name.len() > 256
            || books.len() >= 256
            || books.insert(index, name).is_some()
        {
            return Err(invalid("invalid or duplicate book"));
        }
    }
    // A compact selection or an alternative canon may use different indices.
    // Infer 1-based positions only for a complete 66-book edition.
    if books.keys().copied().eq(1..=66) {
        for (book, row) in books.values().zip(BOOKS.lines()) {
            aliases(source, book, row);
        }
    }
    let count = db.query_row("SELECT count(*) FROM ZVERSE", [], |r| r.get::<_, usize>(0))?;
    if !(1..=200000).contains(&count) {
        return Err(invalid("invalid number of verses"));
    }
    let mut q = db.prepare(
        "SELECT b.ZBOOK_INDEX,c.ZCHAPTER_NUMBER,v.ZVERSE_NUMBER,v.ZVERSE_CONTENT
        FROM ZVERSE v JOIN ZCHAPTER c ON c.Z_PK=v.ZTOCHAPTER JOIN ZBOOK b ON b.Z_PK=c.ZTOBOOK
        ORDER BY b.ZBOOK_INDEX,c.ZCHAPTER_NUMBER,v.ZVERSE_NUMBER LIMIT 200001",
    )?;
    let mut rows = q.query([])?;
    let mut total = 0;
    let mut previous = None;
    while let Some(row) = rows.next()? {
        let index = row.get::<_, usize>(0)?;
        let chapter = row.get::<_, u32>(1)?;
        let verse = row.get::<_, u32>(2)?;
        let key = (index, chapter, verse);
        if !(1..=10000).contains(&chapter) || !(1..=10000).contains(&verse) || previous == Some(key)
        {
            return Err(invalid("invalid or duplicate verse number"));
        }
        previous = Some(key);
        total += 1;
        let text = row.get::<_, String>(3)?;
        // Some editions include empty placeholders. Do not lose the following
        // text by renumbering, or invent an automatic bridge to a previous verse.
        if text.trim().is_empty() {
            continue;
        }
        let book = books
            .get(&index)
            .ok_or_else(|| invalid("unknown book"))?
            .to_owned();
        source.verses.push(Verse {
            book,
            chapter,
            verse,
            text,
        });
    }
    if total != count {
        return Err(invalid("some verses are not linked to a chapter or book"));
    }
    Ok(())
}

fn read_usx(files: &BTreeMap<String, Vec<u8>>, source: &mut Source) -> Result<()> {
    let meta = xml(files
        .get("metadata.xml")
        .ok_or_else(|| invalid("metadata.xml is missing"))?)?;
    let mut books = HashMap::new();
    let mut order = Vec::new();
    for b in meta.descendants().filter(|n| n.has_tag_name("book")) {
        let Some(code) = b.attribute("code") else {
            continue;
        };
        if b.parent_element()
            .is_some_and(|p| p.has_tag_name("bookNames"))
        {
            if books.insert(code, b).is_some() {
                return Err(invalid("duplicate book metadata"));
            }
        } else if b.parent_element().is_some_and(|p| p.has_tag_name("books"))
            && !b
                .ancestors()
                .any(|p| p.has_tag_name("bookList") && p.attribute("default") == Some("no"))
        {
            order.push(code);
        }
    }
    let mut parts = BTreeMap::new();
    for (name, data) in files.iter().filter(|(key, _)| key.ends_with(".usx")) {
        let (folder, file) = name
            .split_once('/')
            .ok_or_else(|| invalid("invalid USX path"))?;
        if !matches!(folder, "usx" | "usx_1") || file.contains('/') {
            return Err(invalid("unsupported USX folder"));
        }
        let code = file.trim_end_matches(".usx").to_ascii_uppercase();
        if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(invalid("invalid USX book code"));
        }
        // Some archives contain a second complete copy of the exact same text.
        if let Some(other) = parts.insert(code, data)
            && other != data
        {
            return Err(invalid("conflicting USX book copies"));
        }
    }
    if order.is_empty() {
        order = meta
            .descendants()
            .filter(|n| {
                n.has_tag_name("book")
                    && n.parent_element()
                        .is_some_and(|p| p.has_tag_name("bookNames"))
            })
            .filter_map(|n| n.attribute("code"))
            .collect();
    }
    if order.len() != parts.len() || order.len() > 256 {
        return Err(invalid("missing or unexpected USX book"));
    }
    let mut seen = HashSet::new();
    for code in order {
        if !seen.insert(code) {
            return Err(invalid("duplicate USX book"));
        }
        let data = parts
            .get(code)
            .ok_or_else(|| invalid("USX book is missing"))?;
        let doc = xml(data)?;
        let root = doc.root_element();
        let info = root
            .children()
            .find(|b| b.has_tag_name("book"))
            .ok_or_else(|| invalid("missing USX book identifier"))?;
        if !root.has_tag_name("usx") || info.attribute("code") != Some(code) {
            return Err(invalid("USX book does not match the catalog"));
        }
        let labels = books.get(code);
        let book = labels
            .and_then(|n| child_text(*n, "short").or_else(|| child_text(*n, "long")))
            .or_else(|| info.text().map(str::trim))
            .filter(|n| !n.is_empty())
            .unwrap_or(code);
        if book.len() > 256 {
            return Err(invalid("USX book name too long"));
        }
        if let Some(row) = BOOKS
            .lines()
            .find(|s| s.split('|').next() == Some(canonical(code)))
        {
            aliases(source, book, row);
        }
        source.aliases.push((code.into(), book.into()));
        if let Some(n) = labels {
            for field in ["long", "short", "abbr"] {
                if let Some(name) = child_text(*n, field) {
                    source.aliases.push((name.into(), book.into()));
                }
            }
        }
        usx_book(root, book, &mut source.verses)?;
    }
    Ok(())
}

fn usx_book(root: Node<'_, '_>, book: &str, verses: &mut Vec<Verse>) -> Result<()> {
    let mut chapter = None;
    let mut current: Option<Verse> = None;
    let before = verses.len();
    let finish = |v: &mut Option<Verse>, out: &mut Vec<Verse>| -> Result<()> {
        if let Some(v) = v.take()
            && !v.text.trim().is_empty()
        {
            if out.len() >= 200000 {
                return Err(invalid("too many verses"));
            }
            out.push(v);
        }
        Ok(())
    };
    for node in root.descendants() {
        if node.ancestors().nth(64).is_some() {
            return Err(invalid("USX nesting limit exceeded"));
        }
        if node.has_tag_name("para")
            && let Some(v) = &mut current
        {
            v.text.push(' ');
        }
        if node.ancestors().any(|p| {
            p.has_tag_name("note")
                || p.has_tag_name("sidebar")
                || p.has_tag_name("para")
                    && p.attribute("style").is_some_and(|s| {
                        s.starts_with("mt")
                            || s.starts_with('s')
                            || matches!(s, "h" | "r" | "d" | "cl" | "toc1" | "toc2" | "toc3")
                    })
        }) {
            continue;
        }
        let number = || {
            node.attribute("number")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|n| (1..=10000).contains(n))
                .ok_or_else(|| invalid("expected a single numeric chapter or verse"))
        };
        if node.has_tag_name("chapter") {
            finish(&mut current, verses)?;
            chapter = if node.has_attribute("eid") {
                None
            } else {
                Some(number()?)
            };
        } else if node.has_tag_name("verse") {
            finish(&mut current, verses)?;
            if !node.has_attribute("eid") {
                current = Some(Verse {
                    book: book.to_string(),
                    chapter: chapter.ok_or_else(|| invalid("verse outside a chapter"))?,
                    verse: number()?,
                    text: String::new(),
                });
            }
        } else if let Some(v) = &mut current
            && node.is_text()
        {
            v.text.push_str(node.text().unwrap_or_default());
            if v.text.len() > 65536 {
                return Err(invalid("verse text exceeds 64 KiB"));
            }
        }
    }
    finish(&mut current, verses)?;
    if before == verses.len() {
        return Err(invalid("empty USX book"));
    }
    Ok(())
}
