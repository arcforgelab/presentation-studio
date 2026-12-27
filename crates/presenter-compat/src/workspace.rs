//! Bounded import of the Documents/ProPresenter directory, including extensionless files.
use crate::{
    CompatError, ImportReport, NativePlaylistNode, ProPlaylistDocument, Result, archive,
    wire::Message,
};
use presenter_core::{
    MediaAsset, MediaCollection, MediaCollectionKind, MediaKind, Playlist, PlaylistSection,
    Presentation, Slide, new_id,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// Only paths copied from the explicitly selected roots may be used for playback.
/// Keep this index until Stage/Props and the rest of the profile are imported.
#[derive(Default)]
pub struct MediaIndex {
    paths: HashMap<String, String>,
    managed: HashSet<String>,
}

impl MediaIndex {
    pub fn resolve(&self, path: &str) -> Option<String> {
        if self.managed.contains(path) {
            Some(path.to_owned())
        } else {
            archive::resolve_asset(path, &self.paths)
        }
    }
}

/// Additional state needed for whole-profile migration. Native documents and
/// playlist trees are in report. Other source bytes have relative paths only.
#[derive(Default)]
pub struct WorkspaceMigration {
    pub report: ImportReport,
    pub library_directories: Vec<PathBuf>,
    pub originals: Vec<(PathBuf, Vec<u8>)>,
    pub playlist_templates: Vec<Playlist>,
    pub media_index: MediaIndex,
}

const MAX_DIRECTORY_ENTRIES: usize = 65_536;

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions and other reparse points can redirect traversal even
        // when Rust's FileType::is_symlink() would return false.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

#[derive(Default)]
pub(crate) struct Directory {
    files: Vec<PathBuf>,
    libraries: Vec<PathBuf>,
    bytes: u64,
    entries: usize,
    metadata_bytes: u64,
}
impl Directory {
    // Charge the original wrapper (preserved in the profile) and its expanded
    // members. Reserve across all archives before extracting each archive.
    pub(crate) fn reserve_archive(
        &mut self,
        entries: usize,
        bytes: u64,
        metadata: u64,
    ) -> Result<()> {
        self.entries = self.entries.saturating_add(entries);
        self.bytes = self.bytes.saturating_add(bytes);
        self.metadata_bytes = self.metadata_bytes.saturating_add(metadata);
        if self.entries > MAX_DIRECTORY_ENTRIES
            || self.bytes > archive::MAX_ARCHIVE
            || self.metadata_bytes > 512 * 1024 * 1024
        {
            return Err(CompatError::UnsafeArchive(
                "Папка вместе с распакованными архивами превышает лимит файлов или размера.".into(),
            ));
        }
        Ok(())
    }

    fn collect(&mut self, root: &Path, path: &Path, depth: usize, media_only: bool) -> Result<()> {
        self.entries += 1;
        if depth > 32 || self.entries > MAX_DIRECTORY_ENTRIES {
            return Err(CompatError::UnsafeArchive(
                "workspace exceeds 32 levels or 65536 directory entries".into(),
            ));
        }
        let meta = fs::symlink_metadata(path)?;
        if linked(&meta) {
            return Err(CompatError::UnsafeArchive(format!(
                "Ссылка или точка повторной обработки в выбранной папке «{}». Используйте обычную локальную копию.",
                path.display()
            )));
        }
        if meta.is_dir() {
            if !media_only
                && let Ok(relative) = path.strip_prefix(root.join("Libraries"))
                && !relative.as_os_str().is_empty()
            {
                self.libraries.push(relative.to_owned());
            }
            let mut children = fs::read_dir(path)?
                .take(MAX_DIRECTORY_ENTRIES + 1 - self.entries)
                .map(|e| e.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
            children.sort();
            for child in children {
                self.collect(root, &child, depth + 1, media_only)?;
            }
        } else if meta.is_file() {
            let is_media = archive::media_kind(&path.to_string_lossy()).is_some();
            if media_only && !is_media {
                return Ok(());
            }
            self.bytes = self.bytes.saturating_add(meta.len());
            let limit = if is_media {
                archive::MAX_MEDIA
            } else {
                self.metadata_bytes = self.metadata_bytes.saturating_add(meta.len());
                crate::MAX_DOCUMENT as u64
            };
            if meta.len() > limit || self.bytes > archive::MAX_ARCHIVE {
                return Err(CompatError::UnsafeArchive(
                    "workspace exceeds 128 MiB per document, 16 GiB per media file or 64 GiB total"
                        .into(),
                ));
            }
            if self.metadata_bytes > 512 * 1024 * 1024 {
                return Err(CompatError::UnsafeArchive(
                    "metadata exceeds 512 MiB".into(),
                ));
            }
            self.files.push(path.to_path_buf());
        } else {
            return Err(CompatError::UnsafeArchive(
                "workspace contains a special file".into(),
            ));
        }
        Ok(())
    }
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
/// A Windows library may contain "Song.pro" in several folders. Prefer a
/// matching library-relative suffix and never let iteration order resolve ties.
#[derive(Default)]
struct PresentationIndex(HashMap<String, Vec<(String, String)>>);

impl PresentationIndex {
    fn new(presentations: &[Presentation]) -> Self {
        let mut paths = Self::default();
        for presentation in presentations {
            if let Some(path) = &presentation.source_path {
                paths.0.entry(basename(path)).or_default().push((
                    path.replace('\\', "/").to_lowercase(),
                    presentation.id.clone(),
                ));
            }
        }
        paths
    }

    fn resolve(&self, reference: &str) -> Option<String> {
        let candidates = self.0.get(&basename(reference))?;
        let key = reference.replace('\\', "/").to_lowercase();
        let mut longest = 0;
        let mut selected = None;
        for (source, id) in candidates {
            let shared = source
                .rsplit('/')
                .zip(key.rsplit('/'))
                .take_while(|(a, b)| a == b)
                .count();
            if shared > longest {
                longest = shared;
                selected = Some(id.clone());
            } else if shared == longest {
                selected = None;
            }
        }
        selected
    }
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
    let presentations = PresentationIndex::new(&r.presentations);
    project_with_index(node, prefix, r, asset_paths, &presentations)
}

fn project_with_index(
    node: &NativePlaylistNode,
    prefix: &str,
    r: &mut ImportReport,
    asset_paths: &HashMap<String, String>,
    presentations: &PresentationIndex,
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
                if let Some(id) = presentations.resolve(reference) {
                    playlist.presentation_ids.push(id);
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
                        copyright: Default::default(),
                        announcement: false,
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
            } else if item.placeholder {
                // A blank placeholder is an editable Studio presentation as in
                // the operator's "New Placeholder" command. Never run actions
                // or fetch linked services while importing its native data.
                let mut slide = Slide::text(&item.name, "", "");
                slide.objects.clear();
                let id = new_id();
                r.presentations.push(Presentation {
                    copyright: Default::default(),
                    announcement: false,
                    id: id.clone(),
                    name: item.name.clone(),
                    category: "Placeholder".into(),
                    slides: vec![slide],
                    arrangements: vec![],
                    selected_arrangement: None,
                    source_path: None,
                });
                playlist.presentation_ids.push(id);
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
        project_with_index(child, &name, r, asset_paths, presentations)?;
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
        folder: matches!(node.kind, 2 | 4),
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
    Ok(import_directory(root, assets_dir, None, false)?.report)
}

/// Import the selected Documents folder, retaining empty libraries, playlist
/// templates and original metadata. An optional second root supplies media only.
/// Configuration-only workspaces are allowed. Unknown links never cause file I/O
/// outside the selected directories.
pub fn import_workspace_for_migration(
    root: &Path,
    assets_dir: &Path,
    extra_media: Option<&Path>,
) -> Result<WorkspaceMigration> {
    import_directory(root, assets_dir, extra_media, true)
}

fn parse_templates(bytes: &[u8], warnings: &mut Vec<String>) -> Result<Vec<NativePlaylistNode>> {
    let mut document = Message::parse(bytes)?;
    // Some exports save a single PlaylistTemplate.Template per file. Its
    // field 1 is a human-readable name, whereas the collection wraps each
    // entry in a message starting with the 0x0a tag.
    let name = document.text(1);
    if document.all(1).count() == 1 && !name.is_empty() && !name.chars().any(char::is_control) {
        document = Message::default();
        document.push(1, 2, bytes.to_vec());
    }
    let mut templates = vec![];
    let mut count = 0;
    for field in document.all(1) {
        let template = Message::parse(&field.value)?;
        let name = template.text(1);
        if name.trim().is_empty() || templates.len() >= 4096 {
            return Err(CompatError::Malformed(
                "invalid playlist template name or count".into(),
            ));
        }
        let mut items = vec![];
        for field in template.all(2) {
            count += 1;
            if count > 65536 {
                return Err(CompatError::Malformed(
                    "playlist template item limit".into(),
                ));
            }
            let mut item = Message::parse(&field.value)?;
            // Templates are prototypes. Header/item UUIDs may not be assigned
            // until a playlist is created from the template.
            if item.child(1)?.text(1).is_empty() {
                item.set_child(1, &crate::uuid(&new_id()));
            }
            items.push(crate::playlist::parse_item(&item, warnings)?);
        }
        templates.push(NativePlaylistNode {
            id: new_id(),
            name,
            kind: 1,
            items,
            children: vec![],
        });
    }
    if templates.is_empty() && !bytes.is_empty() {
        return Err(CompatError::Malformed("not a PlaylistTemplate".into()));
    }
    Ok(templates)
}

fn import_directory(
    root: &Path,
    assets_dir: &Path,
    extra_media: Option<&Path>,
    migration: bool,
) -> Result<WorkspaceMigration> {
    if !root.is_dir() {
        return Err(CompatError::Unsupported(
            "workspace source must be a directory".into(),
        ));
    }
    let mut directory = Directory::default();
    directory.collect(root, root, 0, false)?;
    let source_files = directory.files.len();
    if let Some(extra) = extra_media {
        let source = root.canonicalize()?;
        let additional = extra.canonicalize()?;
        if !extra.is_dir() || source.starts_with(&additional) || additional.starts_with(&source) {
            return Err(CompatError::Unsupported(
                "Дополнительные медиа должны находиться в отдельной папке вне ProPresenter.".into(),
            ));
        }
        directory.collect(extra, extra, 0, true)?;
    }
    let files = std::mem::take(&mut directory.files);
    let mut originals = Vec::new();
    let mut templates = Vec::new();
    fs::create_dir_all(assets_dir)?;
    let staging = tempfile::Builder::new()
        .prefix("native-workspace-")
        .tempdir_in(assets_dir)?;
    let mut report = ImportReport::default();
    let mut ids = HashMap::<String, usize>::new();
    for path in &files[..source_files] {
        let relative = path.strip_prefix(root).unwrap();
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if migration && relative == Path::new("Libraries/LibraryData") {
            originals.push((relative.to_owned(), read_bounded(path)?));
        } else if migration
            && relative.starts_with("Playlists/Templates")
            && !name.starts_with('.')
            && name != "Thumbs.db"
            && !matches!(
                ext.to_ascii_lowercase().as_str(),
                "ttf" | "otf" | "ttc" | "otc"
            )
            && archive::media_kind(name).is_none()
        {
            let bytes = read_bounded(path)?;
            match parse_templates(&bytes, &mut report.warnings) {
                Ok(values) => templates.extend(values),
                Err(e) => report.warnings.push(format!(
                    "Не удалось прочитать шаблоны «{}». Сохранён оригинал ({e}).",
                    relative.display()
                )),
            }
            originals.push((relative.to_owned(), bytes));
        } else if name == "Theme"
            || ext.eq_ignore_ascii_case("pro")
            || ext.eq_ignore_ascii_case("proTheme")
        {
            let (imported, wrapped) =
                match archive::import_impl(path, Some(staging.path()), Some(&mut directory)) {
                    Ok(import) => import,
                    Err(
                        e @ (CompatError::Malformed(_)
                        | CompatError::Unsupported(_)
                        | CompatError::Zip(_)),
                    ) if migration => {
                        report.warnings.push(format!(
                            "Не удалось преобразовать «{}». Сохранён оригинал ({e}).",
                            relative.display()
                        ));
                        originals.push((relative.to_owned(), read_bounded(path)?));
                        continue;
                    }
                    Err(error) => return Err(error),
                };
            if wrapped && migration {
                originals.push((relative.to_owned(), read_bounded(path)?));
            }
            for (mut doc, mut p) in imported
                .native_documents
                .into_iter()
                .zip(imported.presentations)
            {
                if let Some(&index) = ids.get(&p.id) {
                    let identical =
                        report.native_documents[index].original_bytes() == doc.original_bytes();
                    if !migration && identical {
                        report.warnings.push(format!(
                            "Identical native document '{}' was coalesced with its duplicate.",
                            p.name
                        ));
                        continue;
                    }
                    if doc.kind() == crate::NativeKind::Theme {
                        let hash = relative
                            .to_string_lossy()
                            .as_bytes()
                            .iter()
                            .fold(0xcbf29ce484222325u64, |h, b| {
                                (h ^ *b as u64).wrapping_mul(0x100000001b3)
                            });
                        p.id = format!("{}-folder-{hash:016x}", p.id);
                        doc.presentation.id = p.id.clone();
                        report.warnings.push(format!("Theme '{}' shares a template slide UUID with another theme; its source folder identity is retained separately.",p.name));
                    } else if migration {
                        // The same native document may have editable copies in
                        // multiple libraries. Preserve the exact second original,
                        // plus a detached working copy with independent identities.
                        if !wrapped {
                            originals.push((relative.to_owned(), doc.original_bytes().to_owned()));
                        }
                        doc = doc.independent_copy(&p.name)?;
                        let detached = doc.presentation();
                        p.id = detached.id;
                        for (slide, local) in p.slides.iter_mut().zip(detached.slides) {
                            slide.id = local.id;
                        }
                        report.warnings.push(format!("У «{}» повторялся идентификатор. Создана независимая копия, сохранён исходный файл.", relative.display()));
                    } else {
                        return Err(CompatError::Unsupported(format!(
                            "conflicting native document identity: {}",
                            p.id
                        )));
                    }
                }
                ids.insert(p.id.clone(), report.native_documents.len());
                report.presentations.push(p);
                report.native_documents.push(doc);
            }
            report.warnings.extend(imported.warnings);
            report.media.extend(imported.media);
        } else if (path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            == Some("Playlists")
            && ["Library", "Media", "Audio"].contains(&name))
            || ext.eq_ignore_ascii_case("proPlaylist")
        {
            let bytes = read_bounded(path)?;
            match ProPlaylistDocument::parse(&bytes) {
                Ok(document) => {
                    report.warnings.extend(document.warnings().iter().cloned());
                    report.native_playlists.push(document);
                }
                Err(e) if migration => {
                    report.warnings.push(format!(
                        "Не удалось преобразовать плейлист «{}». Сохранён оригинал ({e}).",
                        relative.display()
                    ));
                    originals.push((relative.to_owned(), bytes));
                }
                Err(e) => return Err(e),
            }
        } else if migration && ext.eq_ignore_ascii_case("pro6") {
            report.warnings.push(format!("Старая презентация «{}» сохранена в исходном формате. Для показа пересохраните её в .pro.", relative.display()));
            originals.push((relative.to_owned(), read_bounded(path)?));
        } else if migration
            && ["Libraries", "Playlists", "Themes"]
                .iter()
                .any(|dir| relative.starts_with(dir))
            && !name.starts_with('.')
            && !matches!(name, "Thumbs.db" | "desktop.ini")
            && !(relative.starts_with("Themes")
                && matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "ttc" | "otc"
                ))
            && archive::media_kind(name).is_none()
        {
            report.warnings.push(format!(
                "Файл «{}» пропущен. Формат не поддерживается, сохраните исходную папку.",
                relative.display()
            ));
        }
    }
    let mut native_media = vec![];
    for document in &report.native_playlists {
        native_assets(document.root(), &mut native_media);
    }
    for template in &templates {
        native_assets(template, &mut native_media);
    }
    // A wrapper has already resolved its own media. Avoid rebinding it to a
    // similarly named file from another wrapper or the enclosing directory.
    let mut paths = HashMap::new();
    let mut used_ids = HashSet::new();
    for asset in &report.media {
        paths.insert(
            asset.path.replace('\\', "/").to_lowercase(),
            asset.path.clone(),
        );
        used_ids.insert(asset.id.clone());
    }
    let mut native_by_basename: HashMap<String, Vec<MediaAsset>> = HashMap::new();
    for media in native_media {
        native_by_basename
            .entry(basename(&media.path))
            .or_default()
            .push(media);
    }
    let mut file_counts = HashMap::new();
    for path in &files {
        *file_counts
            .entry(basename(&path.to_string_lossy()))
            .or_insert(0usize) += 1;
    }
    for (i, path) in files.iter().enumerate() {
        let relative = if i < source_files {
            path.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        } else {
            path.to_string_lossy().replace('\\', "/")
        };
        if let Some(kind) = archive::media_kind(&relative) {
            let file = fs::File::open(path)?;
            let size = file.metadata()?.len();
            let mut asset = archive::extract_asset(staging.path(), &relative, kind, file, size)?;
            if paths
                .insert(relative.to_lowercase(), asset.path.clone())
                .is_some()
            {
                return Err(CompatError::UnsafeArchive(
                    "case-colliding media paths".into(),
                ));
            }
            let key = basename(&relative);
            if file_counts[&key] == 1
                && let Some([native]) = native_by_basename.get(&key).map(Vec::as_slice)
            {
                asset = MediaAsset {
                    path: asset.path,
                    ..native.clone()
                };
            }
            if !used_ids.insert(asset.id.clone()) {
                return Err(CompatError::Unsupported(
                    "conflicting media identity in native workspace".into(),
                ));
            }
            report.media.push(asset);
        }
    }
    archive::relink(&mut report, &paths);
    let presentations = PresentationIndex::new(&report.presentations);
    let playlists = std::mem::take(&mut report.native_playlists);
    for document in &playlists {
        project_with_index(document.root(), "", &mut report, &paths, &presentations)?;
        project_collections(document.root(), document.kind, None, &mut report, &paths)?;
    }
    report.native_playlists = playlists;
    let first_template = report.playlists.len();
    for template in &templates {
        project_with_index(template, "", &mut report, &paths, &presentations)?;
    }
    let playlist_templates = report.playlists.split_off(first_template);
    if !migration
        && report.presentations.is_empty()
        && report.playlists.is_empty()
        && report.media.is_empty()
    {
        return Err(CompatError::Unsupported(
            "directory contains no supported native workspace content".into(),
        ));
    }
    if !report.native_playlists.is_empty() {
        report.warnings.push("Imported native workspace: flat playlists preserve supported item order; full native playlist editing/export, smart folders, header actions, Planning Center and other cue actions remain unsupported. Original playlist bytes are provided separately for source backup.".into());
    }
    let mut managed = HashSet::new();
    report.media.retain(|m| managed.insert(m.path.clone()));
    let _ = staging.keep();
    Ok(WorkspaceMigration {
        report,
        library_directories: directory.libraries,
        originals,
        playlist_templates,
        media_index: MediaIndex { paths, managed },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::ObjectFill;
    use std::io::Write;

    #[test]
    fn wrapped_documents_keep_their_own_assets_and_never_read_raw_external_links() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("source");
        let managed = temp.path().join("managed");
        let outside = temp.path().join("private.png");
        fs::write(&outside, b"outside").unwrap();
        let mut docs = presenter_core::Workspace::demo().presentations;
        for (i, path, member) in [
            (0, "Themes/Тема.proTheme", "Folder/Theme"),
            (1, "Libraries/A/Песня.pro", "presentation.pro"),
        ] {
            let p = &mut docs[i];
            p.slides[0].objects[0].fill = Some(ObjectFill::Image {
                path: "Assets/bg.png".into(),
                opacity: 1.,
            });
            let bytes = if i == 0 {
                crate::export_theme(p).unwrap()
            } else {
                crate::export_new(p).unwrap()
            };
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let mut zip = zip::ZipWriter::new(fs::File::create(&file).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(member, options).unwrap();
            zip.write_all(&bytes).unwrap();
            zip.start_file("Assets/bg.png", options).unwrap();
            zip.write_all(&[i as u8]).unwrap();
            zip.finish().unwrap();
        }
        let p = &mut docs[2];
        p.slides[0].objects[0].fill = Some(ObjectFill::Image {
            path: outside.to_string_lossy().into_owned(),
            opacity: 1.,
        });
        fs::write(root.join("raw.pro"), crate::export_new(p).unwrap()).unwrap();
        let imported = import_workspace_for_migration(&root, &managed, None).unwrap();
        assert_eq!(imported.report.presentations.len(), 3);
        assert_eq!(imported.report.media.len(), 2);
        assert_eq!(imported.originals.len(), 2);
        for (path, original) in imported.originals {
            assert_eq!(original, fs::read(root.join(path)).unwrap());
        }
        for p in imported.report.presentations {
            let Some(ObjectFill::Image { path, .. }) = &p.slides[0].objects[0].fill else {
                panic!()
            };
            if p.id == docs[2].id {
                assert!(imported.media_index.resolve(path).is_none());
            } else {
                assert!(Path::new(path).starts_with(&managed));
                assert_eq!(fs::read(path).unwrap(), [u8::from(p.category != "Theme")]);
                if p.category == "Theme" {
                    assert_eq!(p.name, "Тема");
                }
            }
        }
    }

    #[test]
    fn archive_expansion_is_charged_across_wrappers_and_the_directory() {
        for mut budget in [
            Directory {
                entries: MAX_DIRECTORY_ENTRIES - 1,
                ..Default::default()
            },
            Directory {
                bytes: archive::MAX_ARCHIVE - 1,
                ..Default::default()
            },
            Directory {
                metadata_bytes: 512 * 1024 * 1024 - 1,
                ..Default::default()
            },
        ] {
            budget.reserve_archive(1, 1, 1).unwrap();
            assert!(budget.reserve_archive(1, 1, 1).is_err());
        }
    }

    #[test]
    fn unrecognized_files_in_native_content_folders_are_reported() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("source");
        for dir in ["Themes", "Libraries", "Playlists"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("unknown.data"), b"unknown").unwrap();
        }
        let migrated =
            import_workspace_for_migration(&root, &temp.path().join("managed"), None).unwrap();
        assert_eq!(
            migrated
                .report
                .warnings
                .iter()
                .filter(|m| m.contains("unknown.data"))
                .count(),
            3
        );
    }
    #[test]
    fn individual_playlist_template_keeps_empty_headers_without_native_ids() {
        let mut header = Message::default();
        header.set_text(2, "Начало");
        header.set_child(3, &Message::default());
        let mut template = Message::default();
        template.set_text(1, "Воскресенье");
        template.set_child(2, &header);
        let lists = parse_templates(&template.encode(), &mut vec![]).unwrap();
        assert_eq!(lists[0].name, "Воскресенье");
        assert!(lists[0].items[0].header);
        assert!(!lists[0].items[0].id.is_empty());
    }
    #[test]
    fn playlist_references_prefer_the_library_and_never_guess_a_tied_basename() {
        let mut docs = presenter_core::Workspace::demo().presentations;
        docs[0].source_path = Some("Libraries/A/Песня.pro".into());
        docs[1].source_path = Some("Libraries/B/Песня.pro".into());
        let index = PresentationIndex::new(&docs);
        assert_eq!(
            index
                .resolve(r"C:\Documents\Libraries\B\ПЕСНЯ.pro")
                .as_ref(),
            Some(&docs[1].id)
        );
        assert!(index.resolve("Песня.pro").is_none());
        assert!(index.resolve("missing.pro").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn extra_media_does_not_follow_links_or_accept_overlapping_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let extra = tmp.path().join("extra");
        let assets = tmp.path().join("managed");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&extra).unwrap();
        assert!(import_workspace_for_migration(&source, &assets, Some(&source)).is_err());
        std::os::unix::fs::symlink(&source, extra.join("external")).unwrap();
        assert!(import_workspace_for_migration(&source, &assets, Some(&extra)).is_err());
        assert!(!assets.exists());
    }

    fn item(id: &str, name: &str) -> crate::NativePlaylistItem {
        crate::NativePlaylistItem {
            id: id.into(),
            name: name.into(),
            presentation_path: None,
            arrangement: None,
            media: vec![],
            header: false,
            header_color: None,
            placeholder: false,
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
            markers: Vec::new(),
            presentation: Default::default(),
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
            markers: Vec::new(),
            presentation: Default::default(),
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
