//! Offline Bible translations supplied by the user. No licensed translations are bundled.
mod import;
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
        self.install(source)
    }
    fn install(&self, source: Source) -> Result<Translation> {
        let summary = Translation {
            id: source.id.clone(),
            name: source.name.clone(),
            verse_count: source.verses.len(),
        };
        let tx = self.connection.unchecked_transaction()?;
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
                fts.execute(params![source.id, v.book, v.chapter, v.verse, v.text])?;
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
        let alias = book.trim().to_lowercase();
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
}
fn verse_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Verse> {
    Ok(Verse {
        book: r.get(0)?,
        chapter: r.get(1)?,
        verse: r.get(2)?,
        text: r.get(3)?,
    })
}
