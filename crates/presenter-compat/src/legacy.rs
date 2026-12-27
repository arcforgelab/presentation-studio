//! Standalone legacy folder export. Each file is staged and reparsed before
//! publishing a new directory. No existing export or source is overwritten.
use super::*;
use presenter_core::{MediaAsset, Workspace};
use std::collections::HashMap;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn write_assets(
    directory: &Path,
    paths: &mut HashMap<PathBuf, String>,
    source: &Path,
) -> Result<String> {
    let source = source.canonicalize()?;
    if let Some(path) = paths.get(&source) {
        return Ok(path.clone());
    }
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty() && e.len() <= 12 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or_else(|| CompatError::UnsafeArchive("invalid media suffix".into()))?;
    let name = format!("Media/asset-{:05}.{extension}", paths.len());
    if !source.is_file() {
        return Err(CompatError::UnsafeArchive(
            "non-file media dependency".into(),
        ));
    }
    fs::copy(&source, directory.join(&name))?;
    paths.insert(source, name.clone());
    Ok(name)
}
fn assemble_lists(workspace: &Workspace, documents: &HashMap<String, String>) -> Result<Vec<u8>> {
    let mut root = Message::default();
    root.set_child(1, &uuid(&new_id()));
    root.set_uint(3, 4);
    let mut nodes = Message::default();
    for list in &workspace.playlists {
        let mut node = Message::default();
        node.set_child(1, &uuid(&list.id));
        node.set_text(2, &list.name);
        node.set_uint(3, 1);
        let mut items = Message::default();
        for index in 0..=list.presentation_ids.len() {
            for marker in list.sections.iter().filter(|s| s.before_index == index) {
                let mut item = Message::default();
                item.set_child(1, &uuid(&marker.id));
                item.set_text(2, &marker.name);
                let mut header = Message::default();
                header.set_child(1, &color_message(marker.color));
                item.set_child(3, &header);
                items.push(1, 2, item.encode());
            }
            let Some(id) = list.presentation_ids.get(index) else {
                continue;
            };
            let p = workspace
                .presentations
                .iter()
                .find(|p| &p.id == id)
                .ok_or_else(|| {
                    CompatError::Malformed("playlist refers to a missing presentation".into())
                })?;
            let mut item = Message::default();
            item.set_child(1, &uuid(&new_id()));
            item.set_text(2, &p.name);
            let mut reference = Message::default();
            let mut url = Message::default();
            native_media::set_relative_url(
                &mut url,
                documents.get(id).ok_or_else(|| {
                    CompatError::Malformed("no native document for a playlist entry".into())
                })?,
            )?;
            reference.set_child(1, &url);
            if let Some(arrangement) = &p.selected_arrangement {
                reference.set_child(2, &uuid(arrangement));
            }
            if p.announcement {
                reference.set_uint(3, 1);
            }
            item.set_child(4, &reference);
            items.push(1, 2, item.encode());
        }
        node.set_child(13, &items);
        nodes.push(1, 2, node.encode());
    }
    root.set_child(12, &nodes);
    let mut document = Message::default();
    document.set_uint(2, 1);
    document.set_child(3, &root);
    let data = document.encode();
    ProPlaylistDocument::parse(&data)?;
    Ok(data)
}

pub fn export_legacy_directory(
    workspace: &Workspace,
    parent: &Path,
    mut serialize: impl FnMut(&Presentation) -> Result<Vec<u8>>,
) -> Result<PathBuf> {
    workspace.validate().map_err(CompatError::Malformed)?;
    let staging = tempfile::Builder::new()
        .prefix(".ekkya-export-")
        .tempdir_in(parent)?;
    let dir = staging.path();
    for folder in ["Libraries/Default", "Themes", "Playlists", "Media"] {
        fs::create_dir_all(dir.join(folder))?;
    }
    let mut documents = HashMap::new();
    let mut paths = HashMap::new();
    for (i, p) in workspace.presentations.iter().enumerate() {
        let data = serialize(p)?;
        let doc = ProDocument::parse(&data)?;
        let name = if doc.kind() == NativeKind::Theme {
            let folder = format!("Themes/Theme-{:05}", i + 1);
            fs::create_dir_all(dir.join(&folder))?;
            format!("{folder}/Theme")
        } else {
            format!("Libraries/Default/presentation-{:05}.pro", i + 1)
        };
        let mut projected = doc.presentation();
        // Patch only locations that can be represented without discarding
        // external bookmark metadata or other opaque values.
        let mut relocate = |path: &mut String| -> Result<()> {
            let src = crate::bundle::source_path(path, p.source_path.as_deref())?;
            *path = write_assets(dir, &mut paths, &src)?;
            Ok(())
        };
        for slide in &mut projected.slides {
            if let Some(MediaAsset { path, .. }) = &mut slide.media {
                relocate(path)?;
            }
            for obj in &mut slide.objects {
                if let ObjectContent::Image { path, .. } = &mut obj.content {
                    relocate(path)?;
                }
                if let Some(presenter_core::ObjectFill::Image { path, .. }) = &mut obj.fill {
                    relocate(path)?;
                }
            }
        }
        let bytes = if doc.kind() == NativeKind::Theme {
            doc.export(&projected)?
        } else {
            let mut root = Message::parse(&data)?;
            crate::bundle::visit_media(&mut root, &mut |media| {
                let mut location = media.child(2)?;
                let path = native_media::url_path(&location);
                if path.is_empty() {
                    return Ok(());
                }
                let src = crate::bundle::source_path(&path, p.source_path.as_deref())?;
                let relative = write_assets(dir, &mut paths, &src)?;
                native_media::set_relative_url(&mut location, &relative)?;
                media.set_child(2, &location);
                Ok(())
            })?;
            root.encode()
        };
        let verified = ProDocument::parse(&bytes)?;
        if verified.presentation().slides.len() != p.slides.len() {
            return Err(CompatError::Malformed(
                "exported slide count mismatch".into(),
            ));
        }
        fs::write(dir.join(&name), bytes)?;
        documents.insert(p.id.clone(), name);
    }
    for asset in &workspace.media {
        write_assets(dir, &mut paths, Path::new(&asset.path))?;
    }
    fs::write(
        dir.join("Playlists/Library"),
        assemble_lists(workspace, &documents)?,
    )?;
    let destination = parent.join(format!("Ekkya-Legacy-{}", new_id()));
    fs::rename(dir, &destination)?;
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_round_trip_retains_groups_media_and_repeated_cues() {
        let dir = tempfile::tempdir().unwrap();
        let mut workspace = Workspace::demo();
        let source = dir.path().join("background.jpg");
        fs::write(&source, b"test-poster").unwrap();
        let media = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: new_id(),
            name: "media".into(),
            path: source.to_string_lossy().into_owned(),
            kind: presenter_core::MediaKind::Image,
            muted: false,
            looping: false,
        };
        workspace.presentations[0].slides[0].media = Some(media.clone());
        workspace.media.push(media);
        let list = &mut workspace.playlists[0];
        list.presentation_ids.push(list.presentation_ids[0].clone());
        list.sections.push(presenter_core::PlaylistSection {
            id: new_id(),
            name: "Music".into(),
            color: [5, 120, 53, 255],
            before_index: 1,
        });
        let folder = export_legacy_directory(&workspace, dir.path(), export_new).unwrap();
        fs::remove_file(&source).unwrap();
        let report = import_workspace_with_assets(&folder, &dir.path().join("managed")).unwrap();
        assert_eq!(report.playlists, workspace.playlists);
        assert_eq!(report.presentations.len(), 3);
        assert_eq!(report.media.len(), 1);
        assert_eq!(
            fs::read(
                &report.presentations[0].slides[0]
                    .media
                    .as_ref()
                    .unwrap()
                    .path
            )
            .unwrap(),
            b"test-poster"
        );
        let files = fs::read_dir(dir.path()).unwrap().count();
        assert!(export_legacy_directory(&workspace, dir.path(), export_new).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), files);
    }
}
