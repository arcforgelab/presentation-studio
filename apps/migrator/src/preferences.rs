//! Operator settings are deliberately separate from the Studio document.
use crate::content;
use anyhow::{Context, Result, ensure};
use presenter_compat::wire::Message;
use presenter_core::{Layer, NativeSource, Workspace, new_id};
use presenter_store::Store;
use serde_json::{Value, json};
use std::{fs, io::Read, path::Path};

const KIND: &str = "propresenter-configuration";

// Never scan AppData, preferences plists or the registry for private accounts.
// Retain known configuration data without executing native actions or triggers.
pub fn preserve(
    root: &Path,
    ws: &mut Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
) -> Result<()> {
    for folder in ["Configuration", "Presets"] {
        let dir = root.join(folder);
        if !dir.try_exists()? {
            continue;
        }
        let mut pending = vec![dir];
        let mut count = 0;
        while let Some(parent) = pending.pop() {
            ensure!(
                parent.symlink_metadata()?.is_dir(),
                "Ожидалась обычная папка {}",
                parent.display()
            );
            for entry in fs::read_dir(&parent)? {
                count += 1;
                ensure!(count <= 65_536, "Слишком много элементов в {folder}");
                let path = entry?.path();
                let relative = path.strip_prefix(root)?;
                ensure!(
                    relative.components().count() <= 32,
                    "Слишком большая вложенность в {folder}"
                );
                let meta = path.symlink_metadata()?;
                if meta.is_dir() {
                    pending.push(path);
                    continue;
                }
                ensure!(meta.is_file(), "Ожидался обычный файл в {folder}");
                let Some(name) = relative.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if name.starts_with('.') || name == "Thumbs.db" {
                    continue;
                }
                let label = relative.to_string_lossy().replace('\\', "/");
                let (title, kind) = if folder == "Configuration" {
                    if relative.components().count() != 2
                        || !matches!(
                            name,
                            "ClearGroups"
                                | "Macros"
                                | "Calendar"
                                | "Masks"
                                | "DMXProfiles"
                                | "AlignmentGuides"
                                | "TestPatterns"
                                | "Targets"
                                | "Audio"
                                | "LiveVideoPlaylist"
                                | "Timers"
                                | "Workspace"
                                | "KeyMappings"
                                | "Stage"
                                | "Props"
                                | "Groups"
                                | "Labels"
                                | "Messages"
                        )
                    {
                        warnings.push(format!(
                            "Файл «{label}» не распознан. Сохраните его вместе с исходной папкой."
                        ));
                        continue;
                    }
                    if ws.native_sources.iter().any(|s| {
                        (s.kind == KIND && s.name == name)
                            || (s.kind == "propresenter-original" && s.name == label)
                    }) {
                        continue;
                    }
                    (name, KIND)
                } else {
                    (&*label, "propresenter-preset")
                };
                let mut data = vec![];
                fs::File::open(&path)?
                    .take(32 * 1024 * 1024 + 1)
                    .read_to_end(&mut data)?;
                if data.len() > 32 * 1024 * 1024 {
                    warnings.push(format!("Файл «{label}» больше 32 МиБ и пропущен."));
                    continue;
                }
                let id = new_id();
                store.save_native(&id, &data)?;
                ws.native_sources.push(NativeSource {
                    id,
                    name: title.to_owned(),
                    kind: kind.to_owned(),
                });
                if name != "ClearGroups" {
                    warnings.push(format!(
                        "«{label}» сохранён как оригинал. Настройте вручную в Studio."
                    ));
                }
            }
        }
    }
    Ok(())
}

// ClearGroupsDocument.ClearGroup -> ui_clear_groups::ClearPreset. Never
// broaden a partial/unknown target into a "clear all" operation.
fn groups(bytes: &[u8], warnings: &mut Vec<String>) -> Result<Vec<Value>> {
    let doc = Message::parse(bytes)?;
    let mut presets = vec![];
    for field in doc.all(2) {
        let group = Message::parse(&field.value)?;
        let name = group.text(2);
        let mut layers = vec![];
        let mut audio = false;
        let mut partial = group.field(9).is_some() || group.uint(10) != 0;
        for target in group.all(3) {
            let t = Message::parse(&target.value)?;
            if t.fields
                .iter()
                .any(|f| !matches!(f.number, 2 | 4) || f.kind != 0)
            {
                partial = true;
                continue;
            }
            match (t.uint(2), t.uint(4)) {
                (0, 0) => {
                    layers.extend([
                        Layer::VideoInput,
                        Layer::Media,
                        Layer::Slide,
                        Layer::Props,
                        Layer::Messages,
                        Layer::Announcements,
                    ]);
                    audio = true;
                }
                (1, 0) => audio = true,
                (2, 0) => layers.push(Layer::Media),
                (3, 0) => layers.push(Layer::VideoInput),
                (4, 0) => layers.push(Layer::Props),
                (5, 0) => layers.push(Layer::Slide),
                (0 | 5, 1) => layers.push(Layer::Announcements),
                (7, 0) => layers.push(Layer::Messages),
                _ => partial = true,
            }
        }
        layers.sort();
        layers.dedup();
        if name.trim().is_empty()
            || name.len() >= 512
            || (layers.is_empty() && !audio)
            || presets.len() >= 32
            || partial
        {
            warnings.push(format!("Группа очистки «{name}» осталась только в оригинале ClearGroups. Проверьте назначение F1."));
            continue;
        }
        let icon = match group.uint(6) {
            29 => 2,
            30 => 1,
            25 => 5,
            _ => 0,
        };
        presets.push(json!({"name": name, "icon": icon, "layers": layers, "audio": audio}));
    }
    Ok(presets)
}

// Recording.Stream. Only encoder settings and logical screen identities are
// mapped. Machine-specific destinations and connection details stay private.
fn capture_profiles(
    ws: &Workspace,
    bytes: &[u8],
    warnings: &mut Vec<String>,
) -> Result<Vec<Value>> {
    let rec = Message::parse(bytes)?.child(9)?;
    let mut items = vec![];
    for (index, field) in rec.all(1).take(64).enumerate() {
        let stream = Message::parse(&field.value)?;
        let enc = stream.child(3)?;
        let screen = stream.child(2)?.child(1)?.text(1);
        let number = index + 1;
        let skipped = format!(
            "Профиль записи №{number} остался в оригинале. Проверьте источник, формат и параметры кодирования."
        );
        let Some(output) = ws
            .outputs
            .iter()
            .find(|o| o.id.eq_ignore_ascii_case(&screen))
        else {
            warnings.push(skipped);
            continue;
        };
        let codec = match enc.uint(1) {
            1 | 14 => "h264",
            2 | 15 => "h265",
            3 => "proxy",
            4 => "lt",
            5 => "standard",
            6 => "hq",
            _ => {
                warnings.push(skipped);
                continue;
            }
        };
        let fps = match enc.uint(5) {
            1 => 24,
            2 => 25,
            4 => 30,
            5 => 50,
            7 => 60,
            _ => {
                warnings.push(skipped);
                continue;
            }
        };
        let (width, height) = (enc.uint(2), enc.uint(3));
        if enc.uint(4) != 0
            || !(160..=3840).contains(&width)
            || !(90..=2160).contains(&height)
            || !width.is_multiple_of(2)
            || !height.is_multiple_of(2)
        {
            warnings.push(skipped);
            continue;
        }
        let mut disk = false;
        let mut rtmp = false;
        for dest in stream.all(4) {
            let dest = Message::parse(&dest.value)?;
            disk |= dest.field(1).is_some();
            rtmp |= dest.field(2).is_some();
        }
        if !(disk || rtmp && codec == "h264") {
            warnings.push(skipped);
            continue;
        }
        let live = rtmp && codec == "h264";
        let name = format!("ProPresenter {number} · {}", output.name);
        let mut spec = json!({"source":output.id,"target":if live {"rtmp"} else {"disk"},
            "width":width,"height":height,"fps":fps,"codec":codec,"local_copy":live && disk});
        if (128..=120000).contains(&enc.uint(6)) {
            spec["kbps"] = json!(enc.uint(6));
        }
        items.push(json!([name, spec]));
    }
    if rec.all(1).count() > 64 {
        warnings.push("Проверены только первые 64 профиля записи.".into());
    }
    if !items.is_empty() {
        warnings.push("В профилях записи проверьте битрейт, звук, кодек и папку назначения. Адрес и ключ трансляции в настройках Studio нужно указать вручную.".into());
    }
    Ok(items)
}

pub fn write(
    ws: &Workspace,
    store: &Store,
    warnings: &mut Vec<String>,
) -> Result<(usize, usize, usize)> {
    let mut layout = json!({"version":1});
    let mut presets = vec![];
    if let Some(src) = ws
        .native_sources
        .iter()
        .find(|s| s.kind == KIND && s.name == "ClearGroups")
    {
        let bytes = store
            .load_native(&src.id)?
            .context("Нет оригинала ClearGroups")?;
        match groups(&bytes, warnings) {
            Ok(g) => presets = g,
            Err(_) => warnings
                .push("Не удалось прочитать группы очистки. Сохранён оригинал ClearGroups.".into()),
        }
        if let Some(first) = presets.first() {
            layout["clear_group_layers"] = first["layers"].clone();
            layout["clear_group_audio"] = first["audio"].clone();
            layout["clear_groups"] = json!(presets);
            warnings.push("Проверьте группы очистки и F1. Значки и видимость в предпросмотре могут отличаться.".into());
        }
    }
    let mut captures = 0;
    if let Some(src) = ws
        .native_sources
        .iter()
        .find(|s| s.kind == KIND && s.name == "Workspace")
    {
        let data = store
            .load_native(&src.id)?
            .context("Нет оригинала Workspace")?;
        match capture_profiles(ws, &data, warnings) {
            Ok(items) if !items.is_empty() => {
                captures = items.len();
                layout["recording"] = json!({"items":items,"last":null});
            }
            Ok(_) => {}
            Err(_) => warnings
                .push("Параметры записи сохранились только в исходном файле Workspace.".into()),
        }
    }
    let mut templates = content::playlist_templates(ws);
    let total = templates.len();
    templates.truncate(128);
    // Leave room for the rest of the operator's preferences in its 1 MiB file.
    let mut budget = (768 * 1024usize).saturating_sub(serde_json::to_vec(&layout)?.len());
    templates.retain(|list| {
        let size = serde_json::to_vec(list)
            .map(|s| s.len() + 1)
            .unwrap_or(usize::MAX);
        if size > budget {
            return false;
        }
        budget -= size;
        true
    });
    if templates.len() < total {
        warnings.push(format!(
            "В меню добавлено шаблонов {} из {total}. Все доступны как плейлисты.",
            templates.len()
        ));
    }
    layout["list_templates"] = json!(templates);
    presenter_store::atomic_write(
        &store.directory().join("operator-layout.json"),
        &serde_json::to_vec(&layout)?,
    )?;
    Ok((templates.len(), presets.len(), captures))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_stream_credentials_in_preferences() -> Result<()> {
        let ws = Workspace::default();
        let mut id = Message::default();
        id.set_text(1, &ws.outputs[0].id);
        let mut screen = Message::default();
        screen.set_child(1, &id);
        let mut encoder = Message::default();
        for (n, value) in [(1, 1), (2, 1920), (3, 1080), (5, 4), (6, 6000)] {
            encoder.set_uint(n, value);
        }
        let mut stream = Message::default();
        stream.set_child(2, &screen);
        stream.set_child(3, &encoder);
        let mut rtmp = Message::default();
        rtmp.set_text(2, "private");
        let mut destination = Message::default();
        destination.set_child(2, &rtmp);
        stream.set_child(4, &destination);
        let mut rec = Message::default();
        rec.set_child(1, &stream);
        let mut doc = Message::default();
        doc.set_child(9, &rec);
        let values = capture_profiles(&ws, &doc.encode(), &mut vec![])?;
        assert_eq!(values[0][1]["target"], "rtmp");
        assert_eq!(values[0][1]["fps"], 30);
        assert!(!serde_json::to_string(&values)?.contains("private"));
        Ok(())
    }

    #[test]
    fn clear_groups_do_not_promote_unknown_actions_to_all() {
        let mut doc = Message::default();
        for id in [5, 8] {
            let mut group = Message::default();
            group.set_text(2, "Слайд");
            let mut action = Message::default();
            action.set_uint(2, id);
            group.set_child(3, &action);
            doc.push(2, 2, group.encode());
        }
        let mut warnings = vec![];
        let result = groups(&doc.encode(), &mut warnings).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["layers"], json!([Layer::Slide]));
        assert_eq!(result[0]["audio"], false);
        assert_eq!(warnings.len(), 1);
    }
}
