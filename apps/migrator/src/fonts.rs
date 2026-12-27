//! Embed only font files from selected roots, never install them into the OS.
use anyhow::{Context, Result, ensure};
use presenter_core::{
    MAX_FONT_BYTES, MAX_WORKSPACE_FONT_BYTES, MAX_WORKSPACE_FONTS, NativeSource, ObjectContent,
    RichText, Workspace, new_id,
};
use presenter_store::Store;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use swash::{FontDataRef, StringId, Style, TableProvider, tag_from_bytes};

fn texts(ws: &mut Workspace) -> impl Iterator<Item = &mut RichText> {
    ws.presentations
        .iter_mut()
        .flat_map(|p| &mut p.slides)
        .chain(ws.stage_layouts.iter_mut().map(|layout| &mut layout.slide))
        .flat_map(|s| &mut s.objects)
        .filter_map(|o| match &mut o.content {
            ObjectContent::Text { text } => Some(text),
            _ => None,
        })
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Face {
    family: String,
    bold: bool,
    italic: bool,
}
struct FileInfo {
    aliases: BTreeMap<String, Face>,
    restricted: bool,
    extension: &'static str,
}

/// Reject malformed directories and truncated tables before handing sfnt
/// bytes to a renderer or publishing them with a font extension.
fn outline_type(face: swash::FontRef<'_>) -> Option<bool> {
    let header = face.data.get(face.offset as usize..)?;
    let cff = match header.get(..4)? {
        b"OTTO" => true,
        b"\x00\x01\x00\x00" | b"true" => false,
        _ => return None,
    };
    let count = u16::from_be_bytes(header.get(4..6)?.try_into().ok()?) as usize;
    if !(1..=256).contains(&count) {
        return None;
    }
    for record in header.get(12..12 + count * 16)?.as_chunks::<16>().0 {
        let offset = u32::from_be_bytes(record[8..12].try_into().ok()?) as usize;
        let size = u32::from_be_bytes(record[12..].try_into().ok()?) as usize;
        face.data.get(offset..offset.checked_add(size)?)?;
    }
    let table = |tag: &[u8; 4]| face.table_by_tag(tag_from_bytes(tag));
    let head = table(b"head")?.get(..54)?;
    if &head[12..16] != b"\x5f\x0f\x3c\xf5"
        || table(b"maxp")?.get(4..6)? == [0, 0]
        || table(b"cmap")?.get(2..4)? == [0, 0]
        || table(b"hhea")?.len() < 36
        || table(b"hmtx")?.is_empty()
    {
        return None;
    }
    if cff {
        table(b"CFF ").or_else(|| table(b"CFF2"))?.get(..4)?;
    } else {
        table(b"glyf")?.first()?;
        table(b"loca")?.get(..4)?;
    }
    Some(cff)
}

fn inspect(bytes: &[u8]) -> Option<FileInfo> {
    let data = FontDataRef::new(bytes)?;
    if !(1..=64).contains(&data.len()) {
        return None;
    }
    let mut info = FileInfo {
        aliases: BTreeMap::new(),
        restricted: false,
        extension: if data.is_collection() { "ttc" } else { "ttf" },
    };
    for index in 0..data.len() {
        let face = data.get(index)?;
        if outline_type(face)? {
            info.extension = if data.is_collection() { "otc" } else { "otf" };
        }
        let names = face.localized_strings();
        let name = |id| {
            names
                .find_by_id(id, Some("en"))
                .or_else(|| names.find_by_id(id, None))
                .map(|s| s.chars().take(257).collect::<String>())
                .filter(|s| {
                    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
                })
        };
        // Fontique registers in-memory faces under their English typographic family.
        let family = name(StringId::TypographicFamily).or_else(|| name(StringId::Family))?;
        let family_face = Face {
            family: family.clone(),
            bold: false,
            italic: false,
        };
        let attributes = face.attributes();
        let styled = Face {
            family: family.clone(),
            bold: attributes.weight().0 >= 600,
            italic: attributes.style() != Style::Normal,
        };
        // A collection is preserved whole. A single restricted face excludes the file.
        let os2 = face.table_by_tag(tag_from_bytes(b"OS/2"))?;
        let flags = u16::from_be_bytes(os2.get(8..10)?.try_into().ok()?);
        info.restricted |= flags & (0x0002 | 0x0004 | 0x0200) != 0;
        for id in [StringId::Full, StringId::PostScript] {
            if let Some(alias) = name(id) {
                info.aliases.insert(key(&alias), styled.clone());
            }
        }
        for id in [StringId::Family, StringId::TypographicFamily] {
            if let Some(alias) = name(id) {
                info.aliases.insert(key(&alias), family_face.clone());
            }
            if let Some(alias) = names.find_by_id(id, Some("ru")) {
                let alias = alias.chars().take(257).collect::<String>();
                if !alias.trim().is_empty() && alias.len() <= 256 {
                    info.aliases.insert(key(&alias), family_face.clone());
                }
            }
        }
    }
    Some(info)
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn collect(dir: &Path, depth: usize, files: &mut Vec<PathBuf>, seen: &mut usize) -> Result<()> {
    ensure!(
        depth <= 16,
        "Вложенность папок со шрифтами превышает 16 уровней"
    );
    let meta = fs::symlink_metadata(dir)?;
    ensure!(
        meta.is_dir() && !linked(&meta),
        "Ожидалась папка шрифтов без ссылок"
    );
    for entry in fs::read_dir(dir)? {
        *seen += 1;
        ensure!(*seen <= 65536, "Слишком много файлов в папке шрифтов");
        let entry = entry?;
        let kind = entry.metadata()?;
        if linked(&kind) {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            collect(&path, depth + 1, files, seen)?;
        } else if kind.is_file()
            && path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                matches!(
                    s.to_ascii_lowercase().as_str(),
                    "otf" | "ttf" | "ttc" | "otc"
                )
            })
        {
            files.push(path);
        }
    }
    Ok(())
}

/// Sidecar copies for older Studio builds. Source names, IDs, paths and
/// extensions in a package are untrusted and never become output paths.
pub fn extract(ws: &Workspace, store: &Store) -> Result<()> {
    if ws.font_sources().next().is_none() {
        return Ok(());
    }
    let base = store.directory();
    let meta = fs::symlink_metadata(base)?;
    ensure!(
        meta.is_dir() && !linked(&meta),
        "Недопустимая папка профиля"
    );
    let db = fs::symlink_metadata(base.join("library.sqlite3"))?;
    ensure!(db.is_file() && !linked(&db), "Недопустимый файл библиотеки");
    let fonts = Store::read_fonts(base, ws)?;
    let mut unique = BTreeSet::new();
    let mut checked = Vec::new();
    for (index, bytes) in fonts.iter().enumerate() {
        if !unique.insert(bytes.as_slice()) {
            continue;
        }
        let info = inspect(bytes).filter(|f| !f.restricted).with_context(|| {
            format!(
                "Встроенный шрифт №{} повреждён, не поддерживается или запрещён для встраивания",
                index + 1
            )
        })?;
        checked.push((bytes, info.extension));
    }
    let dir = base.join("Fonts");
    fs::create_dir(&dir).context("Не удалось создать новую папку Studio/Fonts")?;
    for (i, (bytes, ext)) in checked.into_iter().enumerate() {
        let meta = fs::symlink_metadata(&dir)?;
        ensure!(
            meta.is_dir() && !linked(&meta),
            "Недопустимая папка шрифтов"
        );
        let mut file = fs::File::create_new(dir.join(format!("{:03}.{ext}", i + 1)))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    Ok(())
}

fn read_font(path: &Path) -> Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= MAX_FONT_BYTES as u64,
        "нужен обычный файл до 32 МиБ"
    );
    let mut bytes = Vec::new();
    file.take(MAX_FONT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == metadata.len(),
        "файл изменился при чтении"
    );
    Ok(bytes)
}

// System locations are opt-in. Never ask for a Windows Fonts shell folder
// via the file picker: it can be virtual instead of a filesystem directory.
fn installed_dirs() -> Vec<PathBuf> {
    #[cfg(windows)]
    let dirs = [
        std::env::var_os("WINDIR").map(|base| PathBuf::from(base).join("Fonts")),
        std::env::var_os("LOCALAPPDATA")
            .map(|base| PathBuf::from(base).join("Microsoft/Windows/Fonts")),
    ];
    #[cfg(target_os = "macos")]
    let dirs = [
        directories::UserDirs::new().map(|d| d.home_dir().join("Library/Fonts")),
        Some(PathBuf::from("/Library/Fonts")),
        Some(PathBuf::from("/System/Library/Fonts")),
    ];
    #[cfg(not(any(windows, target_os = "macos")))]
    let dirs: [Option<PathBuf>; 0] = [];
    dirs.into_iter()
        .flatten()
        .filter(|p| p.is_absolute() && p.is_dir())
        .collect()
}

pub fn migrate(
    root: &Path,
    extra: Option<&Path>,
    system_fonts: bool,
    ws: &mut Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let needed = texts(ws)
        .map(|t| key(&t.font_family))
        .filter(|family| !family.is_empty() && family != "dejavu sans")
        .collect::<BTreeSet<_>>();
    let mut aliases = BTreeMap::<String, BTreeSet<Face>>::new();
    let mut embedded = BTreeMap::<u64, String>::new();
    let mut remaining = MAX_WORKSPACE_FONT_BYTES;
    // A supplied profile may intentionally include unused templates and fonts.
    // A separate directory may be the user's entire system font collection.
    let local = [root.join("Fonts"), root.join("Themes")];
    let system = if system_fonts {
        installed_dirs()
    } else {
        vec![]
    };
    let mut entries = 0;
    for (dir, only_used) in local
        .iter()
        .map(|d| (d.as_path(), false))
        .chain(extra.map(|d| (d, true)))
        .chain(system.iter().map(|p| (p.as_path(), true)))
    {
        if only_used && needed.is_empty() {
            continue;
        }
        if !only_used && !dir.try_exists()? {
            continue;
        }
        let mut files = Vec::new();
        if let Err(e) = collect(dir, 0, &mut files, &mut entries) {
            if system.iter().any(|p| p == dir) {
                warnings.push(format!(
                    "Не удалось проверить системный каталог шрифтов {}. {e}",
                    dir.display()
                ));
                continue;
            }
            return Err(e.context(format!(
                "Не удалось проверить папку шрифтов {}",
                dir.display()
            )));
        }
        files.sort();
        for file in files {
            let filename = file.file_name().unwrap_or_default().to_string_lossy();
            let bytes = match read_font(&file) {
                Ok(bytes) => bytes,
                Err(error) => {
                    warnings.push(format!("Шрифт «{filename}» пропущен ({error})."));
                    continue;
                }
            };
            let Some(info) = inspect(&bytes) else {
                warnings.push(format!("Не удалось распознать шрифт «{filename}»."));
                continue;
            };
            if only_used && !info.aliases.keys().any(|name| needed.contains(name)) {
                continue;
            }
            if info.restricted {
                warnings.push(format!("Шрифт «{filename}» пропущен из-за ограничений встраивания в редактируемые документы (OS/2 fsType)."));
                continue;
            }
            let mut hash = DefaultHasher::new();
            bytes.hash(&mut hash);
            let digest = hash.finish();
            if let Some(id) = embedded.get(&digest)
                && store.load_native(id)?.as_deref() == Some(bytes.as_slice())
            {
                continue;
            }
            if bytes.len() > remaining || embedded.len() >= MAX_WORKSPACE_FONTS {
                warnings.push(format!("Шрифт «{filename}» пропущен. Лимит на пространство — 256 файлов шрифтов и 128 МиБ."));
                continue;
            }
            let id = format!("font-{}", new_id());
            store.save_native(&id, &bytes)?;
            embedded.insert(digest, id.clone());
            remaining -= bytes.len();
            ws.native_sources.push(NativeSource {
                id,
                name: filename.into_owned(),
                kind: "font".into(),
            });
            for (alias, face) in info.aliases {
                aliases.entry(alias).or_default().insert(face);
            }
        }
    }
    let mut missing = BTreeSet::new();
    for text in texts(ws) {
        let family = key(&text.font_family);
        if family.is_empty() || family == "dejavu sans" {
            continue;
        }
        if let Some(faces) = aliases.get(&family)
            && faces.len() == 1
            && let Some(face) = faces.first()
        {
            text.font_family = face.family.clone();
            text.bold |= face.bold;
            text.italic |= face.italic;
        } else {
            missing.insert(text.font_family.clone());
        }
    }
    if !missing.is_empty() {
        warnings.push(format!("В пакет не встроены гарнитуры ({}). Проверьте их наличие на компьютере с Ekkya или выберите дополнительную папку шрифтов и повторите перенос. {}", missing.len(), missing.into_iter().collect::<Vec<_>>().join(", ")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROBOTO: &[u8] = include_bytes!("../../presenter/assets/fonts/Roboto-Regular.ttf");
    const BOLD: &[u8] = include_bytes!("../../presenter/assets/fonts/Roboto-Bold.ttf");
    const DEJAVU: &[u8] = include_bytes!("../../../crates/presenter-render/assets/DejaVuSans.ttf");

    #[test]
    fn migrated_font_files_also_reappear_when_only_the_package_moves() -> Result<()> {
        use crate::migration::{BUNDLE, DATA, Request, run};
        let root = tempfile::tempdir()?;
        let source = root.path().join("Source");
        let output = root.path().join("First");
        fs::create_dir_all(source.join("Fonts"))?;
        fs::write(source.join("Fonts/тест.otf"), ROBOTO)?;
        let request = Request {
            source: source.clone(),
            output: output.clone(),
            bundle: true,
            ..Default::default()
        };
        run(&request, |_| {})?;
        assert_eq!(fs::read(output.join(DATA).join("Fonts/001.ttf"))?, ROBOTO);
        let package = root.path().join(BUNDLE);
        fs::rename(output.join(BUNDLE), &package)?;
        fs::remove_dir_all(source)?;
        fs::remove_dir_all(&output)?;
        run(
            &Request {
                source: package,
                output: output.clone(),
                ..Default::default()
            },
            |_| {},
        )?;
        assert_eq!(fs::read(output.join(DATA).join("Fonts/001.ttf"))?, ROBOTO);
        Ok(())
    }

    #[test]
    fn sidecars_use_only_checked_bytes_and_fresh_numbered_paths() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut ws = Workspace::default();
        for (id, bytes) in [
            ("../escape", ROBOTO),
            ("AUX", ROBOTO),
            ("bad", &BOLD[..BOLD.len() / 2]),
        ] {
            store.save_native(id, bytes).unwrap();
            ws.native_sources.push(NativeSource {
                id: id.into(),
                name: "../outside.exe".into(),
                kind: "font".into(),
            });
        }
        let dir = root.path().join("Fonts");
        assert!(extract(&ws, &store).is_err());
        assert!(!dir.exists());
        store.save_native("bad", BOLD).unwrap();
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(outside.path(), &dir).unwrap();
            assert!(extract(&ws, &store).is_err());
            assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
            fs::remove_file(&dir).unwrap();
        }
        extract(&ws, &store).unwrap();
        assert!(!root.path().join("outside.exe").exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(fs::read(dir.join("001.ttf")).unwrap(), ROBOTO);
        assert_eq!(fs::read(dir.join("002.ttf")).unwrap(), BOLD);
        assert!(extract(&ws, &store).is_err());
    }

    #[test]
    fn stage_postscript_name_uses_correct_family_and_style() {
        use presenter_core::{Slide, StageLayout};
        let temp = tempfile::tempdir().unwrap();
        let extra = temp.path().join("Selected");
        fs::create_dir(&extra).unwrap();
        fs::write(extra.join("portable.ttf"), BOLD).unwrap();
        let store = Store::open(&temp.path().join("db")).unwrap();
        let mut ws = Workspace::default();
        ws.stage_layouts.push(StageLayout {
            id: new_id(),
            name: "Stage".into(),
            slide: Slide::text("Stage", "Текст", ""),
            bindings: vec![],
        });
        let text = texts(&mut ws).next().unwrap();
        text.font_family = "Roboto-Bold".into();
        text.bold = false;
        let mut warnings = vec![];
        migrate(
            temp.path(),
            Some(&extra),
            false,
            &mut ws,
            &store,
            &mut warnings,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(ws.font_sources().count(), 1);
        let text = texts(&mut ws).next().unwrap();
        assert_eq!(text.font_family, "Roboto");
        assert!(text.bold);
    }

    #[test]
    fn additional_folder_filters_by_metadata_and_bundle_restores_fonts_without_source() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("ProPresenter");
        let extra = temp.path().join("Selected");
        fs::create_dir_all(root.join("Fonts")).unwrap();
        fs::create_dir_all(&extra).unwrap();
        fs::write(extra.join("renamed.TTF"), ROBOTO).unwrap();
        fs::write(extra.join("Roboto.ttf"), DEJAVU).unwrap();
        fs::write(extra.join("copy.otf"), BOLD).unwrap();
        fs::write(root.join("Fonts/strong.ttf"), BOLD).unwrap();
        let first = Store::open(&temp.path().join("first")).unwrap();
        let mut ws = Workspace::demo();
        for t in texts(&mut ws) {
            t.font_family = "roboto".into();
        }
        let mut warnings = Vec::new();
        migrate(&root, Some(&extra), false, &mut ws, &first, &mut warnings).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(ws.font_sources().count(), 2);
        assert!(texts(&mut ws).all(|t| t.font_family == "Roboto"));
        let bundle = temp.path().join("test.bundle");
        first.export_bundle(&bundle, &ws).unwrap();
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(&extra).unwrap();
        let second = Store::open(&temp.path().join("second")).unwrap();
        let imported = second.import_bundle(&bundle).unwrap();
        let fonts = Store::read_fonts(second.directory(), &imported).unwrap();
        assert_eq!(fonts.len(), 2);
        assert_eq!(fonts[0].as_slice(), BOLD);
        assert_eq!(fonts[1].as_slice(), ROBOTO);
    }

    #[test]
    fn invalid_and_restricted_fonts_are_reported_and_not_embedded() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let store = Store::open(&root.join("db")).unwrap();
        fs::create_dir(root.join("Fonts")).unwrap();
        let table = FontDataRef::new(ROBOTO)
            .unwrap()
            .get(0)
            .unwrap()
            .table_by_tag(tag_from_bytes(b"OS/2"))
            .unwrap()
            .to_vec();
        let at = ROBOTO
            .windows(table.len())
            .position(|w| w == table)
            .unwrap();
        let mut restricted = ROBOTO.to_vec();
        restricted[at + 9] = 2;
        fs::write(root.join("Fonts/restricted.ttf"), restricted).unwrap();
        fs::write(root.join("Fonts/invalid.otf"), b"not a font").unwrap();
        let mut ws = Workspace::demo();
        texts(&mut ws).next().unwrap().font_family = "Roboto".into();
        let mut warnings = Vec::new();
        migrate(root, None, false, &mut ws, &store, &mut warnings).unwrap();
        assert_eq!(ws.font_sources().count(), 0);
        assert!(warnings.iter().any(|s| s.contains("fsType")));
        assert!(warnings.iter().any(|s| s.contains("invalid.otf")));
        assert!(warnings.iter().any(|s| s.contains("Roboto")));
    }
}
