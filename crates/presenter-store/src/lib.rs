//! Offline, transactional workspace persistence and an FTS5 presentation index.
//! SQLite is authoritative. An atomically replaced JSON snapshot supports manual recovery.
mod bundle;
use presenter_core::{Presentation, Workspace};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
pub type Result<T> = std::result::Result<T, StoreError>;
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Archive(#[from] zip::result::ZipError),
    #[error("Invalid workspace: {0}")]
    Invalid(String),
}
pub struct Store {
    connection: Connection,
    directory: PathBuf,
}
impl Store {
    pub fn open(directory: &Path) -> Result<Self> {
        fs::create_dir_all(directory)?;
        let connection = Connection::open(directory.join("library.sqlite3"))?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS workspace (singleton INTEGER PRIMARY KEY CHECK(singleton=1),document TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS presentations (id TEXT PRIMARY KEY NOT NULL,name TEXT NOT NULL,document TEXT NOT NULL);
            CREATE VIRTUAL TABLE IF NOT EXISTS presentation_search USING fts5(id UNINDEXED,name,content,tokenize='unicode61 remove_diacritics 2');
            CREATE TABLE IF NOT EXISTS native_sources (id TEXT PRIMARY KEY NOT NULL,document BLOB NOT NULL);")?;
        Ok(Self {
            connection,
            directory: directory.to_path_buf(),
        })
    }
    pub fn directory(&self) -> &Path {
        &self.directory
    }
    pub fn load_workspace(&self) -> Result<Option<Workspace>> {
        let data: Option<String> = self
            .connection
            .query_row(
                "SELECT document FROM workspace WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(data) = data {
            let ws: Workspace = serde_json::from_str(&data)?;
            ws.validate().map_err(StoreError::Invalid)?;
            return Ok(Some(ws));
        }
        let snapshot = self.directory.join("workspace.json");
        if !snapshot.exists() {
            return Ok(None);
        }
        let mut data = String::new();
        fs::File::open(snapshot)?
            .take(128 * 1024 * 1024 + 1)
            .read_to_string(&mut data)?;
        if data.len() > 128 * 1024 * 1024 {
            return Err(StoreError::Invalid(
                "workspace snapshot exceeds 128 MiB".into(),
            ));
        }
        let ws: Workspace = serde_json::from_str(&data)?;
        ws.validate().map_err(StoreError::Invalid)?;
        self.save_workspace(&ws)?;
        Ok(Some(ws))
    }
    pub fn save_workspace(&self, workspace: &Workspace) -> Result<()> {
        workspace.validate().map_err(StoreError::Invalid)?;
        let data = serde_json::to_string_pretty(workspace)?;
        let tx = self.connection.unchecked_transaction()?;
        tx.execute("INSERT INTO workspace(singleton,document) VALUES(1,?1) ON CONFLICT(singleton) DO UPDATE SET document=excluded.document",[&data])?;
        tx.execute("DELETE FROM presentations", [])?;
        tx.execute("DELETE FROM presentation_search", [])?;
        for p in &workspace.presentations {
            let text = p
                .slides
                .iter()
                .map(|s| format!("{}\n{}\n{}\n{}", s.name, s.group, s.plain_text(), s.notes))
                .collect::<Vec<_>>()
                .join("\n");
            tx.execute(
                "INSERT INTO presentations(id,name,document) VALUES(?1,?2,?3)",
                params![p.id, p.name, serde_json::to_string(p)?],
            )?;
            tx.execute(
                "INSERT INTO presentation_search(id,name,content) VALUES(?1,?2,?3)",
                params![p.id, p.name, text],
            )?;
        }
        tx.commit()?;
        atomic_write(&self.directory.join("workspace.json"), data.as_bytes())?;
        Ok(())
    }
    pub fn save_presentation(&self, presentation: &Presentation) -> Result<()> {
        let mut ws = self.load_workspace()?.unwrap_or_default();
        if let Some(p) = ws
            .presentations
            .iter_mut()
            .find(|p| p.id == presentation.id)
        {
            *p = presentation.clone();
        } else {
            ws.presentations.push(presentation.clone());
        }
        self.save_workspace(&ws)
    }
    /// Literal token-prefix search; user text is never interpreted as an FTS query language.
    pub fn search(&self, query: &str) -> Result<Vec<Presentation>> {
        if query.trim().is_empty() {
            let mut st = self
                .connection
                .prepare("SELECT document FROM presentations ORDER BY name LIMIT 100")?;
            return st
                .query_map([], |row| row.get::<_, String>(0))?
                .map(|s| Ok(serde_json::from_str(&s?)?))
                .collect();
        }
        let q = query
            .split_whitespace()
            .take(32)
            .map(|s| format!("\"{}\"*", s.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        let mut st=self.connection.prepare("SELECT p.document FROM presentation_search f JOIN presentations p ON p.id=f.id WHERE presentation_search MATCH ?1 ORDER BY rank LIMIT 100")?;
        st.query_map([q], |row| row.get::<_, String>(0))?
            .map(|s| Ok(serde_json::from_str(&s?)?))
            .collect()
    }
    /// Native sources are separate from editable JSON so unknown protobuf fields survive restarts.
    pub fn save_native(&self, id: &str, bytes: &[u8]) -> Result<()> {
        if bytes.len() > 128 * 1024 * 1024 {
            return Err(StoreError::Invalid("native source exceeds 128 MiB".into()));
        }
        self.connection.execute("INSERT INTO native_sources(id,document) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET document=excluded.document",params![id,bytes])?;
        Ok(())
    }
    pub fn load_native(&self, id: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .connection
            .query_row(
                "SELECT document FROM native_sources WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }
    /// Copies assets into application-owned storage using an opaque name and atomic replacement.
    pub fn import_asset(&self, source: &Path) -> Result<PathBuf> {
        let directory = self.directory.join("media");
        fs::create_dir_all(&directory)?;
        let extension = source
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() <= 12 && s.chars().all(|c| c.is_ascii_alphanumeric()))
            .map(|s| format!(".{s}"))
            .unwrap_or_default();
        let dest = directory.join(format!("{}{extension}", uuid::Uuid::new_v4()));
        let mut source = fs::File::open(source)?;
        let mut temp = tempfile::NamedTempFile::new_in(&directory)?;
        std::io::copy(&mut source, &mut temp)?;
        temp.as_file().sync_all()?;
        temp.persist(&dest).map_err(|e| e.error)?;
        sync_directory(&directory)?;
        Ok(dest)
    }
}
/// Atomically replace a saved file. File data and its containing directory are synchronized.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    sync_directory(parent)?;
    Ok(())
}
fn sync_directory(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(path)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_reopen_and_cyrillic_prefix_search() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::demo();
        {
            let store = Store::open(dir.path()).unwrap();
            store.save_workspace(&ws).unwrap();
            assert_eq!(
                store.search("Верност").unwrap()[0].name,
                "Great Is Your Faithfulness"
            );
            assert!(store.search("\" OR *").unwrap().is_empty());
            store
                .save_native(&ws.presentations[0].id, &[0, 1, 255])
                .unwrap();
        }
        let store = Store::open(dir.path()).unwrap();
        let restored = store.load_workspace().unwrap().unwrap();
        assert_eq!(restored.presentations, ws.presentations);
        assert_eq!(
            store.load_native(&ws.presentations[0].id).unwrap().unwrap(),
            [0, 1, 255]
        );
        assert!(dir.path().join("workspace.json").exists());
    }
    #[test]
    fn invalid_save_preserves_previous_document() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let original = Workspace::demo();
        store.save_workspace(&original).unwrap();
        let mut bad = original.clone();
        bad.presentations[0].slides[0].width = f32::NAN;
        assert!(store.save_workspace(&bad).is_err());
        assert_eq!(
            store.load_workspace().unwrap().unwrap().presentations,
            original.presentations
        );
    }
    #[test]
    fn imports_asset_into_owned_store() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.mp4");
        fs::write(&source, b"video").unwrap();
        let store = Store::open(&dir.path().join("store")).unwrap();
        let dest = store.import_asset(&source).unwrap();
        assert_eq!(fs::read(dest).unwrap(), b"video");
        assert_eq!(fs::read(source).unwrap(), b"video");
    }
    #[test]
    fn snapshot_recovers_when_database_is_absent() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::demo();
        fs::write(
            dir.path().join("workspace.json"),
            serde_json::to_vec(&ws).unwrap(),
        )
        .unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(
            store.load_workspace().unwrap().unwrap().presentations,
            ws.presentations
        );
        assert!(!store.search("Добро").unwrap().is_empty());
    }
}
