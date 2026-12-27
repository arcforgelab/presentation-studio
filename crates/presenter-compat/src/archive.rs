use crate::{CompatError, MAX_DOCUMENT, ProDocument, Result};
use presenter_core::{
    MediaAsset, MediaKind, ObjectContent, ObjectFill, Playlist, Presentation, new_id,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};
pub(crate) const MAX_ARCHIVE: u64 = 64 * 1024 * 1024 * 1024;
pub(crate) const MAX_MEDIA: u64 = 16 * 1024 * 1024 * 1024;
const MAX_METADATA: u64 = 512 * 1024 * 1024;
fn same_file_contents(left: &str, right: &str) -> std::io::Result<bool> {
    let mut a = fs::File::open(left)?;
    let mut b = fs::File::open(right)?;
    let len = a.metadata()?.len();
    if b.metadata()?.len() != len || len > MAX_MEDIA {
        return Ok(false);
    }
    let mut x = [0; 32768];
    let mut y = [0; 32768];
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(b.read(&mut y)? == 0);
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}
const MAX_ENTRIES: usize = 4096;
#[derive(Debug, Default)]
pub struct ImportReport {
    pub presentations: Vec<Presentation>,
    pub warnings: Vec<String>,
    pub native_documents: Vec<ProDocument>,
    pub playlists: Vec<Playlist>,
    pub media: Vec<MediaAsset>,
    pub media_collections: Vec<presenter_core::MediaCollection>,
    /// Original native trees, separate from the flat application projection.
    pub native_playlists: Vec<crate::ProPlaylistDocument>,
}
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.starts_with('\\')
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .filter(|s| !s.is_empty())
            .all(|s| s != "." && s != ".." && !s.ends_with(['.', ' ']))
}
fn add_document(r: &mut ImportReport, bytes: &[u8], source: Option<String>) -> Result<()> {
    let doc = if crate::theme::is_theme(bytes) {
        let name = source
            .as_deref()
            .and_then(|p| {
                let path = Path::new(p);
                if path.file_name()?.to_str()? == "Theme" {
                    path.parent()?.file_name()?.to_str()
                } else {
                    path.file_stem()?.to_str()
                }
            })
            .unwrap_or("Theme");
        ProDocument::parse_theme(bytes, name)?
    } else {
        ProDocument::parse(bytes)?
    };
    let mut p = doc.presentation();
    p.source_path = source;
    r.warnings.extend(doc.warnings().iter().cloned());
    r.presentations.push(p);
    r.native_documents.push(doc);
    Ok(())
}
pub(crate) fn media_kind(name: &str) -> Option<MediaKind> {
    let extension = Path::new(name).extension()?.to_str()?.to_lowercase();
    Some(match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" | "gif" => MediaKind::Image,
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "mpg" | "mpeg" => MediaKind::Video,
        "mp3" | "wav" | "flac" | "ogg" | "aac" | "m4a" | "aif" | "aiff" => MediaKind::Audio,
        _ => return None,
    })
}
pub(crate) fn extract_asset(
    directory: &Path,
    name: &str,
    kind: MediaKind,
    source: impl Read,
    expected: u64,
) -> Result<MediaAsset> {
    if expected > MAX_MEDIA {
        return Err(CompatError::UnsafeArchive("media exceeds 16 GiB".into()));
    }
    let id = new_id();
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("bin")
        .to_lowercase();
    let path = directory.join(format!("{id}.{ext}"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let mut output = std::io::BufWriter::with_capacity(256 * 1024, &mut file);
    let actual = std::io::copy(&mut source.take(expected + 1), &mut output)?;
    output.flush()?;
    drop(output);
    if actual != expected {
        return Err(CompatError::UnsafeArchive(
            "media length changed during import".into(),
        ));
    }
    file.sync_all()?;
    Ok(MediaAsset {
        markers: Vec::new(),
        presentation: Default::default(),
        id,
        name: Path::new(name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(name)
            .to_string(),
        path: path.to_string_lossy().into_owned(),
        kind,
        looping: false,
        muted: false,
    })
}
pub(crate) fn resolve_asset(source: &str, map: &HashMap<String, String>) -> Option<String> {
    let normalized = source.replace('\\', "/").to_lowercase();
    if let Some(p) = map.get(&normalized) {
        return Some(p.clone());
    }
    // Check the components of this URL, not every imported file, for the
    // common case of a managed path under an old Documents directory.
    let mut suffixes = normalized
        .match_indices('/')
        .filter_map(|(at, _)| map.get(&normalized[at + 1..]));
    if let Some(single) = suffixes.next()
        && suffixes.next().is_none()
    {
        return Some(single.clone());
    }
    let basename = normalized.rsplit('/').next()?;
    let matches = map
        .iter()
        .filter(|(name, _)| name.rsplit('/').next() == Some(basename))
        .collect::<Vec<_>>();
    if matches.len() == 1 {
        Some(matches[0].1.clone())
    } else if matches.len() > 1 {
        // Installed themes may retain a stale folder URL while several stock
        // folders carry byte-identical copies of the same asset. Such copies
        // are interchangeable; differing bytes remain ambiguous and are refused.
        let first = matches[0].1;
        if matches
            .iter()
            .skip(1)
            .all(|(_, path)| same_file_contents(first, path).unwrap_or(false))
        {
            Some(matches[0].1.clone())
        } else {
            None
        }
    } else {
        None
    }
}
/// Native Windows documents keep an old absolute URL alongside a portable asset
/// relationship. Prefer an existing exact path, then only an unambiguous nearby
/// managed asset with the same basename. Never search arbitrary user folders.
fn locate_linked(document: &Path, reference: &str) -> Option<PathBuf> {
    let parent = document.parent().unwrap_or(Path::new("."));
    let direct = if Path::new(reference).is_absolute() {
        PathBuf::from(reference)
    } else {
        parent.join(reference)
    };
    if direct.is_file() {
        return Some(direct);
    }
    let normalized = reference.replace('\\', "/");
    let name = normalized.rsplit('/').next()?;
    if name.is_empty() || matches!(name, "." | "..") {
        return None;
    }
    let mut matches = HashSet::new();
    for ancestor in parent.ancestors().take(5) {
        for candidate in [
            ancestor.join("Assets").join(name),
            ancestor.join("Media/Assets").join(name),
        ] {
            if candidate.is_file() {
                matches.insert(candidate);
            }
        }
    }
    if matches.len() == 1 {
        matches.into_iter().next()
    } else {
        None
    }
}
pub(crate) fn relink(r: &mut ImportReport, map: &HashMap<String, String>) {
    for p in &mut r.presentations {
        for s in &mut p.slides {
            for o in &mut s.objects {
                if let Some(ObjectFill::Image { path, .. }) = &mut o.fill {
                    if let Some(new) = resolve_asset(path, map) {
                        *path = new;
                    } else {
                        r.warnings.push(format!(
                            "Image fill asset could not be resolved unambiguously: {path}"
                        ));
                    }
                }
                if let ObjectContent::Image { path, .. } = &mut o.content {
                    if let Some(new) = resolve_asset(path, map) {
                        *path = new;
                    } else {
                        r.warnings.push(format!(
                            "Image asset could not be resolved unambiguously: {path}"
                        ));
                    }
                }
            }
            if let Some(media) = &mut s.media {
                if let Some(new) = resolve_asset(&media.path, map) {
                    media.path = new;
                } else {
                    r.warnings.push(format!(
                        "Media asset could not be resolved unambiguously: {}",
                        media.path
                    ));
                }
            }
        }
    }
}
pub fn import_path(path: &Path) -> Result<ImportReport> {
    Ok(import_impl(path, None, None)?.0)
}
fn playlist_entry_name(name: &str) -> bool {
    let normalized = name.to_lowercase();
    normalized.ends_with(".proplaylist")
        || (matches!(
            normalized.rsplit('/').next(),
            Some("library" | "media" | "audio")
        ) && (!normalized.contains('/') || normalized.rsplit('/').nth(1) == Some("playlists")))
}
fn copy_linked_assets(
    report: &mut ImportReport,
    document: &Path,
    staging: Option<&Path>,
    assets: &mut HashMap<String, String>,
) -> Result<()> {
    let mut references = HashSet::new();
    for p in report.presentations.iter().filter(|_| staging.is_some()) {
        for slide in &p.slides {
            for object in &slide.objects {
                if let Some(ObjectFill::Image { path, .. }) = &object.fill {
                    references.insert(path.clone());
                }
                if let ObjectContent::Image { path, .. } = &object.content {
                    references.insert(path.clone());
                }
            }
            if let Some(media) = &slide.media {
                references.insert(media.path.clone());
            }
        }
    }
    let mut native = vec![];
    for document in &report.native_playlists {
        crate::workspace::native_assets(document.root(), &mut native);
    }
    references.extend(native.iter().map(|m| m.path.clone()));
    if references.len() + 1 > MAX_ENTRIES {
        return Err(CompatError::UnsafeArchive(
            "too many linked native assets".into(),
        ));
    }
    let mut references = references.into_iter().collect::<Vec<_>>();
    references.sort();
    let mut total = report
        .native_documents
        .iter()
        .map(|d| d.original_bytes().len() as u64)
        .sum::<u64>()
        + report
            .native_playlists
            .iter()
            .map(|d| d.original_bytes().len() as u64)
            .sum::<u64>();
    for reference in references {
        let Some(source) = locate_linked(document, &reference) else {
            continue;
        };
        let original = native.iter().find(|m| m.path == reference);
        let Some(kind) = original
            .map(|m| m.kind.clone())
            .or_else(|| media_kind(&reference))
        else {
            continue;
        };
        let meta = fs::metadata(&source)?;
        total = total
            .checked_add(meta.len())
            .ok_or_else(|| CompatError::UnsafeArchive("linked asset size overflow".into()))?;
        if !meta.is_file() || meta.len() > MAX_MEDIA || total > MAX_ARCHIVE {
            return Err(CompatError::UnsafeArchive(
                "linked media exceeds import bounds".into(),
            ));
        }
        let media = if let Some(staging) = staging {
            extract_asset(
                staging,
                &reference,
                kind,
                fs::File::open(&source)?,
                meta.len(),
            )?
        } else {
            MediaAsset {
                markers: Vec::new(),
                presentation: Default::default(),
                id: new_id(),
                name: source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                path: source.to_string_lossy().into_owned(),
                kind,
                looping: false,
                muted: false,
            }
        };
        let media = if let Some(original) = original {
            MediaAsset {
                path: media.path,
                ..original.clone()
            }
        } else {
            media
        };
        assets.insert(
            reference.replace('\\', "/").to_lowercase(),
            media.path.clone(),
        );
        report.media.push(media);
    }
    Ok(())
}
/// Extracts verified media into a unique managed directory and relinks supported image/media objects.
/// The temporary directory is removed on any import failure; source files are never modified.
pub fn import_path_with_assets(path: &Path, assets_dir: &Path) -> Result<ImportReport> {
    if path.is_dir() {
        return crate::workspace::import_workspace_with_assets(path, assets_dir);
    }
    Ok(import_impl(path, Some(assets_dir), None)?.0)
}
/// A file inside a Documents workspace can be either raw protobuf or a ZIP
/// wrapper. Only the latter may extract local resources here. In particular
/// never follow arbitrary URLs in a raw document during directory migration.
pub(crate) fn import_impl(
    path: &Path,
    assets_dir: Option<&Path>,
    directory: Option<&mut crate::workspace::Directory>,
) -> Result<(ImportReport, bool)> {
    let in_workspace = directory.is_some();
    let mut input = fs::File::open(path)?;
    let len = input.metadata()?.len();
    if len > MAX_ARCHIVE + MAX_DOCUMENT as u64 {
        return Err(CompatError::UnsafeArchive(
            "input exceeds archive size limit".into(),
        ));
    }
    let mut magic = [0u8; 2];
    let zip = input.read(&mut magic)? == 2 && &magic == b"PK";
    input.rewind()?;
    let mut r = ImportReport::default();
    let staging = if let Some(dir) = assets_dir.filter(|_| zip || !in_workspace) {
        fs::create_dir_all(dir)?;
        Some(
            tempfile::Builder::new()
                .prefix("native-import-")
                .tempdir_in(dir)?,
        )
    } else {
        None
    };
    let mut assets = HashMap::new();
    if !zip {
        if len > MAX_DOCUMENT as u64 {
            return Err(CompatError::UnsafeArchive(
                "document exceeds 128 MiB".into(),
            ));
        }
        let mut bytes = Vec::new();
        input
            .take(MAX_DOCUMENT as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != len {
            return Err(CompatError::UnsafeArchive(
                "document changed during import".into(),
            ));
        }
        if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("pro") || s.eq_ignore_ascii_case("proTheme"))
            || crate::theme::is_theme(&bytes)
        {
            add_document(&mut r, &bytes, Some(path.to_string_lossy().into_owned()))?;
        } else if playlist_entry_name(
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default(),
        ) {
            let document = crate::ProPlaylistDocument::parse(&bytes)?;
            r.warnings.extend(document.warnings().iter().cloned());
            r.native_playlists.push(document);
        } else {
            return Err(CompatError::Unsupported(
                "unrecognized native document or older XML format".into(),
            ));
        }
        if !in_workspace {
            copy_linked_assets(
                &mut r,
                path,
                staging.as_ref().map(|s| s.path()),
                &mut assets,
            )?;
        }
    } else {
        let mut archive =
            zip::ZipArchive::new(std::io::BufReader::with_capacity(128 * 1024, input))?;
        if archive.len() > MAX_ENTRIES {
            return Err(CompatError::UnsafeArchive("more than 4096 entries".into()));
        }
        let mut total = 0u64;
        let mut metadata_bytes = 0_u64;
        let mut names = HashSet::new();
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if !safe_name(entry.name()) || entry.enclosed_name().is_none() {
                return Err(CompatError::UnsafeArchive(format!(
                    "invalid entry path: {}",
                    entry.name()
                )));
            }
            if !names.insert(entry.name().to_lowercase()) {
                return Err(CompatError::UnsafeArchive(
                    "duplicate or case-colliding entry paths".into(),
                ));
            }
            if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
                return Err(CompatError::UnsafeArchive("symlink entry".into()));
            }
            if media_kind(entry.name()).is_some() {
                if entry.size() > MAX_MEDIA
                    || (entry.size() > 128 * 1024 * 1024
                        && entry.size() > entry.compressed_size().saturating_mul(512))
                {
                    return Err(CompatError::UnsafeArchive(
                        "media exceeds 16 GiB or expansion ratio".into(),
                    ));
                }
            } else {
                metadata_bytes = metadata_bytes
                    .checked_add(entry.size())
                    .ok_or_else(|| CompatError::UnsafeArchive("metadata size overflow".into()))?;
                if entry.size() > MAX_DOCUMENT as u64 || metadata_bytes > MAX_METADATA {
                    return Err(CompatError::UnsafeArchive(
                        "native metadata exceeds limits".into(),
                    ));
                }
            }
            total = total
                .checked_add(entry.size())
                .ok_or_else(|| CompatError::UnsafeArchive("size overflow".into()))?;
            if total > MAX_ARCHIVE {
                return Err(CompatError::UnsafeArchive(
                    "expanded package exceeds 64 GiB".into(),
                ));
            }
        }
        if let Some(budget) = directory {
            budget.reserve_archive(archive.len(), total, metadata_bytes)?;
        }
        let mut remaining = 0;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let native = name.to_lowercase().ends_with(".pro")
                || name.to_lowercase().ends_with(".protheme")
                || name.rsplit('/').next() == Some("Theme");
            let playlist = !in_workspace && playlist_entry_name(&name);
            let kind = media_kind(&name);
            if native || playlist {
                let mut data = vec![];
                (&mut entry)
                    .take(MAX_DOCUMENT as u64 + 1)
                    .read_to_end(&mut data)?;
                if data.len() > MAX_DOCUMENT || data.len() as u64 != entry.size() {
                    return Err(CompatError::UnsafeArchive(
                        "actual entry size exceeds limit".into(),
                    ));
                }
                if native {
                    let source = if in_workspace {
                        path.to_string_lossy().into_owned()
                    } else {
                        name.clone()
                    };
                    add_document(&mut r, &data, Some(source))?;
                } else if playlist {
                    let document = crate::ProPlaylistDocument::parse(&data)?;
                    r.warnings.extend(document.warnings().iter().cloned());
                    r.native_playlists.push(document);
                }
            } else if let (Some(stage), Some(kind)) = (&staging, kind) {
                let size = entry.size();
                let media = extract_asset(stage.path(), &name, kind, &mut entry, size)?;
                assets.insert(name.to_lowercase(), media.path.clone());
                r.media.push(media);
            } else {
                remaining += 1;
            }
        }
        if in_workspace && r.native_documents.len() != 1 {
            return Err(CompatError::Unsupported(
                "Ожидался архив одной презентации или темы.".into(),
            ));
        }
        if in_workspace && remaining > 0 {
            r.warnings.push(format!(
                "«{}». Дополнительные файлы архива ({remaining}) сохранены в оригинале.",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
        } else if remaining > 0 {
            r.warnings.push(if staging.is_none(){format!("{remaining} package entries remain in the source archive; asset relinking requires managed import. Keep the original package.")}else{format!("{remaining} unsupported entries remain in the original package. Keep the original package.")});
        }
    }
    if staging.is_some() {
        relink(&mut r, &assets);
    }
    for document in r.native_playlists.clone() {
        crate::workspace::project(document.root(), "", &mut r, &assets)?;
        crate::workspace::project_collections(
            document.root(),
            document.kind,
            None,
            &mut r,
            &assets,
        )?;
    }
    if !r.native_playlists.is_empty() {
        r.warnings.push("Native playlist tree and original bytes are retained separately. The application projection preserves visible section headers and supported item order; unresolved presentation/media links, hidden items and unsupported actions are reported. Original native trees remain available for conservative editing.".into());
    }
    if r.presentations.is_empty() && r.native_playlists.is_empty() {
        return Err(CompatError::Unsupported(
            "package contains no supported native presentations, themes or playlists".into(),
        ));
    }
    presenter_core::Workspace {
        presentations: r.presentations.clone(),
        playlists: r.playlists.clone(),
        media: r.media.clone(),
        ..Default::default()
    }
    .validate()
    .map_err(CompatError::Malformed)?;
    if let Some(dir) = staging {
        let _ = dir.keep();
    }
    Ok((r, zip))
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn rejects_traversal_and_absolute_names() {
        for n in [
            "../bad.pro",
            "/bad.pro",
            "C:/bad.pro",
            "a\\..\\bad.pro",
            "a/../b.pro",
            "a/./b.pro",
            "a\0b.pro",
        ] {
            assert!(!safe_name(n), "{n}");
        }
        assert!(safe_name("Presentations/Песня.pro"));
    }
    #[test]
    fn actual_zip_path_guard() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("bad.proBundle");
        let f = fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        w.start_file("../bad.pro", zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(b"fake").unwrap();
        w.finish().unwrap();
        assert!(matches!(
            import_path(&path),
            Err(CompatError::UnsafeArchive(_))
        ));
    }
    #[test]
    fn reads_native_package() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("song.proBundle");
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let raw = crate::export_presentation(&p).unwrap();
        let f = fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        w.start_file(
            "Presentations/song.pro",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        w.write_all(&raw).unwrap();
        w.start_file(
            "Media/background.mp4",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        w.write_all(b"placeholder").unwrap();
        w.finish().unwrap();
        let r = import_path(&path).unwrap();
        assert_eq!(r.presentations[0].name, p.name);
        assert_eq!(r.native_documents[0].original_bytes(), raw);
        assert!(r.warnings.iter().any(|w| w.contains("asset relinking")));
    }
    #[test]
    fn imports_extensionless_theme_and_relinks_windows_assets() {
        let dir = tempfile::tempdir().unwrap();
        let theme_dir = dir.path().join("Themes/Example");
        fs::create_dir_all(theme_dir.join("Assets")).unwrap();
        fs::write(theme_dir.join("Assets/logo.png"), b"private test image").unwrap();
        let mut p = presenter_core::Workspace::demo().presentations.remove(0);
        p.slides[0].objects.push(presenter_core::SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            id: new_id(),
            name: "Logo".into(),
            rect: Default::default(),
            rotation: 0.,
            visible: true,
            fill: None,
            content: ObjectContent::Image {
                path: r"C:\Users\operator\Documents\ProPresenter\Themes\Example\Assets\logo.png"
                    .into(),
                opacity: 1.,
            },
        });
        let raw = crate::export_theme(&p).unwrap();
        fs::write(theme_dir.join("Theme"), &raw).unwrap();
        let managed = dir.path().join("managed");
        let report = import_path_with_assets(&theme_dir.join("Theme"), &managed).unwrap();
        assert_eq!(report.presentations[0].name, "Example");
        assert_eq!(report.native_documents[0].kind(), crate::NativeKind::Theme);
        assert_eq!(report.media.len(), 1);
        let image = report.presentations[0].slides[0].objects.last().unwrap();
        let ObjectContent::Image { path, .. } = &image.content else {
            panic!()
        };
        assert!(Path::new(path).starts_with(managed));
        assert_eq!(fs::read(path).unwrap(), b"private test image");
        let exported = report.native_documents[0]
            .export(&report.presentations[0])
            .unwrap();
        let p = ProDocument::parse_theme(&exported, "Example")
            .unwrap()
            .presentation();
        assert_eq!(p.slides[0].objects.last().unwrap().content, image.content);
    }
    #[test]
    fn windows_basename_relink_refuses_ambiguous_assets() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("Themes/Example");
        fs::create_dir_all(t.join("Assets")).unwrap();
        fs::create_dir_all(d.path().join("Media/Assets")).unwrap();
        fs::write(t.join("Assets/image.png"), b"one").unwrap();
        fs::write(d.path().join("Media/Assets/image.png"), b"two").unwrap();
        assert!(locate_linked(&t.join("Theme"), r"C:\missing\image.png").is_none());
    }
    fn raw_playlist_pair() -> Vec<u8> {
        use crate::wire::Message;
        let media = MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: "media-one".into(),
            name: "One".into(),
            path: "Media/one.png".into(),
            kind: MediaKind::Image,
            looping: false,
            muted: false,
        };
        let mut root = Message::parse(&crate::playlist::tests::document(&media)).unwrap();
        root.push(999, 2, vec![255, 0, 13]);
        let mut node = root.child(3).unwrap();
        let mut children = node.child(12).unwrap();
        let mut child = children.child(1).unwrap();
        let mut items = child.child(13).unwrap();
        let mut item = items.child(1).unwrap();
        item.set_child(1, &crate::uuid("item-two"));
        item.set_text(2, "Second");
        let mut cue = item.child(5).unwrap();
        cue.set_child(1, &crate::uuid("item-two"));
        cue.clear(10);
        let second = MediaAsset {
            id: "media-two".into(),
            path: "Media/two.png".into(),
            ..media
        };
        cue.push(10, 2, crate::native_media::new_action(&second).encode());
        item.set_child(5, &cue);
        items.push(1, 2, item.encode());
        // Use the actual relative-path storage alternative for both media URLs.
        for index in 0..2 {
            let mut item =
                crate::wire::Message::parse(&items.all(1).nth(index).unwrap().value).unwrap();
            let mut cue = item.child(5).unwrap();
            let mut action =
                crate::wire::Message::parse(&cue.all(10).next().unwrap().value).unwrap();
            let mut mt = action.child(20).unwrap();
            let mut media = mt.child(5).unwrap();
            let mut url = media.child(2).unwrap();
            let path = crate::native_media::url_path(&url);
            url.clear(1);
            url.set_text(2, &path);
            media.set_child(2, &url);
            mt.set_child(5, &media);
            action.set_child(20, &mt);
            cue.replace_occurrence(10, 0, action.encode()).unwrap();
            item.set_child(5, &cue);
            items.replace_occurrence(1, index, item.encode()).unwrap();
        }
        child.set_child(13, &items);
        children.set_child(1, &child);
        node.set_child(12, &children);
        root.set_child(3, &node);
        root.encode()
    }
    #[test]
    fn raw_playlist_import_preserves_order_original_bytes_and_relative_media() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Media")).unwrap();
        fs::write(d.path().join("Media/one.png"), b"first").unwrap();
        fs::write(d.path().join("Media/two.png"), b"second").unwrap();
        let raw = raw_playlist_pair();
        let path = d.path().join("Sunday.proPlaylist");
        fs::write(&path, &raw).unwrap();
        let report = import_path_with_assets(&path, &d.path().join("managed")).unwrap();
        assert_eq!(report.native_playlists.len(), 1);
        assert_eq!(report.native_playlists[0].original_bytes(), raw);
        assert_eq!(
            report.playlists[0].presentation_ids,
            vec!["item-id", "item-two"]
        );
        assert_eq!(report.media.len(), 2);
        for (p, expected) in report
            .presentations
            .iter()
            .zip([b"first".as_slice(), b"second"])
        {
            let media = p.slides[0].media.as_ref().unwrap();
            assert!(Path::new(&media.path).starts_with(d.path().join("managed")));
            assert_eq!(fs::read(&media.path).unwrap(), expected);
        }
    }
    #[test]
    fn extensionless_empty_library_preserves_source_without_presentations() {
        let d = tempfile::tempdir().unwrap();
        let mut root = crate::wire::Message::default();
        root.set_uint(2, 1);
        let mut node = crate::wire::Message::default();
        node.set_child(1, &crate::uuid("root"));
        node.set_uint(3, 4);
        root.set_child(3, &node);
        root.push(900, 2, vec![255, 0, 1]);
        let raw = root.encode();
        let path = d.path().join("Library");
        fs::write(&path, &raw).unwrap();
        let report = import_path_with_assets(&path, &d.path().join("managed")).unwrap();
        assert!(report.presentations.is_empty());
        assert!(report.playlists.is_empty());
        assert_eq!(report.native_playlists[0].original_bytes(), raw);
    }
    #[test]
    fn zip_playlist_entries_are_projected_after_all_assets_and_documents() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("Sunday.proPlaylist");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        // Playlist precedes its assets deliberately; order in ZIP is irrelevant.
        for (name, data) in [
            ("Playlists/Media", raw_playlist_pair()),
            ("Media/two.png", b"second".to_vec()),
            ("Media/one.png", b"first".to_vec()),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&data).unwrap();
        }
        writer.finish().unwrap();
        let report = import_path_with_assets(&path, &d.path().join("managed")).unwrap();
        assert_eq!(
            report.playlists[0].presentation_ids,
            vec!["item-id", "item-two"]
        );
        assert_eq!(report.presentations.len(), 2);
        assert_eq!(report.native_playlists.len(), 1);
    }
    #[test]
    fn malformed_zip_playlist_after_asset_extraction_rolls_back_all_staging() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("bad.proPlaylist");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, data) in [
            ("Media/one.png", b"first".as_slice()),
            ("Playlists/Library", b"malformed"),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
        let managed = d.path().join("managed");
        assert!(import_path_with_assets(&path, &managed).is_err());
        assert_eq!(fs::read_dir(managed).unwrap().count(), 0);
    }
    #[test]
    fn zip_playlist_presentation_links_resolve_after_later_native_entries() {
        use crate::wire::Message;
        let p = presenter_core::Workspace::demo().presentations.remove(0);
        let mut root = Message::parse(&raw_playlist_pair()).unwrap();
        root.set_uint(2, 1);
        let mut node = root.child(3).unwrap();
        let mut children = node.child(12).unwrap();
        let mut child = children.child(1).unwrap();
        let mut items = child.child(13).unwrap();
        for (i, path) in ["Presentations/song.pro", "missing.pro"]
            .into_iter()
            .enumerate()
        {
            let mut item = Message::parse(&items.all(1).nth(i).unwrap().value).unwrap();
            item.clear(5);
            let mut presentation = Message::default();
            let mut url = Message::default();
            url.set_text(2, path);
            presentation.set_child(1, &url);
            item.set_child(4, &presentation);
            items.replace_occurrence(1, i, item.encode()).unwrap();
        }
        child.set_child(13, &items);
        children.set_child(1, &child);
        node.set_child(12, &children);
        root.set_child(3, &node);
        let raw = root.encode();
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("event.proPlaylist");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, data) in [
            ("Playlists/Sunday.proPlaylist", raw.clone()),
            (
                "Presentations/song.pro",
                crate::export_presentation(&p).unwrap(),
            ),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&data).unwrap();
        }
        writer.finish().unwrap();
        let report = import_path_with_assets(&path, &d.path().join("managed")).unwrap();
        assert_eq!(report.presentations.len(), 1);
        assert_eq!(report.playlists[0].presentation_ids, vec![p.id]);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("could not be resolved"))
        );
        assert_eq!(report.native_playlists[0].original_bytes(), raw);
    }
    #[test]
    fn conflicting_playlist_media_ids_refuse_instead_of_pointing_at_wrong_image() {
        use crate::wire::Message;
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Media")).unwrap();
        fs::write(d.path().join("Media/one.png"), b"first").unwrap();
        fs::write(d.path().join("Media/two.png"), b"second").unwrap();
        let mut root = Message::parse(&raw_playlist_pair()).unwrap();
        let mut node = root.child(3).unwrap();
        let mut children = node.child(12).unwrap();
        let mut child = children.child(1).unwrap();
        let mut items = child.child(13).unwrap();
        let mut second = Message::parse(&items.all(1).nth(1).unwrap().value).unwrap();
        second.set_child(1, &crate::uuid("item-id"));
        items.replace_occurrence(1, 1, second.encode()).unwrap();
        child.set_child(13, &items);
        children.set_child(1, &child);
        node.set_child(12, &children);
        root.set_child(3, &node);
        let path = d.path().join("Sunday.proPlaylist");
        fs::write(&path, root.encode()).unwrap();
        let managed = d.path().join("managed");
        assert!(import_path_with_assets(&path, &managed).is_err());
        assert_eq!(fs::read_dir(managed).unwrap().count(), 0);
    }
    #[test]
    #[ignore = "requires the user's private copied Windows workspace"]
    fn supplied_extensionless_playlists_import_independently_with_real_media() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter/Playlists");
        for (name, presentations, playlists, media) in [("Library", 0, 2, 0), ("Media", 10, 2, 10)]
        {
            let d = tempfile::tempdir().unwrap();
            let source = root.join(name);
            let report = import_path_with_assets(&source, d.path()).unwrap();
            assert_eq!(report.presentations.len(), presentations);
            assert_eq!(report.playlists.len(), playlists);
            assert_eq!(report.media.len(), media);
            assert_eq!(
                report.native_playlists[0].original_bytes(),
                fs::read(source).unwrap()
            );
            assert!(report.media.iter().all(|m| Path::new(&m.path).is_file()));
            assert_eq!(
                report
                    .playlists
                    .iter()
                    .map(|p| p.presentation_ids.len())
                    .sum::<usize>(),
                presentations
            );
        }
    }
}
