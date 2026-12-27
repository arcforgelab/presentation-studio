//! Portable, versioned application workspace packages including media and lossless native envelopes.
use crate::{Result, Store, StoreError, sync_directory};
use presenter_core::{ObjectContent, ObjectFill, Slide, Workspace};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Read, Write},
    path::Path,
};
const MAX_TOTAL: u64 = 64 * 1024 * 1024 * 1024;
const MAX_ASSET: u64 = 16 * 1024 * 1024 * 1024;
const MAX_MANIFEST: u64 = 128 * 1024 * 1024;
const MAX_METADATA: u64 = 512 * 1024 * 1024;

fn account_metadata(total: &mut u64, size: u64) -> Result<()> {
    if size > MAX_MANIFEST || size > MAX_METADATA.saturating_sub(*total) {
        return Err(invalid(
            "metadata exceeds 128 MiB per file or 512 MiB in total",
        ));
    }
    *total += size;
    Ok(())
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    workspace: Workspace,
    #[serde(default)]
    native_sources: Vec<NativeSource>,
}
#[derive(Serialize, Deserialize)]
struct NativeSource {
    presentation_id: String,
    entry: String,
}
fn invalid(reason: &str) -> StoreError {
    StoreError::Invalid(format!("Portable package: {reason}"))
}
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.starts_with('\\')
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.ends_with(['.', ' ']))
}
fn slide_paths(slide: &mut Slide, apply: &mut impl FnMut(&mut String) -> Result<()>) -> Result<()> {
    if let Some(media) = &mut slide.media {
        apply(&mut media.path)?;
    }
    for object in &mut slide.objects {
        if let ObjectContent::Image { path, .. } = &mut object.content {
            apply(path)?;
        }
        if let Some(ObjectFill::Image { path, .. }) = &mut object.fill {
            apply(path)?;
        }
    }
    Ok(())
}
/// Visit all paths whose files are carried by a portable workspace.
pub fn visit_media_paths(ws: &mut Workspace, mut apply: impl FnMut(&mut String) -> Result<()>) -> Result<()> {
    for media in &mut ws.media {
        apply(&mut media.path)?;
    }
    for presentation in &mut ws.presentations {
        for slide in &mut presentation.slides {
            slide_paths(slide, &mut apply)?;
        }
    }
    for layout in &mut ws.stage_layouts {
        slide_paths(&mut layout.slide, &mut apply)?;
    }
    Ok(())
}

impl Store {
    /// Writes a self-contained package atomically. Missing media makes export fail explicitly.
    pub fn export_bundle(&self, path: &Path, workspace: &Workspace) -> Result<()> {
        workspace.validate().map_err(StoreError::Invalid)?;
        let mut ws = workspace.clone();
        let mut files = BTreeMap::<String, (String, u64)>::new();
        let mut aliases = BTreeMap::<String, String>::new();
        let mut total = 0u64;
        visit_media_paths(&mut ws, |source| {
            if let Some(entry) = aliases.get(source) {
                *source = entry.clone();
                return Ok(());
            }
            let file = Path::new(source);
            let metadata = fs::metadata(file)?;
            if !metadata.is_file() || metadata.len() > MAX_ASSET {
                return Err(invalid("asset is not a regular file or exceeds 16 GiB"));
            }
            total = total
                .checked_add(metadata.len())
                .ok_or_else(|| invalid("size overflow"))?;
            if total > MAX_TOTAL {
                return Err(invalid("assets exceed 64 GiB"));
            }
            let ext = file
                .extension()
                .and_then(|s| s.to_str())
                .filter(|s| s.len() <= 12 && s.chars().all(|c| c.is_ascii_alphanumeric()))
                .unwrap_or("bin");
            let entry = format!("assets/{}.{ext}", uuid::Uuid::new_v4());
            files.insert(entry.clone(), (source.clone(), metadata.len()));
            aliases.insert(source.clone(), entry.clone());
            *source = entry;
            Ok(())
        })?;
        let mut native_sources = vec![];
        let mut native = vec![];
        let mut metadata_size = 0;
        for p in &ws.presentations {
            if let Some(bytes) = self.load_native(&p.id)? {
                account_metadata(&mut metadata_size, bytes.len() as u64)?;
                total += bytes.len() as u64;
                if total > MAX_TOTAL {
                    return Err(invalid("package exceeds 64 GiB"));
                }
                let entry = format!("native/{:04}.pro", native.len());
                native_sources.push(NativeSource {
                    presentation_id: p.id.clone(),
                    entry: entry.clone(),
                });
                native.push((entry, bytes));
            } else if p.source_path.is_some() {
                return Err(invalid(
                    "an imported presentation is missing its required native source; package export is blocked to preserve unknown data",
                ));
            }
        }
        for source in &ws.native_sources {
            let bytes = self.load_native(&source.id)?.ok_or_else(|| invalid("a required workspace native source is missing; package export is blocked to preserve unknown data"))?;
            account_metadata(&mut metadata_size, bytes.len() as u64)?;
            total = total
                .checked_add(bytes.len() as u64)
                .ok_or_else(|| invalid("size overflow"))?;
            if total > MAX_TOTAL {
                return Err(invalid("package exceeds 64 GiB"));
            }
            let entry = format!("native/{:04}.bin", native.len());
            native_sources.push(NativeSource {
                presentation_id: source.id.clone(),
                entry: entry.clone(),
            });
            native.push((entry, bytes));
        }
        let manifest = serde_json::to_vec_pretty(&Manifest {
            format: "presenter-workspace".into(),
            version: 1,
            workspace: ws,
            native_sources,
        })?;
        account_metadata(&mut metadata_size, manifest.len() as u64)?;
        if files.len() + native.len() + 1 > 4096 {
            return Err(invalid("manifest or entry count exceeds limit"));
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let temp = tempfile::NamedTempFile::new_in(parent)?;
        let mut writer = zip::ZipWriter::new(temp);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("manifest.json", options)?;
        writer.write_all(&manifest)?;
        for (entry, (source, expected)) in files {
            let mut file = fs::File::open(source)?;
            let size = file.metadata()?.len();
            if size != expected {
                return Err(invalid("asset changed during export"));
            }
            writer.start_file(entry, options.large_file(size >= u32::MAX as u64))?;
            let actual = std::io::copy(&mut (&mut file).take(size + 1), &mut writer)?;
            if actual != size || actual > MAX_ASSET {
                return Err(invalid("asset changed during export"));
            }
        }
        for (entry, bytes) in native {
            writer.start_file(entry, options)?;
            writer.write_all(&bytes)?;
        }
        let temp = writer.finish()?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|e| e.error)?;
        sync_directory(parent)?;
        Ok(())
    }
    /// Imports into a unique managed asset directory and restores source envelopes.
    /// The caller chooses when to replace the active workspace via `save_workspace`.
    pub fn import_bundle(&self, path: &Path) -> Result<Workspace> {
        if fs::metadata(path)?.len() > MAX_TOTAL + MAX_MANIFEST {
            return Err(invalid("input exceeds limit"));
        }
        let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
        if archive.len() > 4096 {
            return Err(invalid("more than 4096 entries"));
        }
        let mut names = HashSet::new();
        let mut metadata_size = 0;
        let mut total = 0u64;
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if !safe_name(entry.name()) || entry.enclosed_name().is_none() || entry.is_dir() {
                return Err(invalid("unsafe entry path"));
            }
            if !names.insert(entry.name().to_ascii_lowercase()) {
                return Err(invalid("duplicate or case-colliding entry"));
            }
            if entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                return Err(invalid("symlink entry"));
            }
            if !entry.name().starts_with("assets/") {
                account_metadata(&mut metadata_size, entry.size())?;
            }
            if entry.size() > MAX_ASSET {
                return Err(invalid("entry exceeds 16 GiB"));
            }
            if entry.size() > MAX_MANIFEST
                && entry.size() > entry.compressed_size().saturating_mul(512)
            {
                return Err(invalid("archive expansion exceeds allowed ratio"));
            }
            total = total
                .checked_add(entry.size())
                .ok_or_else(|| invalid("size overflow"))?;
            if total > MAX_TOTAL + MAX_MANIFEST {
                return Err(invalid("expanded package exceeds limit"));
            }
        }
        let mut bytes = vec![];
        archive
            .by_name("manifest.json")?
            .take(MAX_MANIFEST + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_MANIFEST {
            return Err(invalid("manifest exceeds 128 MiB"));
        }
        let manifest: Manifest = serde_json::from_slice(&bytes)?;
        if manifest.format != "presenter-workspace" || manifest.version != 1 {
            return Err(invalid("unsupported format or version"));
        }
        let mut ws = manifest.workspace;
        ws.validate().map_err(StoreError::Invalid)?;
        let mut asset_names = HashSet::new();
        visit_media_paths(&mut ws, |path| {
            if !safe_name(path) || !path.starts_with("assets/") {
                return Err(invalid("media reference points outside package assets"));
            }
            asset_names.insert(path.clone());
            Ok(())
        })?;
        let mut expected = asset_names.iter().cloned().collect::<HashSet<_>>();
        expected.insert("manifest.json".into());
        let mut native_ids = HashSet::new();
        for n in &manifest.native_sources {
            if !safe_name(&n.entry)
                || !n.entry.starts_with("native/")
                || !(ws.presentations.iter().any(|p| p.id == n.presentation_id)
                    || ws.native_sources.iter().any(|s| s.id == n.presentation_id))
                || !native_ids.insert(n.presentation_id.clone())
                || !expected.insert(n.entry.clone())
            {
                return Err(invalid("invalid native source mapping"));
            }
        }
        if ws
            .native_sources
            .iter()
            .any(|s| !native_ids.contains(&s.id))
        {
            return Err(invalid(
                "workspace native source has no required source mapping",
            ));
        }
        if ws
            .presentations
            .iter()
            .any(|p| p.source_path.is_some() && !native_ids.contains(&p.id))
        {
            return Err(invalid(
                "imported presentation has no required native source mapping",
            ));
        }
        if expected.len() != archive.len()
            || expected
                .iter()
                .any(|name| !names.contains(&name.to_ascii_lowercase()))
        {
            return Err(invalid("entries and manifest do not match"));
        }
        let media_dir = self.directory.join("media");
        fs::create_dir_all(&media_dir)?;
        let staging = tempfile::Builder::new()
            .prefix("workspace-import-")
            .tempdir_in(&media_dir)?;
        let mut remapped = BTreeMap::new();
        for name in asset_names {
            let filename = Path::new(&name)
                .file_name()
                .ok_or_else(|| invalid("invalid asset name"))?;
            let dest = staging.path().join(filename);
            if dest.exists() {
                return Err(invalid("asset filename collision"));
            }
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest)?;
            let mut entry = archive.by_name(&name)?;
            let size = entry.size();
            let actual = std::io::copy(&mut (&mut entry).take(size + 1), &mut file)?;
            if actual != size || actual > MAX_ASSET {
                return Err(invalid("asset size mismatch"));
            }
            file.sync_all()?;
            remapped.insert(name, dest.to_string_lossy().into_owned());
        }
        visit_media_paths(&mut ws, |path| {
            *path = remapped
                .get(path)
                .ok_or_else(|| invalid("missing asset mapping"))?
                .clone();
            Ok(())
        })?;
        for p in &mut ws.presentations {
            p.source_path = native_ids
                .contains(&p.id)
                .then(|| format!("workspace-bundle-native:{}", p.id));
        }
        ws.validate().map_err(StoreError::Invalid)?;
        let tx = self.connection.unchecked_transaction()?;
        for n in manifest.native_sources {
            let mut bytes = vec![];
            archive
                .by_name(&n.entry)?
                .take(MAX_MANIFEST + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MAX_MANIFEST {
                return Err(invalid("native source exceeds limit"));
            }
            let existing: Option<Vec<u8>> = {
                use rusqlite::OptionalExtension;
                tx.query_row(
                    "SELECT document FROM native_sources WHERE id=?1",
                    [&n.presentation_id],
                    |row| row.get(0),
                )
                .optional()?
            };
            if existing.as_ref().is_some_and(|old| old != &bytes) {
                return Err(invalid(
                    "native source ID collides with a different existing source; import into a separate workspace directory",
                ));
            }
            tx.execute(
                "INSERT INTO native_sources(id,document) VALUES(?1,?2) ON CONFLICT(id) DO NOTHING",
                rusqlite::params![n.presentation_id, bytes],
            )?;
        }
        sync_directory(staging.path())?;
        tx.commit()?;
        let _ = staging.keep();
        sync_directory(&media_dir)?;
        Ok(ws)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_metadata_budget_does_not_scale_with_video_size() {
        let mut total = 0;
        assert!(account_metadata(&mut total, MAX_MANIFEST + 1).is_err());
        for _ in 0..4 {
            account_metadata(&mut total, MAX_MANIFEST).unwrap();
        }
        assert_eq!(total, MAX_METADATA);
        assert!(account_metadata(&mut total, 1).is_err());
        assert_eq!(total, MAX_METADATA);
    }

    #[test]
    fn portable_workspace_restores_actual_media_and_native_envelopes() {
        let d = tempfile::tempdir().unwrap();
        let original = d.path().join("original.png");
        fs::write(&original, b"actual media bytes").unwrap();
        let store = Store::open(&d.path().join("first")).unwrap();
        let mut ws = Workspace::demo();
        let asset = presenter_core::MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: presenter_core::new_id(),
            name: "Original".into(),
            path: original.to_string_lossy().into_owned(),
            kind: presenter_core::MediaKind::Image,
            looping: false,
            muted: true,
        };
        ws.media.push(asset.clone());
        ws.presentations[0].slides[0].media = Some(asset);
        ws.presentations[0].slides[0]
            .objects
            .push(presenter_core::SlideObject {
                builds: Default::default(),
                appearance: Default::default(),
                id: presenter_core::new_id(),
                name: "Image".into(),
                rect: Default::default(),
                rotation: 0.,
                visible: true,
                fill: None,
                content: ObjectContent::Image {
                    path: original.to_string_lossy().into_owned(),
                    opacity: 1.,
                },
            });
        store
            .save_native(&ws.presentations[0].id, b"unknown source fields")
            .unwrap();
        let package = d.path().join("show.presenterBundle");
        store.export_bundle(&package, &ws).unwrap();
        fs::remove_file(&original).unwrap();
        let second = Store::open(&d.path().join("second")).unwrap();
        let restored = second.import_bundle(&package).unwrap();
        assert_eq!(
            fs::read(&restored.media[0].path).unwrap(),
            b"actual media bytes"
        );
        assert_eq!(
            restored.media[0].path,
            restored.presentations[0].slides[0]
                .media
                .as_ref()
                .unwrap()
                .path
        );
        if let ObjectContent::Image { path, .. } =
            &restored.presentations[0].slides[0].objects[1].content
        {
            assert_eq!(path, &restored.media[0].path);
        } else {
            panic!("image");
        }
        assert_eq!(
            second
                .load_native(&ws.presentations[0].id)
                .unwrap()
                .unwrap(),
            b"unknown source fields"
        );
        second.save_workspace(&restored).unwrap();
    }
    #[test]
    fn portable_library_preserves_sections_collection_tree_and_actual_assets_after_source_removal()
    {
        use presenter_core::{
            MediaAsset, MediaCollection, MediaCollectionKind, MediaKind, PlaylistSection,
        };
        let directory = tempfile::tempdir().unwrap();
        let image = directory.path().join("image.svg");
        let audio = directory.path().join("tone.wav");
        let svg=b"<svg xmlns='http://www.w3.org/2000/svg' width='1' height='1'><rect width='1' height='1' fill='red'/></svg>";
        let wav=b"RIFF\x26\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x02\x00\x00\x00\x00\x00";
        fs::write(&image, svg).unwrap();
        fs::write(&audio, wav).unwrap();
        let store = Store::open(&directory.path().join("source")).unwrap();
        let mut workspace = Workspace::demo();
        let ids = workspace.playlists[0].presentation_ids.clone();
        workspace.playlists[0].presentation_ids =
            vec![ids[0].clone(), ids[1].clone(), ids[0].clone()];
        workspace.playlists[0].sections = vec![
            PlaylistSection {
                id: "music".into(),
                name: "Музыка".into(),
                color: [94, 153, 197, 255],
                before_index: 0,
            },
            PlaylistSection {
                id: "last".into(),
                name: "End".into(),
                color: [60, 70, 80, 255],
                before_index: 3,
            },
        ];
        workspace.media = vec![
            MediaAsset {
                markers: Vec::new(),
                presentation: Default::default(),
                id: "image".into(),
                name: "Image".into(),
                path: image.to_string_lossy().into(),
                kind: MediaKind::Image,
                looping: false,
                muted: true,
            },
            MediaAsset {
                markers: Vec::new(),
                presentation: Default::default(),
                id: "audio".into(),
                name: "Tone".into(),
                path: audio.to_string_lossy().into(),
                kind: MediaKind::Audio,
                looping: false,
                muted: false,
            },
        ];
        workspace.media_collections = vec![
            MediaCollection {
                folder: false,
                id: "root".into(),
                name: "Media".into(),
                parent_id: None,
                asset_ids: vec![],
                kind: MediaCollectionKind::Media,
            },
            MediaCollection {
                folder: false,
                id: "child".into(),
                name: "Объявления".into(),
                parent_id: Some("root".into()),
                asset_ids: vec!["image".into()],
                kind: MediaCollectionKind::Media,
            },
            MediaCollection {
                folder: false,
                id: "audio-list".into(),
                name: "Playlist".into(),
                parent_id: None,
                asset_ids: vec!["audio".into()],
                kind: MediaCollectionKind::Audio,
            },
        ];
        let package = directory.path().join("show.presenter");
        store.export_bundle(&package, &workspace).unwrap();
        fs::remove_file(&image).unwrap();
        fs::remove_file(&audio).unwrap();
        let destination = directory.path().join("destination");
        let imported = Store::open(&destination).unwrap();
        let restored = imported.import_bundle(&package).unwrap();
        assert_eq!(restored.playlists, workspace.playlists);
        assert_eq!(restored.media_collections, workspace.media_collections);
        assert_eq!(fs::read(&restored.media[0].path).unwrap(), svg);
        assert_eq!(fs::read(&restored.media[1].path).unwrap(), wav);
        imported.save_workspace(&restored).unwrap();
        drop(imported);
        let reopened = Store::open(&destination)
            .unwrap()
            .load_workspace()
            .unwrap()
            .unwrap();
        assert_eq!(reopened.media_collections, restored.media_collections);
        assert_eq!(reopened.playlists, restored.playlists);
        let previous = fs::read(&package).unwrap();
        let mut broken = restored;
        broken.media_collections[1].asset_ids.push("missing".into());
        assert!(store.export_bundle(&package, &broken).is_err());
        assert_eq!(fs::read(&package).unwrap(), previous);
    }
    #[test]
    fn missing_media_export_does_not_replace_existing_package() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        let target = d.path().join("show.presenterBundle");
        fs::write(&target, b"previous package").unwrap();
        let mut ws = Workspace::demo();
        ws.media.push(presenter_core::MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: presenter_core::new_id(),
            name: "missing".into(),
            path: d.path().join("missing.mp4").to_string_lossy().into_owned(),
            kind: presenter_core::MediaKind::Video,
            looping: false,
            muted: false,
        });
        assert!(store.export_bundle(&target, &ws).is_err());
        assert_eq!(fs::read(target).unwrap(), b"previous package");
    }
    #[test]
    fn malicious_package_path_is_rejected_before_extraction() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        let package = d.path().join("bad.presenterBundle");
        let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        zip.start_file("../escape.mp4", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"bad").unwrap();
        zip.finish().unwrap();
        assert!(store.import_bundle(&package).is_err());
        assert!(!d.path().join("escape.mp4").exists());
    }
}

#[cfg(test)]
mod collision_tests {
    use super::*;
    #[test]
    fn conflicting_bundle_native_source_does_not_replace_active_original() {
        let d = tempfile::tempdir().unwrap();
        let ws = Workspace::demo();
        let exporter = Store::open(&d.path().join("exporter")).unwrap();
        exporter
            .save_native(&ws.presentations[0].id, b"different native source")
            .unwrap();
        let package = d.path().join("incoming.presenterBundle");
        exporter.export_bundle(&package, &ws).unwrap();
        let active = Store::open(&d.path().join("active")).unwrap();
        active.save_workspace(&ws).unwrap();
        active
            .save_native(&ws.presentations[0].id, b"original native source")
            .unwrap();
        assert!(active.import_bundle(&package).is_err());
        assert_eq!(
            active
                .load_native(&ws.presentations[0].id)
                .unwrap()
                .unwrap(),
            b"original native source"
        );
        assert_eq!(
            active.load_workspace().unwrap().unwrap().presentations,
            ws.presentations
        );
        let media = active.directory().join("media");
        assert_eq!(fs::read_dir(media).unwrap().count(), 0);
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;
    #[test]
    fn required_missing_source_blocks_export_without_replacing_existing_package() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        let mut ws = Workspace::demo();
        ws.presentations[0].source_path = Some("missing-original.pro".into());
        let destination = d.path().join("existing.presenter");
        fs::write(&destination, b"previous valid package").unwrap();
        assert!(store.export_bundle(&destination, &ws).is_err());
        assert_eq!(fs::read(destination).unwrap(), b"previous valid package");
    }
    #[test]
    fn missing_required_native_source_mapping_rejects_package_before_mutation() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        let original = Workspace::demo();
        store.save_workspace(&original).unwrap();
        let mut incoming = Workspace::demo();
        incoming.presentations[0].source_path = Some("required-original.pro".into());
        let manifest = Manifest {
            format: "presenter-workspace".into(),
            version: 1,
            workspace: incoming,
            native_sources: vec![],
        };
        let path = d.path().join("incomplete.presenter");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        zip.finish().unwrap();
        assert!(store.import_bundle(&path).is_err());
        assert_eq!(
            store.load_workspace().unwrap().unwrap().presentations,
            original.presentations
        );
        assert!(!store.directory().join("media").exists());
    }
    #[test]
    fn imported_native_provenance_survives_package_roundtrip_while_new_docs_stay_new() {
        let d = tempfile::tempdir().unwrap();
        let source = Store::open(&d.path().join("source")).unwrap();
        let mut ws = Workspace::demo();
        ws.presentations[0].source_path = Some("original.pro".into());
        source
            .save_native(
                &ws.presentations[0].id,
                b"native source with unknown fields",
            )
            .unwrap();
        let package = d.path().join("workspace.presenter");
        source.export_bundle(&package, &ws).unwrap();
        let dest = Store::open(&d.path().join("dest")).unwrap();
        let restored = dest.import_bundle(&package).unwrap();
        assert!(
            restored.presentations[0]
                .source_path
                .as_ref()
                .unwrap()
                .starts_with("workspace-bundle-native:")
        );
        assert!(restored.presentations[1].source_path.is_none());
        assert_eq!(
            dest.load_native(&restored.presentations[0].id)
                .unwrap()
                .unwrap(),
            b"native source with unknown fields"
        );
        dest.save_workspace(&restored).unwrap();
        assert!(
            dest.load_workspace().unwrap().unwrap().presentations[0]
                .source_path
                .is_some()
        );
        let second = d.path().join("second.presenter");
        dest.export_bundle(&second, &restored).unwrap();
    }
}

#[cfg(test)]
mod stage_fill_bundle_tests {
    use super::*;
    use presenter_core::{StageBinding, StageLayout, StageSource};
    #[test]
    fn portable_bundle_relocates_shared_object_fills_and_stage_assets() {
        let d = tempfile::tempdir().unwrap();
        let original = d.path().join("fill.png");
        fs::write(&original, b"original shared image").unwrap();
        let store = Store::open(&d.path().join("first")).unwrap();
        let mut ws = Workspace::demo();
        ws.presentations[0].slides[0].objects[0].fill = Some(ObjectFill::Image {
            path: original.to_string_lossy().into_owned(),
            opacity: 0.8,
        });
        let stage_slide = ws.presentations[0].slides[0].clone();
        let layout = StageLayout {
            id: "stage-layout".into(),
            name: "Stage".into(),
            bindings: vec![StageBinding {
                object_id: stage_slide.objects[0].id.clone(),
                source: StageSource::StageMessage,
            }],
            slide: stage_slide,
        };
        ws.stage_layouts.push(layout);
        ws.stage_assignments
            .insert(ws.outputs[1].id.clone(), "stage-layout".into());
        let target = d.path().join("show.presenterBundle");
        store.export_bundle(&target, &ws).unwrap();
        fs::remove_file(original).unwrap();
        let other = Store::open(&d.path().join("second")).unwrap();
        let imported = other.import_bundle(&target).unwrap();
        imported.validate().unwrap();
        let Some(ObjectFill::Image { path, opacity }) =
            &imported.presentations[0].slides[0].objects[0].fill
        else {
            panic!("image fill");
        };
        assert_eq!(*opacity, 0.8);
        assert_eq!(fs::read(path).unwrap(), b"original shared image");
        let Some(ObjectFill::Image {
            path: stage_path, ..
        }) = &imported.stage_layouts[0].slide.objects[0].fill
        else {
            panic!("Stage image fill");
        };
        assert_eq!(path, stage_path);
        assert_eq!(imported.stage_assignments, ws.stage_assignments);
    }
    #[test]
    fn missing_stage_fill_cannot_replace_previous_portable_package() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        let target = d.path().join("show.presenterBundle");
        fs::write(&target, b"previous complete package").unwrap();
        let mut ws = Workspace::demo();
        let mut slide = ws.presentations[0].slides[0].clone();
        slide.objects[0].fill = Some(ObjectFill::Image {
            path: d.path().join("missing.png").to_string_lossy().into_owned(),
            opacity: 1.0,
        });
        ws.stage_layouts.push(StageLayout {
            id: "stage".into(),
            name: "Stage".into(),
            slide,
            bindings: vec![],
        });
        assert!(store.export_bundle(&target, &ws).is_err());
        assert_eq!(fs::read(target).unwrap(), b"previous complete package");
    }
}

#[cfg(test)]
mod opaque_native_source_tests {
    use super::*;
    fn workspace() -> Workspace {
        Workspace {
            native_sources: vec![
                presenter_core::NativeSource {
                    id: "native:workspace".into(),
                    name: "Workspace".into(),
                    kind: "configuration/workspace".into(),
                },
                presenter_core::NativeSource {
                    id: "native:playlists".into(),
                    name: "Library".into(),
                    kind: "playlist".into(),
                },
            ],
            ..Default::default()
        }
    }
    #[test]
    fn all_opaque_native_sources_roundtrip_exactly_without_protobuf_interpretation() {
        let d = tempfile::tempdir().unwrap();
        let first = Store::open(&d.path().join("first")).unwrap();
        let ws = workspace();
        let first_bytes = [0xff, 0, 7, 0x80];
        let second_bytes = b"future unrecognized workspace structure";
        first
            .save_native(&ws.native_sources[0].id, &first_bytes)
            .unwrap();
        first
            .save_native(&ws.native_sources[1].id, second_bytes)
            .unwrap();
        let package = d.path().join("workspace.presenterBundle");
        first.export_bundle(&package, &ws).unwrap();
        let second = Store::open(&d.path().join("second")).unwrap();
        let imported = second.import_bundle(&package).unwrap();
        assert_eq!(imported.native_sources, ws.native_sources);
        assert_eq!(
            second.load_native("native:workspace").unwrap().unwrap(),
            first_bytes
        );
        assert_eq!(
            second.load_native("native:playlists").unwrap().unwrap(),
            second_bytes
        );
        second.save_workspace(&imported).unwrap();
        assert_eq!(
            second.load_workspace().unwrap().unwrap().native_sources,
            ws.native_sources
        );
    }
    #[test]
    fn missing_opaque_native_source_blocks_export_without_replacing_previous_file() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        let package = d.path().join("workspace.presenterBundle");
        fs::write(&package, b"previous complete package").unwrap();
        store
            .save_native("native:workspace", b"source one")
            .unwrap();
        assert!(store.export_bundle(&package, &workspace()).is_err());
        assert_eq!(fs::read(package).unwrap(), b"previous complete package");
    }
    #[test]
    fn missing_opaque_source_mapping_and_colliding_bytes_refuse_before_commit() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("store")).unwrap();
        store
            .save_native("native:workspace", b"old source")
            .unwrap();
        let package = d.path().join("missing.presenterBundle");
        let mut archive = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        archive
            .start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(
                &serde_json::to_vec(&Manifest {
                    format: "presenter-workspace".into(),
                    version: 1,
                    workspace: workspace(),
                    native_sources: vec![],
                })
                .unwrap(),
            )
            .unwrap();
        archive.finish().unwrap();
        assert!(store.import_bundle(&package).is_err());
        assert_eq!(
            store.load_native("native:workspace").unwrap().unwrap(),
            b"old source"
        );
        let first = Store::open(&d.path().join("first")).unwrap();
        let ws = workspace();
        first
            .save_native("native:workspace", b"new conflicting source")
            .unwrap();
        first
            .save_native("native:playlists", b"new playlist")
            .unwrap();
        first.export_bundle(&package, &ws).unwrap();
        assert!(store.import_bundle(&package).is_err());
        assert_eq!(
            store.load_native("native:workspace").unwrap().unwrap(),
            b"old source"
        );
        assert!(store.load_native("native:playlists").unwrap().is_none());
    }
}
