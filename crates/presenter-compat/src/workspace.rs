//! Bounded import of the Documents/ProPresenter directory, including extensionless files.
use crate::{CompatError, ImportReport, ProPlaylistDocument, Result, archive};
use presenter_core::{
    MediaAsset, MediaCollection, MediaCollectionKind, MediaKind, ObjectContent, ObjectFill,
    Playlist, PlaylistSection, Presentation, Slide,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn collect(
    path: &Path,
    files: &mut Vec<PathBuf>,
    bytes: &mut u64,
    entries: &mut usize,
    depth: usize,
) -> Result<()> {
    *entries += 1;
    if depth > 32 || *entries > 4096 {
        return Err(CompatError::UnsafeArchive(
            "workspace directory limit".into(),
        ));
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(CompatError::UnsafeArchive(
            "workspace contains a symbolic link".into(),
        ));
    }
    if meta.is_dir() {
        let mut children = fs::read_dir(path)?
            .take(4097)
            .map(|e| e.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        children.sort();
        for child in children {
            collect(&child, files, bytes, entries, depth + 1)?;
        }
    } else if meta.is_file() {
        *bytes = bytes
            .checked_add(meta.len())
            .ok_or_else(|| CompatError::UnsafeArchive("workspace size overflow".into()))?;
        if meta.len() > crate::MAX_DOCUMENT as u64 || *bytes > 512 * 1024 * 1024 {
            return Err(CompatError::UnsafeArchive(
                "workspace exceeds 128 MiB per file / 512 MiB total".into(),
            ));
        }
        files.push(path.to_path_buf());
    } else {
        return Err(CompatError::UnsafeArchive(
            "workspace contains a special file".into(),
        ));
    }
    Ok(())
}
fn read_bounded(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    fs::File::open(path)?
        .take(crate::MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > crate::MAX_DOCUMENT {
        return Err(CompatError::UnsafeArchive(
            "workspace file grew beyond its preflight bound".into(),
        ));
    }
    Ok(bytes)
}
fn basename(path: &str) -> String {
    path.replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}
pub(crate) fn native_assets(node: &crate::NativePlaylistNode, assets: &mut Vec<MediaAsset>) {
    for item in &node.items {
        for asset in &item.media {
            let mut asset = asset.clone();
            if !item.name.is_empty() {
                asset.name = item.name.clone();
            }
            assets.push(asset);
        }
    }
    for child in &node.children {
        native_assets(child, assets);
    }
}
pub(crate) fn project(
    node: &crate::NativePlaylistNode,
    prefix: &str,
    r: &mut ImportReport,
    asset_paths: &HashMap<String, String>,
) -> Result<()> {
    let name = if prefix.is_empty() {
        node.name.clone()
    } else if node.name.is_empty() {
        prefix.into()
    } else {
        format!("{prefix} / {}", node.name)
    };
    if !node.items.is_empty() || (node.children.is_empty() && node.kind != 4) {
        let mut playlist = Playlist {
            id: node.id.clone(),
            name: if name.is_empty() {
                "Playlist".into()
            } else {
                name.clone()
            },
            presentation_ids: vec![],
            sections: vec![],
        };
        for item in &node.items {
            if item.hidden {
                r.warnings.push(format!("Playlist '{}': hidden item '{}' remains in its original native tree; application projection omits it.",playlist.name,item.name));
                continue;
            }
            if item.header {
                playlist.sections.push(PlaylistSection {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    color: item.header_color.unwrap_or([82, 111, 131, 255]),
                    before_index: playlist.presentation_ids.len(),
                });
                continue;
            }
            if let Some(reference) = &item.presentation_path {
                let key = basename(reference);
                let matches = r
                    .presentations
                    .iter()
                    .filter(|p| p.source_path.as_ref().is_some_and(|s| basename(s) == key))
                    .map(|p| p.id.clone())
                    .collect::<Vec<_>>();
                if matches.len() == 1 {
                    playlist.presentation_ids.push(matches[0].clone());
                } else {
                    r.warnings.push(format!(
                        "Playlist '{}': presentation '{}' could not be resolved unambiguously.",
                        playlist.name, item.name
                    ));
                }
                if item
                    .arrangement
                    .as_ref()
                    .is_some_and(|s| s != "00000000-0000-0000-0000-000000000000")
                {
                    r.warnings.push(format!("Playlist '{}': per-item arrangement remains in native tree; the flat projection uses the presentation's current arrangement.",playlist.name));
                }
            } else if let Some(asset) = item.media.last() {
                let mut asset = asset.clone();
                if let Some(path) = archive::resolve_asset(&asset.path, asset_paths) {
                    asset.path = path;
                } else {
                    r.warnings.push(format!(
                        "Playlist '{}': unresolved media '{}' remains unavailable.",
                        playlist.name, item.name
                    ));
                    continue;
                }
                if item.media.len() > 1 {
                    r.warnings.push(format!("Playlist '{}': item '{}' has multiple media actions; flat projection uses the final recognized one.",playlist.name,item.name));
                }
                let mut slide = Slide::text(&item.name, "", "");
                // A media-only native cue has no base-slide UUID. Reuse its
                // existing UUID for the application slide so a later new .pro
                // export does not invent a non-UUID identifier suffix.
                slide.id = item.id.clone();
                slide.objects.clear();
                slide.media = Some(asset);
                if let Some(previous) = r.presentations.iter().find(|p| p.id == item.id) {
                    if previous.category != "Media"
                        || previous.slides.len() != 1
                        || previous.slides[0].media != slide.media
                    {
                        return Err(CompatError::Unsupported(format!(
                            "conflicting native playlist media item identity: {}",
                            item.id
                        )));
                    }
                } else {
                    r.presentations.push(Presentation {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        category: "Media".into(),
                        slides: vec![slide],
                        arrangements: vec![],
                        selected_arrangement: None,
                        source_path: None,
                    });
                }
                playlist.presentation_ids.push(item.id.clone());
            } else {
                r.warnings.push(format!(
                    "Playlist '{}': unsupported item '{}' remains in original native tree.",
                    playlist.name, item.name
                ));
            }
        }
        r.playlists.push(playlist);
    }
    for child in &node.children {
        project(child, &name, r, asset_paths)?;
    }
    Ok(())
}

/// Native document kind selects the Media/Audio collection family. Playlist node
/// kind has another meaning (playlist/group/root) and must not be used for this.
pub(crate) fn project_collections(
    node: &crate::NativePlaylistNode,
    document_kind: u64,
    parent_id: Option<&str>,
    r: &mut ImportReport,
    asset_paths: &HashMap<String, String>,
) -> Result<()> {
    let kind = match document_kind {
        2 => MediaCollectionKind::Media,
        3 => MediaCollectionKind::Audio,
        _ => return Ok(()),
    };
    let mut collection = MediaCollection {
        id: node.id.clone(),
        name: if node.name.is_empty() {
            match kind {
                MediaCollectionKind::Media => "Media",
                MediaCollectionKind::Audio => "Audio",
            }
            .into()
        } else {
            node.name.clone()
        },
        parent_id: parent_id.map(str::to_owned),
        asset_ids: Vec::new(),
        kind,
    };
    let mut seen = HashSet::new();
    for item in &node.items {
        if item.hidden || item.header {
            continue;
        }
        for native in &item.media {
            let path = archive::resolve_asset(&native.path, asset_paths);
            let candidates: Vec<_> = r
                .media
                .iter()
                .filter(|asset| {
                    path.as_ref()
                        .map_or(asset.id == native.id, |path| &asset.path == path)
                })
                .collect();
            if candidates.len() != 1 {
                r.warnings.push(format!(
                    "Media collection '{}': asset '{}' could not be resolved unambiguously.",
                    collection.name, item.name
                ));
                continue;
            }
            let asset = candidates[0];
            if kind == MediaCollectionKind::Audio && asset.kind != MediaKind::Audio {
                r.warnings.push(format!(
                    "Audio collection '{}': non-audio cue '{}' stays in the original native tree.",
                    collection.name, item.name
                ));
                continue;
            }
            if seen.insert(asset.id.clone()) {
                collection.asset_ids.push(asset.id.clone());
            } else {
                r.warnings.push(format!("Media collection '{}': repeated asset '{}' is shown once; cue occurrences remain in the original native tree.",collection.name,item.name));
            }
        }
    }
    if let Some(existing) = r.media_collections.iter().find(|c| c.id == collection.id) {
        if existing != &collection {
            return Err(CompatError::Unsupported(format!(
                "conflicting native media collection identity: {}",
                collection.id
            )));
        }
    } else {
        r.media_collections.push(collection);
    }
    for child in &node.children {
        project_collections(child, document_kind, Some(&node.id), r, asset_paths)?;
    }
    Ok(())
}

/// Import a copied native Documents workspace without changing its files. Duplicate
/// identical native documents are coalesced. Conflicting identities fail atomically.
/// Original playlist bytes remain in `ImportReport.native_playlists`; callers must
/// persist these alongside the source-profile backup before discarding the source.
pub fn import_workspace_with_assets(root: &Path, assets_dir: &Path) -> Result<ImportReport> {
    if !root.is_dir() {
        return Err(CompatError::Unsupported(
            "workspace source must be a directory".into(),
        ));
    }
    let mut files = vec![];
    collect(root, &mut files, &mut 0, &mut 0, 0)?;
    fs::create_dir_all(assets_dir)?;
    let staging = tempfile::Builder::new()
        .prefix("native-workspace-")
        .tempdir_in(assets_dir)?;
    let mut report = ImportReport::default();
    let mut ids: HashMap<String, Vec<u8>> = HashMap::new();
    for path in &files {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if name == "Theme"
            || ext.eq_ignore_ascii_case("pro")
            || ext.eq_ignore_ascii_case("proTheme")
        {
            let imported = crate::import_path(path)?;
            for (mut doc, mut p) in imported
                .native_documents
                .into_iter()
                .zip(imported.presentations)
            {
                if let Some(previous) = ids.get(&p.id) {
                    if previous.as_slice() != doc.original_bytes() {
                        if doc.kind() == crate::NativeKind::Theme {
                            let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                            let hash = relative
                                .as_bytes()
                                .iter()
                                .fold(0xcbf29ce484222325u64, |h, b| {
                                    (h ^ *b as u64).wrapping_mul(0x100000001b3)
                                });
                            p.id = format!("{}-folder-{hash:016x}", p.id);
                            doc.presentation.id = p.id.clone();
                            report.warnings.push(format!("Theme '{}' shares a template slide UUID with another theme; its source folder identity is retained separately.",p.name));
                        } else {
                            return Err(CompatError::Unsupported(format!(
                                "conflicting native document identity: {}",
                                p.id
                            )));
                        }
                    } else {
                        report.warnings.push(format!(
                            "Identical native document '{}' was coalesced with its duplicate.",
                            p.name
                        ));
                        continue;
                    }
                }
                ids.insert(p.id.clone(), doc.original_bytes().to_vec());
                report.presentations.push(p);
                report.native_documents.push(doc);
            }
            report.warnings.extend(imported.warnings);
            report.media.extend(imported.media);
        } else if path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            == Some("Playlists")
            && ["Library", "Media", "Audio"].contains(&name)
            || ext.eq_ignore_ascii_case("proPlaylist")
        {
            let document = ProPlaylistDocument::parse(&read_bounded(path)?)?;
            report.warnings.extend(document.warnings().iter().cloned());
            report.native_playlists.push(document);
        }
    }
    let mut native_media = vec![];
    for document in &report.native_playlists {
        native_assets(document.root(), &mut native_media);
    }
    let mut paths = HashMap::new();
    let mut media_ids = HashSet::new();
    for path in &files {
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(kind) = archive::media_kind(&relative) {
            let asset =
                archive::extract_asset(staging.path(), &relative, kind, &read_bounded(path)?)?;
            paths.insert(relative.to_lowercase(), asset.path.clone());
            let matching = native_media
                .iter()
                .filter(|m| basename(&m.path) == basename(&relative))
                .collect::<Vec<_>>();
            let asset = if matching.len() == 1 {
                let mut native = matching[0].clone();
                native.path = asset.path;
                native
            } else {
                asset
            };
            if media_ids.insert(asset.id.clone()) {
                report.media.push(asset);
            } else {
                return Err(CompatError::Unsupported(
                    "conflicting media identity in native workspace".into(),
                ));
            }
        }
    }
    archive::relink(&mut report, &paths);
    let playlists = report.native_playlists.clone();
    for document in &playlists {
        project(document.root(), "", &mut report, &paths)?;
        project_collections(document.root(), document.kind, None, &mut report, &paths)?;
    }
    // Existence and bounded identities are checked here before committing staging.
    for p in &report.presentations {
        for s in &p.slides {
            for o in &s.objects {
                if let Some(ObjectFill::Image { path, .. }) = &o.fill
                    && !Path::new(path).is_file()
                {
                    report
                        .warnings
                        .push(format!("Unresolved image fill in '{}'.", p.name));
                }
                if let ObjectContent::Image { path, .. } = &o.content
                    && !Path::new(path).is_file()
                {
                    report
                        .warnings
                        .push(format!("Unresolved image in '{}'.", p.name));
                }
            }
        }
    }
    if report.presentations.is_empty() && report.playlists.is_empty() && report.media.is_empty() {
        return Err(CompatError::Unsupported(
            "directory contains no supported native workspace content".into(),
        ));
    }
    report.warnings.push("Imported native workspace: flat playlists preserve supported item order; full native playlist editing/export, smart folders, header actions, Planning Center and other cue actions remain unsupported. Original playlist bytes are provided separately for source backup.".into());
    // Library imports can also copy the same asset; retain each managed asset only
    // once by path and give duplicate path/identity errors to core validation.
    let mut unique = HashSet::new();
    report.media.retain(|m| unique.insert(m.path.clone()));
    let _ = staging.keep();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: &str, name: &str) -> crate::NativePlaylistItem {
        crate::NativePlaylistItem {
            id: id.into(),
            name: name.into(),
            presentation_path: None,
            arrangement: None,
            media: vec![],
            header: false,
            header_color: None,
            hidden: false,
        }
    }
    #[test]
    fn visible_headers_keep_colors_and_occurrence_boundaries_while_hidden_items_stay_omitted() {
        let mut presentation = presenter_core::Workspace::demo().presentations.remove(0);
        presentation.source_path = Some("song.pro".into());
        let mut header = item("header", "Music");
        header.header = true;
        header.header_color = Some([1, 2, 3, 255]);
        let mut cue = item("cue", "Song");
        cue.presentation_path = Some("song.pro".into());
        let mut hidden = item("hidden", "Hidden");
        hidden.header = true;
        hidden.hidden = true;
        let mut trailing = item("last", "End");
        trailing.header = true;
        let node = crate::NativePlaylistNode {
            id: "list".into(),
            name: "Service".into(),
            kind: 1,
            items: vec![header, cue.clone(), hidden, cue, trailing],
            children: vec![],
        };
        let mut report = ImportReport {
            presentations: vec![presentation.clone()],
            ..Default::default()
        };
        project(&node, "", &mut report, &HashMap::new()).unwrap();
        let list = &report.playlists[0];
        assert_eq!(
            list.presentation_ids,
            vec![presentation.id.clone(), presentation.id]
        );
        assert_eq!(list.sections.len(), 2);
        assert_eq!(list.sections[0].before_index, 0);
        assert_eq!(list.sections[0].color, [1, 2, 3, 255]);
        assert_eq!(list.sections[1].before_index, 2);
        assert!(!report.warnings.iter().any(|w| w.contains("header item")));
    }
    #[test]
    fn media_collection_family_comes_from_document_and_references_managed_asset_ids() {
        let asset = MediaAsset {
            id: "native-asset".into(),
            name: "Photo".into(),
            path: "old/photo.png".into(),
            kind: MediaKind::Image,
            looping: false,
            muted: false,
        };
        let mut cue = item("cue", "Photo");
        cue.media.push(asset.clone());
        let node = crate::NativePlaylistNode {
            id: "root".into(),
            name: "".into(),
            kind: 4,
            items: vec![],
            children: vec![crate::NativePlaylistNode {
                id: "folder".into(),
                name: "Sunday".into(),
                kind: 2,
                items: vec![cue],
                children: vec![],
            }],
        };
        let managed = MediaAsset {
            id: "managed-asset".into(),
            path: "managed/photo.png".into(),
            ..asset
        };
        let mut report = ImportReport {
            media: vec![managed],
            ..Default::default()
        };
        project_collections(
            &node,
            2,
            None,
            &mut report,
            &HashMap::from([("old/photo.png".into(), "managed/photo.png".into())]),
        )
        .unwrap();
        assert_eq!(report.media_collections.len(), 2);
        let folder = &report.media_collections[1];
        assert_eq!(folder.kind, MediaCollectionKind::Media);
        assert_eq!(folder.parent_id.as_deref(), Some("root"));
        assert_eq!(folder.asset_ids, vec!["managed-asset"]);
        let workspace = presenter_core::Workspace {
            media: report.media,
            media_collections: report.media_collections,
            ..Default::default()
        };
        workspace.validate().unwrap();
        let mut audio = ImportReport {
            media: workspace.media,
            ..Default::default()
        };
        project_collections(
            &node,
            3,
            None,
            &mut audio,
            &HashMap::from([("old/photo.png".into(), "managed/photo.png".into())]),
        )
        .unwrap();
        assert_eq!(audio.media_collections[1].kind, MediaCollectionKind::Audio);
        assert!(audio.media_collections[1].asset_ids.is_empty());
        assert!(audio.warnings.iter().any(|w| w.contains("non-audio")));
    }
    #[test]
    fn directory_import_keeps_playlist_order_media_and_native_sources() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("source");
        fs::create_dir_all(root.join("Themes/A")).unwrap();
        fs::create_dir_all(root.join("Playlists")).unwrap();
        fs::create_dir_all(root.join("Media/Assets")).unwrap();
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let theme = crate::export_theme(&p).unwrap();
        fs::write(root.join("Themes/A/Theme"), &theme).unwrap();
        fs::create_dir_all(root.join("Themes/B")).unwrap();
        fs::write(root.join("Themes/B/Theme"), &theme).unwrap();
        let media = MediaAsset {
            id: "media-id".into(),
            name: "Photo".into(),
            path: r"C:\old\Documents\ProPresenter\Media\Assets\photo.png".into(),
            kind: presenter_core::MediaKind::Image,
            looping: false,
            muted: false,
        };
        let native = crate::playlist::tests::document(&media);
        fs::write(root.join("Playlists/Media"), &native).unwrap();
        fs::write(root.join("Media/Assets/photo.png"), b"image bytes").unwrap();
        let report = import_workspace_with_assets(&root, &d.path().join("managed")).unwrap();
        assert_eq!(report.native_documents.len(), 1);
        assert_eq!(report.presentations.len(), 2);
        assert_eq!(report.media.len(), 1);
        assert_eq!(report.playlists[0].presentation_ids, vec!["item-id"]);
        assert_eq!(report.native_playlists[0].original_bytes(), native);
        let item = report
            .presentations
            .iter()
            .find(|p| p.id == "item-id")
            .unwrap();
        let media = item.slides[0].media.as_ref().unwrap();
        assert_eq!(media.id, "media-id");
        assert_eq!(fs::read(&media.path).unwrap(), b"image bytes");
        assert!(report.warnings.iter().any(|w| w.contains("coalesced")));
    }
    #[test]
    fn conflicting_native_ids_fail_and_remove_all_staging() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("source");
        fs::create_dir_all(&root).unwrap();
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        fs::write(root.join("one.pro"), crate::export_new(&p).unwrap()).unwrap();
        p.name = "conflict".into();
        fs::write(root.join("two.pro"), crate::export_new(&p).unwrap()).unwrap();
        let managed = d.path().join("managed");
        assert!(import_workspace_with_assets(&root, &managed).is_err());
        assert_eq!(fs::read_dir(managed).unwrap().count(), 0);
    }
    #[test]
    fn different_theme_folders_with_shared_template_uuid_keep_both_sources() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("source");
        fs::create_dir_all(root.join("Themes/A")).unwrap();
        fs::create_dir_all(root.join("Themes/B")).unwrap();
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let a = crate::export_theme(&p).unwrap();
        let mut b = crate::wire::Message::parse(&a).unwrap();
        b.push(999, 2, vec![255, 0, 1]);
        fs::write(root.join("Themes/A/Theme"), &a).unwrap();
        fs::write(root.join("Themes/B/Theme"), b.encode()).unwrap();
        let report = import_workspace_with_assets(&root, &d.path().join("managed")).unwrap();
        assert_eq!(report.presentations.len(), 2);
        assert_ne!(report.presentations[0].id, report.presentations[1].id);
        for (doc, p) in report.native_documents.iter().zip(&report.presentations) {
            // Store reload only has source bytes, not the source folder namespace.
            let restored = crate::ProDocument::parse(doc.original_bytes()).unwrap();
            assert_eq!(restored.export(p).unwrap(), doc.original_bytes());
        }
    }
    #[test]
    #[ignore = "requires the user's private copied Windows workspace"]
    fn supplied_workspace_collections_resolve_managed_assets_and_validate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter");
        let directory = tempfile::tempdir().unwrap();
        let report = import_workspace_with_assets(&root, directory.path()).unwrap();
        assert!(
            report
                .media_collections
                .iter()
                .any(|c| !c.asset_ids.is_empty())
        );
        let workspace = presenter_core::Workspace {
            presentations: report.presentations,
            playlists: report.playlists,
            media: report.media,
            media_collections: report.media_collections,
            ..Default::default()
        };
        workspace.validate().unwrap();
        eprintln!(
            "supplied native workspace: {} collections, {} collection asset links, {} section headers, {} managed media",
            workspace.media_collections.len(),
            workspace
                .media_collections
                .iter()
                .map(|c| c.asset_ids.len())
                .sum::<usize>(),
            workspace
                .playlists
                .iter()
                .map(|p| p.sections.len())
                .sum::<usize>(),
            workspace.media.len()
        );
    }
    #[cfg(unix)]
    #[test]
    fn directory_import_refuses_symlinks() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("source");
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", root.join("linked")).unwrap();
        assert!(import_workspace_with_assets(&root, &d.path().join("managed")).is_err());
    }
}
