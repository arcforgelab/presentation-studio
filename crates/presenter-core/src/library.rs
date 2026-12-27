//! Ordered playlist section markers and local media collection trees.
use crate::{Color, MediaKind, Playlist, Workspace};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// A library is an exclusive home for a presentation. Unassigned documents
/// belong to Default, including those from pre-library workspaces. Playlists
/// reference documents independently, regardless of their home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub presentation_ids: Vec<String>,
}
impl Workspace {
    pub fn library_of(&self, document: &str) -> Option<&str> {
        self.libraries
            .iter()
            .find(|l| l.presentation_ids.iter().any(|id| id == document))
            .map(|l| l.id.as_str())
    }
    pub fn move_document(&mut self, document: &str, library: Option<&str>) -> Result<(), String> {
        if !self.presentations.iter().any(|p| p.id == document)
            || library.is_some_and(|key| !self.libraries.iter().any(|l| l.id == key))
        {
            return Err("Unknown presentation or library".into());
        }
        for entry in &mut self.libraries {
            entry.presentation_ids.retain(|id| id != document);
            if library == Some(entry.id.as_str()) {
                entry.presentation_ids.push(document.to_owned());
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistSection {
    pub id: String,
    pub name: String,
    pub color: Color,
    /// Header precedes this presentation occurrence; len means a trailing header.
    pub before_index: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaCollectionKind {
    #[default]
    Media,
    Audio,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaCollection {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder: bool,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub asset_ids: Vec<String>,
    #[serde(default)]
    pub kind: MediaCollectionKind,
}
impl Playlist {
    pub fn insert_presentation(&mut self, index: usize, id: String) {
        let index = index.min(self.presentation_ids.len());
        for section in &mut self.sections {
            if section.before_index > index {
                section.before_index += 1;
            }
        }
        self.presentation_ids.insert(index, id);
    }
    pub fn remove_presentation(&mut self, index: usize) -> Option<String> {
        if index >= self.presentation_ids.len() {
            return None;
        }
        for section in &mut self.sections {
            if section.before_index > index {
                section.before_index -= 1;
            }
        }
        Some(self.presentation_ids.remove(index))
    }
    pub fn retain_presentations(&mut self, mut keep: impl FnMut(&String) -> bool) {
        let retained: Vec<_> = self.presentation_ids.iter().map(&mut keep).collect();
        for section in &mut self.sections {
            section.before_index = retained
                .iter()
                .take(section.before_index)
                .filter(|keep| **keep)
                .count();
        }
        let mut index = 0;
        self.presentation_ids.retain(|_| {
            let keep = retained[index];
            index += 1;
            keep
        });
    }
}
pub(crate) fn validate_library(workspace: &Workspace) -> Result<(), String> {
    if workspace.playlists.len() > 4096
        || workspace.media_collections.len() > 4096
        || workspace.media.len() > 65536
    {
        return Err("Library size limit".into());
    }
    let valid_name = |value: &str| value.len() <= 1024;
    let valid_id = |value: &str| !value.is_empty() && value.len() <= 256;
    let mut library_ids = HashSet::new();
    let mut library_names = HashSet::from(["default".to_owned()]);
    let mut assigned = HashSet::new();
    let docs: HashSet<_> = workspace.presentations.iter().map(|p| &p.id).collect();
    if workspace.libraries.len() > 4096 {
        return Err("Too many libraries".into());
    }
    for library in &workspace.libraries {
        if !valid_id(&library.id)
            || !library_ids.insert(&library.id)
            || library.name.trim().is_empty()
            || !valid_name(&library.name)
            || !library_names.insert(library.name.trim().to_lowercase())
            || library
                .presentation_ids
                .iter()
                .any(|id| !docs.contains(id) || !assigned.insert(id))
        {
            return Err("Invalid or duplicate library, name or document assignment".into());
        }
    }
    let mut playlist_ids = HashSet::new();
    for playlist in &workspace.playlists {
        if !valid_id(&playlist.id)
            || !playlist_ids.insert(&playlist.id)
            || !valid_name(&playlist.name)
            || playlist.sections.len() > 4096
        {
            return Err("Invalid playlist identity, name or section count".into());
        }
        let mut ids = HashSet::new();
        for section in &playlist.sections {
            if !valid_id(&section.id)
                || !ids.insert(&section.id)
                || !valid_name(&section.name)
                || section.before_index > playlist.presentation_ids.len()
            {
                return Err("Invalid playlist section".into());
            }
        }
    }
    let mut assets = HashMap::new();
    for asset in &workspace.media {
        if !valid_id(&asset.id) || assets.insert(asset.id.as_str(), asset).is_some() {
            return Err("Invalid or duplicate media identifier".into());
        }
    }
    let mut collections = HashMap::new();
    for collection in &workspace.media_collections {
        if !valid_id(&collection.id)
            || !valid_name(&collection.name)
            || collections
                .insert(collection.id.as_str(), collection)
                .is_some()
            || collection.asset_ids.len() > 65536
        {
            return Err("Invalid media collection identity, name or size".into());
        }
        let mut ids = HashSet::new();
        for id in &collection.asset_ids {
            let asset = assets
                .get(id.as_str())
                .ok_or("Collection references missing media")?;
            if !ids.insert(id)
                || (collection.kind == MediaCollectionKind::Audio && asset.kind != MediaKind::Audio)
            {
                return Err("Duplicate or non-audio cue in an audio collection".into());
            }
        }
    }
    for collection in &workspace.media_collections {
        let mut next = collection.parent_id.as_deref();
        let mut seen = HashSet::from([collection.id.as_str()]);
        while let Some(id) = next {
            if !seen.insert(id) || seen.len() > 64 {
                return Err("Media collection cycle or depth limit".into());
            }
            let parent = collections
                .get(id)
                .ok_or("Media collection parent is missing")?;
            if parent.kind != collection.kind {
                return Err("Media collection parent has another kind".into());
            }
            next = parent.parent_id.as_deref();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MediaAsset, new_id};
    #[test]
    fn library_moves_do_not_change_playlists_or_document_categories() {
        let mut work = Workspace::demo();
        let playlists = work.playlists.clone();
        let p = work.presentations[0].clone();
        work.libraries.push(Library {
            id: "a".into(),
            name: "Молодёжь".into(),
            presentation_ids: vec![],
        });
        work.move_document(&p.id, Some("a")).unwrap();
        assert_eq!(work.library_of(&p.id), Some("a"));
        assert!(work.move_document(&p.id, Some("missing")).is_err());
        work.validate().unwrap();
        let copy: Workspace = serde_json::from_slice(&serde_json::to_vec(&work).unwrap()).unwrap();
        assert_eq!(copy.library_of(&p.id), Some("a"));
        assert_eq!(copy.presentations[0], p);
        assert_eq!(copy.playlists, playlists);
        work.libraries[0].presentation_ids.push(p.id.clone());
        assert!(work.validate().is_err());
        work.move_document(&p.id, None).unwrap();
        assert_eq!(work.library_of(&p.id), None);
        work.validate().unwrap();
    }

    #[test]
    fn section_boundaries_follow_occurrences_through_insert_remove_and_global_delete() {
        let mut playlist = Playlist {
            id: "p".into(),
            name: "Playlist".into(),
            presentation_ids: vec!["a".into(), "b".into(), "a".into(), "c".into()],
            sections: vec![PlaylistSection {
                id: "s".into(),
                name: "Music".into(),
                color: [0, 100, 150, 255],
                before_index: 2,
            }],
        };
        playlist.insert_presentation(1, "x".into());
        assert_eq!(playlist.sections[0].before_index, 3);
        playlist.remove_presentation(1);
        assert_eq!(playlist.sections[0].before_index, 2);
        playlist.retain_presentations(|id| id != "a");
        assert_eq!(playlist.presentation_ids, vec!["b", "c"]);
        assert_eq!(playlist.sections[0].before_index, 1);
    }
    #[test]
    fn collection_links_and_types_are_validated_and_legacy_workspaces_keep_defaults() {
        let mut workspace = Workspace::demo();
        let asset = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: "Music".into(),
            path: "music.wav".into(),
            kind: MediaKind::Audio,
            looping: false,
            muted: false,
        };
        workspace.media.push(asset.clone());
        workspace.media_collections.push(MediaCollection {
            folder: false,
            id: "audio".into(),
            name: "Playlist".into(),
            parent_id: None,
            asset_ids: vec![asset.id],
            kind: MediaCollectionKind::Audio,
        });
        workspace.validate().unwrap();
        let mut value = serde_json::to_value(&workspace).unwrap();
        value.as_object_mut().unwrap().remove("media_collections");
        for playlist in value["playlists"].as_array_mut().unwrap() {
            playlist.as_object_mut().unwrap().remove("sections");
        }
        let old: Workspace = serde_json::from_value(value).unwrap();
        old.validate().unwrap();
        assert!(old.media_collections.is_empty());
        assert!(old.playlists[0].sections.is_empty());
        workspace.media_collections[0].parent_id = Some("audio".into());
        assert!(workspace.validate().is_err());
        workspace.media_collections[0].parent_id = Some("missing".into());
        assert!(workspace.validate().is_err());
        workspace.media_collections[0].parent_id = None;
        workspace.media[0].kind = MediaKind::Video;
        assert!(workspace.validate().is_err());
    }
}
