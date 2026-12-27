//! Named local workspaces. The original singleton remains the active library,
//! so older installs and their recovery files can still open the active data.
use super::*;
use rusqlite::params;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalWorkspace {
    pub id: String,
    pub name: String,
    pub active: bool,
}

fn invalid(message: &str) -> StoreError {
    StoreError::Invalid(message.into())
}
fn read(data: String) -> Result<Workspace> {
    let workspace: Workspace = serde_json::from_str(&data)?;
    workspace.validate().map_err(StoreError::Invalid)?;
    Ok(workspace)
}
impl Store {
    pub fn workspaces(&self) -> Result<Vec<LocalWorkspace>> {
        let mut statement = self
            .connection
            .prepare("SELECT id,document FROM workspace_slots WHERE archived=0 ORDER BY rowid")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut slots = vec![];
        if let Some(data) = self.observed_document.borrow().clone() {
            slots.push(LocalWorkspace {
                id: "active".into(),
                name: read(data)?.name,
                active: true,
            });
        }
        for row in rows {
            let (id, data) = row?;
            slots.push(LocalWorkspace {
                id,
                name: read(data)?.name,
                active: false,
            });
        }
        Ok(slots)
    }
    pub fn load_slot(&self, id: &str) -> Result<Workspace> {
        if id == "active" {
            return read(
                self.observed_document
                    .borrow()
                    .clone()
                    .ok_or_else(|| invalid("No saved workspace"))?,
            );
        }
        read(self.connection.query_row(
            "SELECT document FROM workspace_slots WHERE id=?1 AND archived=0",
            [id],
            |r| r.get(0),
        )?)
    }
    fn ensure_name(&self, name: &str, except: Option<&str>) -> Result<()> {
        if name.trim().is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
            return Err(invalid("Choose a non-empty workspace name"));
        }
        if self.workspaces()?.iter().any(|w| {
            Some(w.id.as_str()) != except && w.name.to_lowercase() == name.trim().to_lowercase()
        }) {
            return Err(invalid("A workspace with this name already exists"));
        }
        Ok(())
    }
    pub fn add_slot(&self, ws: &Workspace) -> Result<String> {
        ws.validate().map_err(StoreError::Invalid)?;
        self.ensure_name(&ws.name, None)?;
        let id = presenter_core::new_id();
        self.connection.execute(
            "INSERT INTO workspace_slots(id,document) VALUES(?1,?2)",
            params![id, serde_json::to_string_pretty(ws)?],
        )?;
        Ok(id)
    }
    pub fn rename_slot(&self, id: &str, name: &str) -> Result<Workspace> {
        self.ensure_name(name, Some(id))?;
        let mut doc = self.load_slot(id)?;
        doc.name = name.trim().into();
        if id == "active" {
            self.save_workspace(&doc)?;
        } else {
            let changed = self.connection.execute(
                "UPDATE workspace_slots SET document=?1 WHERE id=?2 AND archived=0",
                params![serde_json::to_string_pretty(&doc)?, id],
            )?;
            if changed == 0 {
                return Err(invalid("Workspace no longer exists"));
            }
        }
        Ok(doc)
    }
    /// Archive is reversible. Original native data, media and all other
    /// workspaces are never removed by this command.
    pub fn archive_slot(&self, id: &str, archive: bool) -> Result<()> {
        if id == "active" {
            return Err(invalid(
                "Switch away from this workspace before archiving it",
            ));
        }
        let changed = self.connection.execute(
            "UPDATE workspace_slots SET archived=?1 WHERE id=?2",
            params![archive, id],
        )?;
        if changed == 0 {
            return Err(invalid("No matching workspace"));
        }
        Ok(())
    }
    pub fn archived_slots(&self) -> Result<Vec<LocalWorkspace>> {
        let mut statement = self
            .connection
            .prepare("SELECT id,document FROM workspace_slots WHERE archived=1")?;
        let mut result = vec![];
        for item in
            statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        {
            let (id, data) = item?;
            result.push(LocalWorkspace {
                id,
                name: read(data)?.name,
                active: false,
            });
        }
        Ok(result)
    }
    /// Swap the snapshots and the FTS index in one SQLite transaction.
    pub fn switch_slot(&self, id: &str) -> Result<Workspace> {
        if id == "active" {
            return self.load_slot(id);
        }
        let tx = self.connection.unchecked_transaction()?;
        let data: String = tx.query_row(
            "SELECT document FROM workspace_slots WHERE id=?1 AND archived=0",
            [id],
            |r| r.get(0),
        )?;
        let ws = read(data.clone())?;
        let previous = self
            .observed_document
            .borrow()
            .clone()
            .ok_or_else(|| invalid("Save the active workspace first"))?;
        self.write_workspace(&tx, &ws, &data)?;
        tx.execute("DELETE FROM workspace_slots WHERE id=?1", [id])?;
        tx.execute(
            "INSERT INTO workspace_slots(id,document) VALUES(?1,?2)",
            params![presenter_core::new_id(), previous],
        )?;
        tx.commit()?;
        self.recovery_copy(data);
        Ok(ws)
    }
    pub fn inactive_documents(&self) -> Result<Vec<Workspace>> {
        let mut statement = self
            .connection
            .prepare("SELECT document FROM workspace_slots")?;
        statement
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|r| read(r?))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_keeps_inactive_documents_archives_and_search_consistent() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let ws = Workspace::demo();
        store.save_workspace(&ws).unwrap();
        let mut other = Workspace {
            name: "Conference".into(),
            ..Default::default()
        };
        let id = store.add_slot(&other).unwrap();
        assert!(store.add_slot(&other).is_err());
        assert!(store.archive_slot("active", true).is_err());
        store.archive_slot(&id, true).unwrap();
        assert!(store.switch_slot(&id).is_err());
        assert_eq!(store.archived_slots().unwrap().len(), 1);
        store.archive_slot(&id, false).unwrap();
        other.name = "Session two".into();
        store.rename_slot(&id, &other.name).unwrap();
        let next = store.switch_slot(&id).unwrap();
        assert_eq!(next.name, "Session two");
        assert_eq!(store.load_workspace().unwrap().unwrap().name, next.name);
        let old = &store.workspaces().unwrap()[1];
        assert_eq!(old.name, ws.name);
        assert_eq!(
            store.switch_slot(&old.id).unwrap().presentations,
            ws.presentations
        );
        assert_eq!(store.inactive_documents().unwrap().len(), 1);
    }
    #[test]
    fn stale_switch_does_not_lose_either_library() {
        let root = tempfile::tempdir().unwrap();
        let a = Store::open(root.path()).unwrap();
        let mut ws = Workspace::demo();
        a.save_workspace(&ws).unwrap();
        let b = Store::open(root.path()).unwrap();
        let id = a.add_slot(&Workspace::default()).unwrap();
        ws.name = "Updated by user".into();
        a.save_workspace(&ws).unwrap();
        assert!(b.switch_slot(&id).is_err());
        assert!(a.load_slot(&id).is_ok());
        assert_eq!(a.load_slot("active").unwrap().name, ws.name);
    }
}
