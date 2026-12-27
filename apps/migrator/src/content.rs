//! Read-only import of native library trees, themes, playlists and local media.
//! Only the explicitly selected roots are crawled. Paths in protobufs are keys
//! for matching the copied media, never instructions to read arbitrary files.
use anyhow::{Context, Result, ensure};
use presenter_compat::{MediaIndex, import_workspace_for_migration, wire::Message};
use presenter_core::{
    Library, NativeSource, ObjectContent, ObjectFill, Playlist, ShapeKind, Slide, Workspace, new_id,
};
use presenter_store::Store;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

const TEMPLATE_ID: &str = "propresenter-template-";
const TEMPLATE_TITLE: &str = "Шаблон · ";

pub fn migrate(
    root: &Path,
    ws: &mut Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
    extra_media: Option<&Path>,
) -> Result<MediaIndex> {
    let import =
        import_workspace_for_migration(root, &store.directory().join("assets"), extra_media)
            .context("Не удалось перенести библиотеки, темы, плейлисты и медиа")?;
    let report = import.report;
    summarize_warnings(report.warnings, warnings);
    for (doc, presentation) in report.native_documents.iter().zip(&report.presentations) {
        store.save_native(&presentation.id, doc.original_bytes())?;
    }
    for tree in report.native_playlists {
        let name = match tree.kind {
            1 => "Library",
            2 => "Media",
            _ => "Audio",
        };
        save_original(
            ws,
            store,
            name,
            "propresenter-playlist",
            tree.original_bytes(),
        )?;
    }
    ws.presentations = report.presentations;
    ws.playlists = report.playlists;
    ws.media = report.media;
    ws.media_collections = report.media_collections;
    let mut folders = import.library_directories;
    for (path, bytes) in import.originals {
        let kind = if path == Path::new("Libraries/LibraryData") {
            if read_libraries(&bytes, &mut folders, warnings).is_err() {
                warnings.push("Не удалось прочитать LibraryData. Порядок библиотек восстановлен по именам папок.".into());
            }
            "propresenter-library"
        } else if path.starts_with("Playlists/Templates") {
            "propresenter-playlist-templates"
        } else {
            "propresenter-original"
        };
        save_original(
            ws,
            store,
            &path.to_string_lossy().replace('\\', "/"),
            kind,
            &bytes,
        )?;
    }
    assign_libraries(root, ws, folders, warnings);

    // The operator reads template presets from operator-layout.json. A plain
    // Studio package does not carry UI preferences, so keep an editable copy
    // in the workspace as well. Identifiers only, never title matching.
    for mut list in import.playlist_templates {
        list.id = format!("{TEMPLATE_ID}{}", new_id());
        list.name = format!("{TEMPLATE_TITLE}{}", list.name);
        ws.playlists.push(list);
    }
    Ok(import.media_index)
}

pub fn playlist_templates(ws: &Workspace) -> Vec<Playlist> {
    ws.playlists
        .iter()
        .filter(|list| list.id.starts_with(TEMPLATE_ID))
        .map(|list| {
            let mut template = list.clone();
            template.name = list
                .name
                .strip_prefix(TEMPLATE_TITLE)
                .unwrap_or(&list.name)
                .to_owned();
            template
        })
        .collect()
}

fn save_original(
    ws: &mut Workspace,
    store: &Store,
    name: &str,
    kind: &str,
    bytes: &[u8],
) -> Result<()> {
    let id = new_id();
    store.save_native(&id, bytes)?;
    ws.native_sources.push(NativeSource {
        id,
        name: name.to_owned(),
        kind: kind.to_owned(),
    });
    Ok(())
}

// rv.data.Library in Libraries/LibraryData can preserve the ordering and names
// of empty libraries even if the transfer medium discarded empty directories.
fn read_libraries(
    bytes: &[u8],
    folders: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    fn collect(
        message: &Message,
        result: &mut Vec<PathBuf>,
        depth: usize,
        count: &mut usize,
    ) -> Result<()> {
        *count += 1;
        ensure!(depth <= 32 && *count <= 4097, "Слишком много библиотек");
        if let Some(field) = message.field(1) {
            let url = Message::parse(&field.value)?;
            let local = url.child(4)?.text(2);
            let relative = url.text(2);
            let full = url.text(1);
            for value in [local, relative, full] {
                let normalized = value.replace('\\', "/");
                if let Some(name) = normalized
                    .strip_prefix("Libraries/")
                    .or_else(|| normalized.rsplit_once("/Libraries/").map(|(_, name)| name))
                    && !name
                        .split('/')
                        .any(|p| p.is_empty() || matches!(p, "." | "..") || p.contains([':', '\0']))
                {
                    result.push(PathBuf::from(name));
                    break;
                }
            }
        }
        for field in message.child(2)?.all(1) {
            collect(&Message::parse(&field.value)?, result, depth + 1, count)?;
        }
        Ok(())
    }
    let mut ordered = vec![];
    collect(&Message::parse(bytes)?, &mut ordered, 0, &mut 0)?;
    let mut seen = HashSet::new();
    ordered.retain(|key| seen.insert(key.clone()));
    let existing: HashSet<_> = folders.iter().collect();
    for folder in &ordered {
        if !existing.contains(folder) {
            warnings.push(format!(
                "Папка библиотеки «{}» отсутствует. По LibraryData создана пустая библиотека.",
                folder.display()
            ));
        }
    }
    ordered.extend(folders.drain(..).filter(|key| seen.insert(key.clone())));
    *folders = ordered;
    Ok(())
}

fn assign_libraries(
    root: &Path,
    ws: &mut Workspace,
    folders: Vec<PathBuf>,
    warnings: &mut Vec<String>,
) {
    let mut by_folder = HashMap::new();
    let mut used = HashSet::from(["default".to_owned()]);
    for folder in folders {
        let title = folder
            .iter()
            .map(|s| s.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" / ");
        let mut name = title.trim().to_owned();
        if name.is_empty() {
            name = "ProPresenter".into();
        }
        let mut count = 0;
        while !used.insert(name.to_lowercase()) {
            count += 1;
            name = format!("{title} (ProPresenter {count})");
        }
        if count > 0 {
            warnings.push(format!(
                "Из-за совпадения имён библиотека «{title}» перенесена как «{name}»."
            ));
        }
        by_folder.insert(folder, ws.libraries.len());
        ws.libraries.push(Library {
            id: new_id(),
            name,
            presentation_ids: vec![],
        });
    }
    for presentation in &mut ws.presentations {
        let Some(source) = &mut presentation.source_path else {
            continue;
        };
        let Ok(relative) = Path::new(source).strip_prefix(root) else {
            continue;
        };
        if let Ok(name) = relative.strip_prefix("Libraries")
            && let Some(index) = name.parent().and_then(|folder| by_folder.get(folder))
        {
            ws.libraries[*index]
                .presentation_ids
                .push(presentation.id.clone());
        }
        // Native bytes keep the original URLs. The editable projection should
        // not depend on the old Windows account or Linux mount point.
        *source = relative.to_string_lossy().replace('\\', "/");
    }
}

/// Resolve links introduced by the configuration as well as ordinary slides.
/// Unavailable artwork leaves the geometry and Stage bindings intact, with a
/// transparent object and a precise diagnostic. Its native bytes remain intact.
pub fn relink(
    ws: &mut Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
    index: &MediaIndex,
) -> Result<()> {
    let assets = store.directory().join("assets");
    for media in &ws.media {
        ensure!(
            Path::new(&media.path).starts_with(&assets)
                && index.resolve(&media.path).as_deref() == Some(media.path.as_str()),
            "Медиа «{}» вне рабочей папки",
            media.name
        );
    }
    for presentation in &mut ws.presentations {
        for slide in &mut presentation.slides {
            link_slide(&presentation.name, slide, warnings, index);
        }
    }
    for layout in &mut ws.stage_layouts {
        link_slide(&layout.name, &mut layout.slide, warnings, index);
    }
    Ok(())
}

fn link_slide(name: &str, slide: &mut Slide, warnings: &mut Vec<String>, index: &MediaIndex) {
    let mut relocate = |path: &mut String| {
        if let Some(found) = index.resolve(path) {
            *path = found;
            true
        } else {
            warnings.push(format!("«{name}», слайд «{}». Файл «{path}» отсутствует или найдено несколько вариантов. Для показа добавьте его вручную.", slide.name));
            false
        }
    };
    if let Some(asset) = &mut slide.media
        && !relocate(&mut asset.path)
    {
        slide.media = None;
    }
    for object in &mut slide.objects {
        if let Some(ObjectFill::Image { path, .. }) = &mut object.fill
            && !relocate(path)
        {
            object.fill = None;
        }
        if let ObjectContent::Image { path, .. } = &mut object.content
            && !relocate(path)
        {
            object.content = ObjectContent::Shape {
                shape: ShapeKind::Rectangle,
                fill: [0; 4],
                stroke: [0; 4],
                stroke_width: 0.,
            };
        }
    }
}

// A native theme can trigger hundreds of identical formatting diagnostics.
// Summarize repeated limitations while retaining individual broken references.
fn summarize_warnings(messages: Vec<String>, warnings: &mut Vec<String>) {
    let mut graphics = BTreeMap::<String, Vec<String>>::new();
    let mut summary = BTreeMap::new();
    for message in messages {
        let text = if message.starts_with("The exporter uses version")
            || message.starts_with("Image fill asset could not")
            || message.starts_with("Image asset could not")
            || message.starts_with("Media asset could not")
        {
            // Missing links are reported per slide after the Stage import.
            continue;
        } else if let Some((slide, object)) = message
            .strip_prefix("Slide ")
            .and_then(|s| s.strip_suffix("' retained in source but omitted from preview."))
            .and_then(|s| s.split_once(": unsupported graphics object '"))
        {
            let names = graphics.entry(slide.to_owned()).or_default();
            if !names.iter().any(|n| n == object) {
                names.push(object.to_owned());
            }
            continue;
        } else if message.starts_with("Native theme imported") {
            "Проверьте анимации, динамические данные, прокрутку и оформление тем. Часть эффектов осталась в оригиналах."
        } else if message.starts_with("Imported native workspace") {
            "Папки плейлистов отражены в названиях. Смарт-папки, действия заголовков и интеграция Planning Center остались в оригиналах."
        } else if message.contains("graphics effects, unknown flip")
            || message.contains("unsupported gradient")
        {
            "Сложные графические эффекты, заливки и маски могут отличаться от оригинала."
        } else if message.contains("supported character ranges")
            || message.contains("native text scale behavior")
            || message.contains("native capitalization")
        {
            "Проверьте оформление и размер текста. Некоторые свойства RTF остались в оригиналах."
        } else if message.contains("shares a template slide UUID") {
            "Темы с совпадающими идентификаторами макетов перенесены отдельно. Проверьте назначение тем в видах."
        } else if message.contains("non-slide action type")
            || message.contains("non-media cue action")
        {
            "Часть действий не выполняется автоматически. Исходные действия сохранены."
        } else if message.contains("Planning Center/placeholder metadata") {
            "Заполнители перенесены как пустые элементы. Связи Planning Center остались в оригинале."
        } else if message.contains("actions remain in the original native tree") {
            "Заголовки перенесены без выполнения исходных действий."
        } else if message.starts_with("Playlist '") {
            let translated = message.replace("Playlist '", "Плейлист «")
                .replace("': presentation '", "», презентация «")
                .replace("' could not be resolved unambiguously.", "» не найдена однозначно.")
                .replace("': unresolved media '", "», медиа «")
                .replace("' remains unavailable.", "» недоступно.")
                .replace("': hidden item '", "», скрытый элемент «")
                .replace("' remains in its original native tree; application projection omits it.", "» сохранён только в оригинале.")
                .replace("': unsupported item '", "», неподдерживаемый элемент «")
                .replace("' remains in original native tree.", "» сохранён только в оригинале.")
                .replace("': per-item arrangement remains in native tree; the flat projection uses the presentation's current arrangement.", "» использует текущую аранжировку презентации. Настройка отдельного элемента осталась в оригинале.");
            warnings.push(translated);
            continue;
        } else {
            warnings.push(message);
            continue;
        };
        *summary.entry(text).or_insert(0usize) += 1;
    }
    for (slide, names) in graphics {
        warnings.push(format!(
            "Слайд «{slide}». В оригинале сохранена графика, которую Studio не показывает — {}.",
            names.join(", ")
        ));
    }
    for (text, count) in summary {
        warnings.push(if count == 1 {
            text.to_owned()
        } else {
            format!("{text} Замечаний — {count}.")
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::StageLayout;
    use std::fs;

    fn id(s: &str) -> Message {
        let mut m = Message::default();
        m.set_text(1, s);
        m
    }

    fn write_playlists(root: &Path) -> Result<()> {
        let mut song = Message::default();
        song.set_child(1, &id(r"C:\old\Libraries\Музыка\Вечер\Song.pro"));
        let mut item = Message::default();
        item.set_child(1, &id("reference"));
        item.set_text(2, "Песня");
        item.set_child(4, &song);
        let mut header = Message::default();
        header.set_text(2, "Музыка");
        header.set_child(3, &Message::default());
        let mut template = Message::default();
        template.set_text(1, "Воскресенье");
        template.push(2, 2, header.encode());
        template.push(2, 2, item.encode());
        let mut placeholder = Message::default();
        placeholder.set_text(2, "Проповедь");
        placeholder.set_child(8, &Message::default());
        template.push(2, 2, placeholder.encode());
        let mut templates = Message::default();
        templates.set_child(1, &template);
        fs::create_dir_all(root.join("Playlists/Templates"))?;
        fs::write(
            root.join("Playlists/Templates/Services"),
            templates.encode(),
        )?;

        header.set_child(1, &id("header"));
        let mut items = Message::default();
        items.push(1, 2, header.encode());
        items.push(1, 2, item.encode());
        item.set_child(1, &id("repeated"));
        items.push(1, 2, item.encode());
        let mut list = Message::default();
        list.set_child(1, &id("list"));
        list.set_text(2, "Служба");
        list.set_uint(3, 1);
        list.set_child(13, &items);
        let mut doc = Message::default();
        doc.set_uint(2, 1);
        doc.set_child(3, &list);
        fs::write(root.join("Playlists/Library"), doc.encode())?;
        Ok(())
    }

    #[test]
    fn libraries_and_templates_survive_bundle_with_same_name_in_two_libraries() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("source");
        for dir in ["Музыка/Вечер", "Default", "Архив"] {
            fs::create_dir_all(root.join("Libraries").join(dir))?;
        }
        let song = presenter_compat::export_new(&Workspace::demo().presentations[1])?;
        fs::write(root.join("Libraries/Музыка/Вечер/Song.pro"), &song)?;
        fs::write(root.join("Libraries/Архив/Song.pro"), &song)?;
        let mut url = Message::default();
        url.set_text(2, "Libraries/Пустая");
        let mut entry = Message::default();
        entry.set_child(1, &url);
        let mut list = Message::default();
        list.set_child(1, &entry);
        let mut library_data = Message::default();
        library_data.set_child(2, &list);
        fs::write(root.join("Libraries/LibraryData"), library_data.encode())?;
        write_playlists(&root)?;

        let store = Store::open(&temp.path().join("data"))?;
        let mut ws = Workspace::default();
        let mut warnings = Vec::new();
        let index = migrate(&root, &mut ws, &store, &mut warnings, None)?;
        relink(&mut ws, &store, &mut warnings, &index)?;
        let package = temp.path().join("profile.bundle");
        store.export_bundle(&package, &ws)?;
        fs::remove_dir_all(&root)?;
        let saved = Store::open(&temp.path().join("new"))?;
        let ws = saved.import_bundle(&package)?;
        assert_eq!(ws.libraries.len(), 5);
        assert_eq!(ws.libraries[0].name, "Пустая");
        assert!(ws.libraries[0].presentation_ids.is_empty());
        assert_eq!(ws.presentations.len(), 3);
        let evening = ws
            .libraries
            .iter()
            .find(|l| l.name == "Музыка / Вечер")
            .unwrap();
        let selected = &evening.presentation_ids[0];
        assert_eq!(
            ws.playlists[0].presentation_ids,
            vec![selected.clone(), selected.clone()]
        );
        assert_eq!(ws.playlists[0].sections[0].name, "Музыка");
        let templates = playlist_templates(&ws);
        assert_eq!(templates.len(), 1);
        assert_eq!(templates[0].name, "Воскресенье");
        assert_eq!(templates[0].presentation_ids[0], *selected);
        let placeholder = &templates[0].presentation_ids[1];
        assert!(
            ws.presentations.iter().any(|p| &p.id == placeholder
                && p.name == "Проповедь"
                && p.category == "Placeholder")
        );
        assert_eq!(templates[0].sections[0].before_index, 0);
        for source in ws.native_sources {
            assert!(saved.load_native(&source.id)?.is_some());
        }
        Ok(())
    }

    #[test]
    fn stage_and_slides_use_only_selected_media_and_keep_unresolved_originals() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("source");
        let extra = temp.path().join("chosen");
        fs::create_dir_all(&extra)?;
        fs::create_dir_all(&root)?;
        fs::write(extra.join("Stage.png"), b"stage")?;
        let outside = temp.path().join("private.png");
        fs::write(&outside, b"not selected")?;
        let mut p = Workspace::demo().presentations.remove(0);
        p.slides[0].objects[0].fill = Some(ObjectFill::Image {
            path: outside.to_string_lossy().into_owned(),
            opacity: 1.,
        });
        let bytes = presenter_compat::export_new(&p)?;
        fs::write(root.join("Song.pro"), &bytes)?;
        fs::write(root.join("Bad.pro"), b"broken")?;
        let store = Store::open(&temp.path().join("data"))?;
        let mut ws = Workspace::default();
        let mut warnings = vec![];
        let index = migrate(&root, &mut ws, &store, &mut warnings, Some(&extra))?;
        let mut slide = Slide::text("Сцена", "Текст", "");
        slide.objects[0].fill = Some(ObjectFill::Image {
            path: r"C:\Media\stage.PNG".into(),
            opacity: 1.,
        });
        ws.stage_layouts.push(StageLayout {
            id: new_id(),
            name: "Stage".into(),
            slide,
            bindings: vec![],
        });
        relink(&mut ws, &store, &mut warnings, &index)?;
        assert!(ws.presentations[0].slides[0].objects[0].fill.is_none());
        assert_eq!(store.load_native(&p.id)?.unwrap(), bytes);
        assert_eq!(ws.media.len(), 1);
        assert!(warnings.iter().any(|w| w.contains("private.png")));
        assert!(warnings.iter().any(|w| w.contains("Bad.pro")));
        let Some(ObjectFill::Image { path, .. }) = &ws.stage_layouts[0].slide.objects[0].fill
        else {
            panic!()
        };
        assert_eq!(fs::read(path)?, b"stage");
        assert!(Path::new(path).starts_with(store.directory()));
        store.export_bundle(&temp.path().join("safe.bundle"), &ws)?;
        Ok(())
    }

    #[test]
    #[ignore = "requires the private Windows Documents workspace"]
    fn real_documents_and_originals_reopen() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter");
        let temp = tempfile::tempdir()?;
        let store = Store::open(&temp.path().join("data"))?;
        let mut ws = Workspace::default();
        let mut warnings = vec![];
        let index = migrate(&root, &mut ws, &store, &mut warnings, None)?;
        relink(&mut ws, &store, &mut warnings, &index)?;
        store.save_workspace(&ws)?;
        let loaded = store.load_workspace()?.unwrap();
        assert_eq!(loaded.libraries.len(), 1);
        assert_eq!(
            loaded
                .presentations
                .iter()
                .filter(|p| p.category == "Theme")
                .count(),
            23
        );
        assert_eq!(loaded.media.len(), 17);
        assert_eq!(loaded.playlists.len(), 4);
        assert_eq!(loaded.native_sources.len(), 3);
        assert_eq!(
            loaded
                .media_collections
                .iter()
                .map(|l| l.asset_ids.len())
                .sum::<usize>(),
            10
        );
        assert!(!warnings.iter().any(|m| m.contains("отсутствует")));
        eprintln!("{} categories of migration notices", warnings.len());
        Ok(())
    }
}
