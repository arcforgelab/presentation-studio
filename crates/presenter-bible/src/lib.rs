//! Offline translations. Installing the bundled public-domain edition is optional.
mod synodal;
pub use synodal::{SYNODAL_ID, SYNODAL_NAME};
mod import;
mod rvbible;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};
pub type Result<T> = std::result::Result<T, BibleError>;
#[derive(Debug, thiserror::Error)]
pub enum BibleError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("Invalid Bible import: {0}")]
    Invalid(String),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    pub id: String,
    pub name: String,
    pub verse_count: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verse {
    pub book: String,
    pub chapter: u32,
    pub verse: u32,
    pub text: String,
}
impl Verse {
    pub fn reference(&self) -> String {
        format!("{} {}:{}", self.book, self.chapter, self.verse)
    }
}
#[derive(Debug, Deserialize)]
pub(crate) struct Source {
    pub id: String,
    pub name: String,
    pub verses: Vec<Verse>,
    #[serde(skip)]
    pub aliases: Vec<(String, String)>,
}
const MAX_FILE: u64 = 64 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub name: String,
    /// A known book identifier supplied by the edition. A partial translation
    /// cannot be identified by the position of the book in its index.
    pub code: Option<&'static str>,
    pub chapters: Vec<Chapter>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub number: u32,
    pub verses: Vec<u32>,
}
pub struct BibleLibrary {
    connection: Connection,
}
impl BibleLibrary {
    /// `directory` is an application-owned library directory, not a database file.
    pub fn open(directory: &Path) -> Result<Self> {
        fs::create_dir_all(directory)?;
        let connection = Connection::open(directory.join("bibles.sqlite3"))?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=FULL;PRAGMA foreign_keys=ON;
      CREATE TABLE IF NOT EXISTS translations(id TEXT PRIMARY KEY NOT NULL,name TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS verses(translation_id TEXT NOT NULL,book TEXT NOT NULL,chapter INTEGER NOT NULL,verse INTEGER NOT NULL,text TEXT NOT NULL,position INTEGER NOT NULL,PRIMARY KEY(translation_id,book,chapter,verse),FOREIGN KEY(translation_id) REFERENCES translations(id) ON DELETE CASCADE);
      CREATE INDEX IF NOT EXISTS verse_order ON verses(translation_id, position);
      CREATE TABLE IF NOT EXISTS book_aliases(translation_id TEXT NOT NULL,alias TEXT NOT NULL,book TEXT NOT NULL,PRIMARY KEY(translation_id,alias),FOREIGN KEY(translation_id) REFERENCES translations(id) ON DELETE CASCADE);
      CREATE VIRTUAL TABLE IF NOT EXISTS verse_search USING fts5(translation_id UNINDEXED,book UNINDEXED,chapter UNINDEXED,verse UNINDEXED,text,tokenize='unicode61 remove_diacritics 2');")?;
        Ok(Self { connection })
    }
    pub fn translations(&self) -> Result<Vec<Translation>> {
        let mut st=self.connection.prepare("SELECT t.id,t.name,COUNT(v.verse) FROM translations t LEFT JOIN verses v ON v.translation_id=t.id GROUP BY t.id,t.name ORDER BY t.name,t.id")?;
        Ok(st
            .query_map([], |r| {
                Ok(Translation {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    verse_count: r.get(2)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    /// The complete source is validated before the old translation can be replaced.
    pub fn import_file(&self, path: &Path) -> Result<Translation> {
        let metadata = fs::metadata(path)?;
        if !metadata.is_file() || metadata.len() > MAX_FILE {
            return Err(BibleError::Invalid(
                "source must be a regular file of at most 64 MiB".into(),
            ));
        }
        let mut bytes = vec![];
        fs::File::open(path)?
            .take(MAX_FILE + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(BibleError::Invalid("source grew beyond 64 MiB".into()));
        }
        let source = import::parse(&bytes)?;
        self.install(source, true)
    }
    fn install(&self, source: Source, replace: bool) -> Result<Translation> {
        let summary = Translation {
            id: source.id.clone(),
            name: source.name.clone(),
            verse_count: source.verses.len(),
        };
        let tx = self.connection.unchecked_transaction()?;
        if !replace
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM translations WHERE id=?1)",
                [&source.id],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(BibleError::Invalid(
                "this translation is already installed".into(),
            ));
        }
        tx.execute(
            "DELETE FROM verse_search WHERE translation_id=?1",
            [&source.id],
        )?;
        tx.execute("DELETE FROM translations WHERE id=?1", [&source.id])?;
        tx.execute(
            "INSERT INTO translations(id,name)VALUES(?1,?2)",
            params![source.id, source.name],
        )?;
        {
            let mut verses=tx.prepare("INSERT INTO verses(translation_id,book,chapter,verse,text,position)VALUES(?1,?2,?3,?4,?5,?6)")?;
            let mut fts=tx.prepare("INSERT INTO verse_search(translation_id,book,chapter,verse,text)VALUES(?1,?2,?3,?4,?5)")?;
            for (position, v) in source.verses.iter().enumerate() {
                verses.execute(params![
                    source.id, v.book, v.chapter, v.verse, v.text, position
                ])?;
                fts.execute(params![
                    source.id,
                    v.book,
                    v.chapter,
                    v.verse,
                    search_text(&v.text)
                ])?;
            }
        }
        {
            let mut st =
                tx.prepare("INSERT INTO book_aliases(translation_id,alias,book)VALUES(?1,?2,?3)")?;
            for (alias, book) in source.aliases {
                st.execute(params![source.id, alias, book])?;
            }
        }
        tx.commit()?;
        Ok(summary)
    }
    /// Preserve the order of books as published, including non-contiguous
    /// verse numbers. Nothing is inferred from a hard-coded versification.
    pub fn index(&self, id: &str) -> Result<Vec<Book>> {
        self.ensure_translation(id)?;
        let mut codes = std::collections::HashMap::new();
        let mut aliases = self.connection.prepare(
            "SELECT book,alias FROM book_aliases WHERE translation_id=?1 AND length(alias)=3",
        )?;
        let mut alias_rows = aliases.query([id])?;
        while let Some(row) = alias_rows.next()? {
            if let Some(code) = standard_code(&row.get::<_, String>(1)?) {
                codes.insert(row.get::<_, String>(0)?, code);
            }
        }
        let mut query = self.connection.prepare(
            "SELECT book,chapter,verse FROM verses WHERE translation_id=?1 ORDER BY position",
        )?;
        let mut rows = query.query([id])?;
        let mut books: Vec<Book> = vec![];
        while let Some(row) = rows.next()? {
            let name = row
                .get_ref(0)?
                .as_str()
                .map_err(|_| BibleError::Invalid("invalid book name".into()))?;
            let chapter = row.get(1)?;
            let verse = row.get(2)?;
            if books.last().is_none_or(|b| b.name != name) {
                books.push(Book {
                    name: name.into(),
                    code: codes.get(name).copied(),
                    chapters: Vec::new(),
                });
            }
            let book = books.last_mut().unwrap();
            if book.chapters.last().is_none_or(|c| c.number != chapter) {
                book.chapters.push(Chapter {
                    number: chapter,
                    verses: Vec::new(),
                });
            }
            book.chapters.last_mut().unwrap().verses.push(verse);
        }
        Ok(books)
    }
    /// Read the operator's chapter pane in publication order. Sparse editions
    /// may contain verse numbers outside the normal 1001-verse lookup window.
    pub fn chapter(&self, id: &str, book: &str, chapter: u32) -> Result<Vec<Verse>> {
        self.ensure_translation(id)?;
        // Sort the small chapter result. Using the bare position here makes
        // SQLite prefer the edition-wide order index and scan 31k rows for
        // every click, even when only one chapter is needed.
        let mut st = self.connection.prepare_cached(
            "SELECT book,chapter,verse,text FROM verses WHERE translation_id=?1 AND
             book=(SELECT book FROM book_aliases WHERE translation_id=?1 AND alias=?2)
             AND chapter=?3 ORDER BY +position",
        )?;
        Ok(st
            .query_map(params![id, book_key(book), chapter], verse_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    /// Find a neighbour across chapter and book boundaries in the source order.
    pub fn adjacent(&self, id: &str, origin: &Verse, forward: bool) -> Result<Option<Verse>> {
        let sql = if forward {
            "SELECT book,chapter,verse,text FROM verses WHERE translation_id=?1 AND position>(SELECT position FROM verses WHERE translation_id=?1 AND book=?2 AND chapter=?3 AND verse=?4) ORDER BY position LIMIT 1"
        } else {
            "SELECT book,chapter,verse,text FROM verses WHERE translation_id=?1 AND position<(SELECT position FROM verses WHERE translation_id=?1 AND book=?2 AND chapter=?3 AND verse=?4) ORDER BY position DESC LIMIT 1"
        };
        Ok(self
            .connection
            .query_row(
                sql,
                params![id, origin.book, origin.chapter, origin.verse],
                verse_row,
            )
            .optional()?)
    }
    fn ensure_translation(&self, id: &str) -> Result<()> {
        if !self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM translations WHERE id=?1)",
            [id],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(BibleError::Invalid(format!("unknown translation: {id}")));
        }
        Ok(())
    }
    /// Literal Unicode token-prefix search. Terms are combined with AND and limited to 32.
    pub fn search(&self, translation_id: &str, query: &str, limit: usize) -> Result<Vec<Verse>> {
        self.ensure_translation(translation_id)?;
        if query.trim().is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let query = search_text(query);
        let query = query
            .split_whitespace()
            .take(32)
            .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        let mut st=self.connection.prepare("SELECT v.book,v.chapter,v.verse,v.text FROM verse_search f JOIN verses v ON v.translation_id=f.translation_id AND v.book=f.book AND v.chapter=f.chapter AND v.verse=f.verse WHERE verse_search MATCH ?1 AND f.translation_id=?2 ORDER BY rank,v.position LIMIT ?3")?;
        Ok(st
            .query_map(params![query, translation_id, limit.min(1000)], verse_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    /// References extended with a neighbour may cross chapter or book
    /// boundaries. Resolve both ends before reading in canonical source order.
    pub fn span(
        &self,
        id: &str,
        first: (&str, u32, u32),
        last: (&str, u32, u32),
    ) -> Result<Vec<Verse>> {
        self.ensure_translation(id)?;
        let resolve = |(book, ch, v): (&str, u32, u32)| -> Result<Option<i64>> {
            let alias = book_key(book);
            Ok(self.connection.query_row(
              "SELECT position FROM verses WHERE translation_id=?1 AND book=(SELECT book FROM book_aliases WHERE translation_id=?1 AND alias=?2) AND chapter=?3 AND verse=?4",
              params![id,alias,ch,v],|row|row.get(0)).optional()?)
        };
        let (Some(begin), Some(end)) = (resolve(first)?, resolve(last)?) else {
            return Ok(Vec::new());
        };
        if end < begin || end - begin > 1000 {
            return Err(BibleError::Invalid(
                "Passage must be ordered and contain at most 1001 verses".into(),
            ));
        }
        let mut query=self.connection.prepare("SELECT book,chapter,verse,text FROM verses WHERE translation_id=?1 AND position BETWEEN ?2 AND ?3 ORDER BY position")?;
        Ok(query
            .query_map(params![id, begin, end], verse_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    /// Inclusive numeric verse range in a single chapter; book matching is Unicode case-insensitive.
    pub fn passage(
        &self,
        translation_id: &str,
        book: &str,
        chapter: u32,
        start: u32,
        end: u32,
    ) -> Result<Vec<Verse>> {
        self.ensure_translation(translation_id)?;
        if chapter == 0 || start == 0 || end < start || end - start > 1000 {
            return Err(BibleError::Invalid(
                "passage needs chapter >= 1 and an ordered range of at most 1001 verses".into(),
            ));
        }
        let alias = book_key(book);
        let resolved: Option<String> = self
            .connection
            .query_row(
                "SELECT book FROM book_aliases WHERE translation_id=?1 AND alias=?2",
                params![translation_id, alias],
                |r| r.get(0),
            )
            .optional()?;
        let Some(resolved) = resolved else {
            return Ok(vec![]);
        };
        let mut st=self.connection.prepare("SELECT book,chapter,verse,text FROM verses WHERE translation_id=?1 AND book=?2 AND chapter=?3 AND verse BETWEEN ?4 AND ?5 ORDER BY verse")?;
        Ok(st
            .query_map(
                params![translation_id, resolved, chapter, start, end],
                verse_row,
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }
    /// Resolve a source-specific title to its shared book code before
    /// comparing different editions or changing the active translation.
    pub fn book_code(&self, id: &str, book: &str) -> Result<Option<String>> {
        let mut st = self.connection.prepare(
            "SELECT alias FROM book_aliases WHERE translation_id=?1 AND book=?2 AND length(alias)=3"
        )?;
        let mut rows = st.query(params![id, book])?;
        while let Some(row) = rows.next()? {
            if let Some(key) = standard_code(&row.get::<_, String>(0)?) {
                return Ok(Some(key.into()));
            }
        }
        Ok(None)
    }
}
fn standard_code(key: &str) -> Option<&'static str> {
    synodal::BOOKS
        .lines()
        .filter_map(|row| row.split_once('|').map(|(code, _)| code))
        .find(|code| code.eq_ignore_ascii_case(key))
}
fn search_text(text: &str) -> String {
    // Uzbek publications use several apostrophes. Index them as the same
    // word boundary, without changing the text projected onto the screen.
    text.replace(['ʻ', 'ʼ', '‘', '’'], "'")
}
fn book_key(book: &str) -> String {
    search_text(book.trim().trim_end_matches('.')).to_lowercase()
}
fn verse_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Verse> {
    Ok(Verse {
        book: r.get(0)?,
        chapter: r.get(1)?,
        verse: r.get(2)?,
        text: r.get(3)?,
    })
}
