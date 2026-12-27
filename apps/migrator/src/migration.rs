//! Build a new data directory in isolation. Neither Studio's active profile
//! nor the source directory is a destination, including on a retry.
use crate::{content, fonts, preferences, profile};
use anyhow::{Context, Result, bail, ensure};
use presenter_core::{OutputTarget, Workspace};
use presenter_store::{Store, StoreError, visit_media_paths};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

pub const BUNDLE: &str = "Ekkya.presenter";
pub const REPORT: &str = "Migration.txt";
pub const DATA: &str = "Studio";

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub source: PathBuf,
    pub output: PathBuf,
    pub media: Option<PathBuf>,
    pub fonts: Option<PathBuf>,
    pub system_fonts: bool,
    pub bundle: bool,
    pub check: bool,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub version: &'static str,
    pub counts: BTreeMap<&'static str, usize>,
    pub warnings: Vec<String>,
    pub inventory: Vec<String>,
    pub package: bool,
    pub preview: bool,
}

impl Report {
    pub fn text(&self) -> String {
        let mut lines = vec![
            format!(
                "Ekkya Migrator {}   •   ProPresenter → Ekkya Studio",
                self.version
            ),
            if self.preview {
                "Пробная проверка. Профиль не сохранён."
            } else {
                "Новый профиль проверен повторным открытием базы."
            }
            .into(),
            String::new(),
        ];
        for (name, count) in &self.counts {
            lines.push(format!("{name}   {count}"));
        }
        if self.package && !self.preview {
            lines.push(format!(
                "\nДля другого компьютера выберите файл {BUNDLE} в мастере миграции на нём."
            ));
        }
        lines.extend([
            "\nПеред первым показом".into(),
            "1. Запустите новый профиль через мастер. Сравните с оригиналом текст, шрифты, медиа и порядок песен.".into(),
            "2. В настройках экранов сопоставьте дисплеи зала и сцены. Проверьте виды, маски, часы и таймеры. Выходы изначально выключены.".into(),
            "3. Проверьте звук, устройства, горячие клавиши, MIDI, макросы и запись. Не запускайте первый показ сразу на служении.".into(),
            "4. Не перемещайте готовый профиль. Для переноса используйте пакет. Сохраните оригинальную папку ProPresenter.".into(),
            "5. Храните профиль и пакет в закрытом доступе. Оригиналы могут содержать личные данные и параметры трансляции.".into(),
            format!("\nЗамечания ({})", self.warnings.len()),
        ]);
        lines.extend(self.warnings.iter().map(|s| format!("• {s}")));
        if !self.inventory.is_empty() {
            lines.push("\nСверка по названиям".into());
            lines.extend(self.inventory.iter().map(|s| format!("• {s}")));
        }
        lines.join("\n") + "\n"
    }
}

fn selected(path: &Path) -> Result<PathBuf> {
    ensure!(!path.as_os_str().is_empty(), "Выберите папку или пакет");
    let meta = path
        .symlink_metadata()
        .with_context(|| format!("Не удалось открыть «{}»", path.display()))?;
    ensure!(
        !meta.is_symlink(),
        "Выберите папку без символических ссылок"
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            meta.file_attributes() & 0x400 == 0,
            "Выберите локальную копию без перенаправления"
        );
    }
    let p = dunce::canonicalize(path)?;
    ensure!(p.to_str().is_some(), "Имя папки не поддерживается");
    Ok(p)
}

fn overlaps(output: &Path, source: &Path) -> bool {
    // Target filesystems can be case insensitive even on macOS.
    let mut parts = output.components();
    source.components().all(|s| {
        parts.next().is_some_and(|p| {
            p.as_os_str().to_string_lossy().to_lowercase()
                == s.as_os_str().to_string_lossy().to_lowercase()
        })
    })
}

fn validate(input: &Request) -> Result<Request> {
    let mut job = input.clone();
    job.source = selected(&input.source)?;
    let parent = input
        .output
        .parent()
        .context("Укажите новую папку результата")?;
    let base = selected(if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    })?;
    ensure!(base.is_dir(), "Укажите существующую папку для результата");
    job.output = base.join(
        input
            .output
            .file_name()
            .context("Укажите имя новой папки")?,
    );
    if !job.check {
        match job.output.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) => bail!("Папка результата уже существует. Выберите новое имя или другую папку."),
        }
    }
    if job.source.is_dir() {
        ensure!(
            [
                "Configuration",
                "Libraries",
                "Playlists",
                "Themes",
                "Media",
                "Presets",
                "Fonts"
            ]
            .iter()
            .any(|s| job.source.join(s).is_dir()),
            "Выберите папку данных ProPresenter с Configuration, Libraries, Playlists или Themes. Папка программы не подходит."
        );
        for src in [&mut job.media, &mut job.fonts].into_iter().flatten() {
            *src = selected(src)?;
            ensure!(src.is_dir(), "Дополнительный источник должен быть папкой");
        }
        for root in [Some(&job.source), job.media.as_ref(), job.fonts.as_ref()]
            .into_iter()
            .flatten()
        {
            ensure!(
                !overlaps(&base, root),
                "Сохраните результат вне всех исходных папок"
            );
        }
    } else {
        ensure!(
            job.source.is_file()
                && job
                    .source
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("presenter")),
            "Нужна папка ProPresenter или файл .presenter"
        );
        ensure!(
            !job.bundle && !job.system_fonts && job.fonts.is_none() && job.media.is_none(),
            "Дополнительные папки и создание пакета доступны при переносе из ProPresenter"
        );
    }
    Ok(job)
}

fn disable_outputs(ws: &mut Workspace) {
    ws.settings.auto_screens = false;
    ws.settings.starter_timers = false;
    for o in &mut ws.outputs {
        o.enabled = false;
        o.target = OutputTarget::Placeholder;
        for device in o.routing.key.iter_mut().chain(
            o.routing
                .extra
                .iter_mut()
                .flat_map(|p| p.fill.iter_mut().chain(p.key.iter_mut())),
        ) {
            device.target = OutputTarget::Placeholder;
        }
    }
}

fn relocate(ws: &mut Workspace, stage: &Path, final_dir: &Path) -> Result<()> {
    let mut checked = HashSet::new();
    visit_media_paths(ws, |media| {
        let path = Path::new(media);
        let invalid = || StoreError::Invalid("Ссылка на медиа вне нового профиля".into());
        let rel = path.strip_prefix(stage).map_err(|_| invalid())?;
        if !rel.components().all(|p| matches!(p, Component::Normal(_)))
            || (!rel.starts_with("media") && !rel.starts_with("assets"))
        {
            return Err(invalid());
        }
        if checked.insert(path.to_owned())
            && (!path.is_file() || !dunce::canonicalize(path)?.starts_with(stage))
        {
            return Err(invalid());
        }
        *media = final_dir.join(rel).to_str().ok_or_else(invalid)?.to_owned();
        Ok(())
    })?;
    Ok(())
}

fn counts(
    ws: &Workspace,
    timers: usize,
    templates: usize,
    groups: usize,
    captures: usize,
) -> BTreeMap<&'static str, usize> {
    let category = |s: &str| ws.presentations.iter().filter(|p| p.category == s).count();
    let documents = ws
        .presentations
        .iter()
        .filter(|p| {
            p.source_path.is_some() && !matches!(p.category.as_str(), "Theme" | "Mask" | "Props")
        })
        .count();
    let saved = ws
        .native_sources
        .iter()
        .filter(|s| s.kind == "propresenter-configuration" && s.name == "Workspace")
        .count();
    BTreeMap::from([
        ("Библиотеки", ws.libraries.len()),
        ("Презентации", documents),
        ("Темы", category("Theme")),
        (
            "Макеты тем",
            ws.presentations
                .iter()
                .filter(|p| p.category == "Theme")
                .map(|p| p.slides.len())
                .sum(),
        ),
        (
            "Плейлисты",
            ws.playlists.len() - content::playlist_templates(ws).len(),
        ),
        ("Медиаколлекции", ws.media_collections.len()),
        ("Медиафайлы", ws.media.len()),
        ("Шаблоны плейлистов в меню", templates),
        ("Группы очистки", groups),
        ("Виды зала", ws.settings.looks.len()),
        (
            "Экраны профиля",
            if saved > 0 { ws.outputs.len() } else { 0 },
        ),
        ("Сценические макеты", ws.stage_layouts.len()),
        ("Назначения Stage", ws.stage_assignments.len()),
        ("Профили записи", captures),
        ("Маски", category("Mask")),
        ("Объекты Props", category("Props")),
        ("Таймеры", timers),
        (
            "Шрифты (файлы)",
            ws.native_sources
                .iter()
                .filter(|s| s.kind == "font")
                .count(),
        ),
        (
            "Сохранённые оригиналы",
            ws.native_sources.len()
                + ws.presentations
                    .iter()
                    .filter(|p| p.source_path.is_some())
                    .count(),
        ),
    ])
}

// A short per-item checklist is useful at the desk. Avoid including document
// text, device identifiers, file contents or stream configuration in it.
fn inventory(ws: &Workspace, db: &Store) -> Result<Vec<String>> {
    use presenter_core::ScreenRole;
    use presenter_profile::{ConfigurationFile, NativeProfile};
    let label = |name: &str| {
        name.chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect::<String>()
    };
    let mut lines = vec![];
    for lib in &ws.libraries {
        lines.push(format!(
            "Библиотека «{}» — документов {}",
            label(&lib.name),
            lib.presentation_ids.len()
        ));
    }
    for playlist in &ws.playlists {
        lines.push(format!(
            "Плейлист «{}» — позиций {}, заголовков {}",
            label(&playlist.name),
            playlist.presentation_ids.len(),
            playlist.sections.len()
        ));
    }
    for theme in ws.presentations.iter().filter(|p| p.category == "Theme") {
        lines.push(format!(
            "Тема «{}» — макетов {}",
            label(&theme.name),
            theme.slides.len()
        ));
    }
    for look in &ws.settings.looks {
        let status = if look.id == ws.settings.active_look {
            " (активный)"
        } else {
            ""
        };
        lines.push(format!(
            "Вид «{}»{status} — экранов {}",
            label(&look.name),
            look.screens.len()
        ));
    }
    for screen in &ws.outputs {
        let role = match screen.role {
            ScreenRole::Audience => "Зал",
            ScreenRole::Stage => "Сцена",
        };
        let layout = ws
            .stage_assignments
            .get(&screen.id)
            .and_then(|id| ws.stage_layouts.iter().find(|l| l.id == *id))
            .map_or_else(String::new, |l| format!(", макет «{}»", label(&l.name)));
        lines.push(format!(
            "{role} · {} · {} × {}{layout} · выход выключен",
            label(&screen.name),
            screen.width,
            screen.height
        ));
    }
    for layout in &ws.stage_layouts {
        lines.push(format!(
            "Макет сцены «{}» — объектов {}, связей {}",
            label(&layout.name),
            layout.slide.objects.len(),
            layout.bindings.len()
        ));
    }
    for (i, font) in ws.font_sources().enumerate() {
        lines.push(format!("Шрифт №{:03} · {}", i + 1, label(&font.name)));
    }
    for s in ws
        .native_sources
        .iter()
        .filter(|s| s.kind == "propresenter-configuration" && s.name == "KeyMappings")
    {
        let bytes = db
            .load_native(&s.id)?
            .context("Нет исходного файла KeyMappings")?;
        if let Ok(profile) = NativeProfile::from_files([
            (ConfigurationFile::Workspace, vec![]),
            (ConfigurationFile::KeyMappings, bytes),
        ]) {
            for key in &profile.summary().key_mappings {
                let mut chord = key
                    .modifier_flags
                    .iter()
                    .map(|m| match m {
                        0 => "Cmd",
                        1 => "Shift",
                        2 => "Alt",
                        3 => "Ctrl",
                        4 => "Fn",
                        _ => "?",
                    })
                    .collect::<Vec<_>>();
                let value = label(&key.key);
                if value.trim().is_empty() {
                    continue;
                }
                chord.push(&value);
                let target = if key.target_name.is_empty() {
                    match key.target_field {
                        101 => "группа очистки",
                        102 => "слайд",
                        103 => "группа",
                        104 => "макрос",
                        105 => "объект",
                        106 => "таймер",
                        _ => "команда",
                    }
                } else {
                    &key.target_name
                };
                lines.push(format!(
                    "Назначить вручную · {} · {} → {}",
                    key.platform,
                    chord.join("+"),
                    label(target)
                ));
            }
        }
    }
    Ok(lines)
}

pub fn run(input: &Request, mut progress: impl FnMut(&'static str)) -> Result<Report> {
    progress("Проверяю выбранные папки");
    let job = validate(input)?;
    let parent = job.output.parent().unwrap();
    let temp = tempfile::Builder::new()
        .prefix(".ekkya-")
        .tempdir_in(parent)
        .context("Для подготовки миграции нужна доступная для записи папка")?;
    let root = temp.path();
    let data = root.join(DATA);
    let store = Store::open(&data)?;
    let mut warnings = vec![];
    let mut ws = if job.source.is_file() {
        progress("Проверяю пакет и восстанавливаю файлы");
        let ws = store.import_bundle(&job.source)?;
        warnings.push("Проверьте исходный отчёт Migration.txt на первом компьютере. Повторная распаковка не исправляет отсутствующие в пакете файлы.".into());
        ws
    } else {
        let mut ws = Workspace {
            name: "Из ProPresenter".into(),
            ..Default::default()
        };
        progress("Переношу библиотеки, плейлисты, темы и медиа");
        let index = content::migrate(
            &job.source,
            &mut ws,
            &store,
            &mut warnings,
            job.media.as_deref(),
        )?;
        progress("Настраиваю виды зала, экраны и макеты сцены");
        profile::migrate(&job.source, &mut ws, &store, &mut warnings)?;
        preferences::preserve(&job.source, &mut ws, &store, &mut warnings)?;
        content::relink(&mut ws, &store, &mut warnings, &index)?;
        progress("Проверяю шрифты и доступные начертания");
        fonts::migrate(
            &job.source,
            job.fonts.as_deref(),
            job.system_fonts,
            &mut ws,
            &store,
            &mut warnings,
        )?;
        ensure!(
            !(ws.presentations.is_empty()
                && ws.media.is_empty()
                && ws
                    .native_sources
                    .iter()
                    .all(|s| s.kind == "propresenter-original")
                && ws.libraries.is_empty()
                && ws.playlists.is_empty()),
            "В выбранной папке нет поддерживаемых данных ProPresenter"
        );
        ws
    };
    disable_outputs(&mut ws);
    fonts::extract(&ws, &store)?;
    if ws.native_sources.iter().any(|s| s.kind == "font") {
        warnings.push("Для автоматического применения встроенных шрифтов нужна Studio с поддержкой шрифтов профиля. Для более ранних версий файлы вынесены в Studio/Fonts. Убедитесь, что нужные гарнитуры доступны в системе.".into());
    }
    if ws
        .presentations
        .iter()
        .all(|p| p.source_path.is_none() || p.category == "Theme")
    {
        warnings.push("Нет перенесённых библиотечных презентаций .pro. Если ожидаются песни, проверьте папку Libraries и внешние библиотеки.".into());
    }
    ws.validate().map_err(anyhow::Error::msg)?;
    // Validate confinement BEFORE bundle export, which opens the referenced files.
    relocate(&mut ws, &data, &data)?;
    if job.bundle {
        progress("Собираю переносимый пакет для другого компьютера");
        store.export_bundle(&root.join(BUNDLE),&ws).context("Пакет не удалось собрать. Проверьте свободное место и лимиты пакета. Можно повторить без пакета")?;
    }
    progress("Сохраняю профиль, шаблоны и таймеры");
    if !job.check {
        relocate(&mut ws, &data, &job.output.join(DATA))?;
    }
    let (templates, groups, captures) = preferences::write(&ws, &store, &mut warnings)?;
    let timers = profile::write_show_state(&ws, &store, &mut warnings)?;
    store.save_workspace(&ws)?;
    if let Some(e) = store.snapshot_warning() {
        bail!("Не удалось записать резервный JSON. {e}")
    }
    drop(store);
    progress("Повторно открываю базу и проверяю оригиналы");
    let db = Store::open(&data)?;
    let reopened = db
        .load_workspace()?
        .context("Пустая база после сохранения")?;
    ensure!(
        // Compare the exact saved snapshot, then the identities read back from
        // SQLite. Serializing deserialized f64 values can change the last digit.
        fs::read(data.join("workspace.json"))? == serde_json::to_vec_pretty(&ws)?
            && ws
                .presentations
                .iter()
                .map(|p| &p.id)
                .eq(reopened.presentations.iter().map(|p| &p.id))
            && ws.native_sources == reopened.native_sources
            && ws
                .media
                .iter()
                .map(|m| &m.path)
                .eq(reopened.media.iter().map(|m| &m.path)),
        "Данные после открытия не совпали"
    );
    for id in reopened.native_sources.iter().map(|s| &s.id).chain(
        reopened
            .presentations
            .iter()
            .filter(|p| p.source_path.is_some())
            .map(|p| &p.id),
    ) {
        ensure!(
            db.load_native(id)?.is_some(),
            "В базе отсутствует оригинал {id}"
        );
    }
    let inventory = inventory(&reopened, &db)?;
    drop(db);
    let mut unique = HashSet::new();
    warnings.retain(|s| unique.insert(s.clone()));
    let report = Report {
        version: env!("CARGO_PKG_VERSION"),
        counts: counts(&ws, timers, templates, groups, captures),
        warnings,
        inventory,
        package: job.bundle,
        preview: job.check,
    };
    if !job.check {
        fs::write(root.join(REPORT), report.text())?;
        fs::write(
            root.join("Migration.json"),
            serde_json::to_vec_pretty(&report)?,
        )?;
        launcher(root)?;
        // The sibling temp directory lives on the same volume. SQLite handles
        // are closed and synced before the single publish operation.
        ensure!(!job.output.try_exists()?, "Папка результата уже занята");
        fs::rename(root, &job.output)
            .context("Не удалось опубликовать новый профиль. Проверьте доступ к папке")?;
        let _ = temp.keep();
    }
    Ok(report)
}

fn launcher(root: &Path) -> Result<()> {
    #[cfg(windows)]
    fs::write(
        root.join("Open Ekkya.cmd"),
        concat!(
            "@echo off\r\nsetlocal DisableDelayedExpansion\r\n",
            "set \"APP=%LOCALAPPDATA%\\Programs\\Ekkya Studio\\presenter.exe\"\r\n",
            "if exist \"%APP%\" (\r\n  start \"\" \"%APP%\" --data-dir \"%~dp0Studio\" --port 18186\r\n  exit /b\r\n)\r\n",
            "echo Open this folder in Ekkya Migrator and select your installed Ekkya Studio.\r\npause\r\n"
        ),
    )?;
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = root.join("Open Ekkya.command");
        fs::write(
            &path,
            "#!/bin/sh\nset -eu\ncd -P -- \"$(dirname \"$0\")\"\nexec /usr/bin/open -n -b ru.ekkya.Studio --args --data-dir \"$PWD/Studio\" --port 18186\n",
        )?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    let _ = root;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Result<(tempfile::TempDir, Request)> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("Документы/ProPresenter");
        let lib = source.join("Libraries/Песни");
        fs::create_dir_all(&lib)?;
        fs::write(
            lib.join("Гимн.pro"),
            include_bytes!("../../../crates/presenter-compat/tests/fixtures/schema-basic.pro"),
        )?;
        fs::create_dir_all(source.join("Media"))?;
        fs::write(
            source.join("Media/Фон.png"),
            include_bytes!("../../presenter/assets/app-icon.png"),
        )?;
        let output = tmp.path().join("Результат");
        Ok((
            tmp,
            Request {
                source,
                output,
                bundle: true,
                ..Default::default()
            },
        ))
    }

    #[test]
    fn dry_run_then_migrate_and_move_only_the_bundle() -> Result<()> {
        let (tmp, mut req) = sample()?;
        req.check = true;
        let preview = run(&req, |_| {})?;
        assert!(preview.preview && !req.output.exists());
        assert_eq!(preview.counts["Презентации"], 1);
        req.check = false;
        let first = run(&req, |_| {})?;
        assert_eq!(preview.counts, first.counts);
        assert!(req.output.join(REPORT).is_file());
        assert!(run(&req, |_| {}).is_err());
        let pkg = tmp.path().join("Другой компьютер.presenter");
        fs::rename(req.output.join(BUNDLE), &pkg)?;
        fs::remove_dir_all(&req.source)?;
        let verify = |dir: &Path| -> Result<()> {
            let store = Store::open(&dir.join(DATA))?;
            let ws = store.load_workspace()?.unwrap();
            assert_eq!(ws.libraries[0].presentation_ids[0], ws.presentations[0].id);
            assert!(
                ws.outputs
                    .iter()
                    .all(|o| !o.enabled && o.target == OutputTarget::Placeholder)
            );
            assert!(Path::new(&ws.media[0].path).starts_with(dunce::canonicalize(dir)?));
            assert_eq!(
                fs::read(&ws.media[0].path)?,
                include_bytes!("../../presenter/assets/app-icon.png")
            );
            assert_eq!(
                store.load_native(&ws.presentations[0].id)?.unwrap(),
                include_bytes!("../../../crates/presenter-compat/tests/fixtures/schema-basic.pro")
            );
            Ok(())
        };
        verify(&req.output)?;
        fs::remove_dir_all(&req.output)?;
        req.source = pkg;
        req.bundle = false;
        let second = run(&req, |_| {})?;
        assert_eq!(second.counts, first.counts);
        verify(&req.output)
    }

    #[test]
    fn refuses_overlap_existing_folder_bad_package_and_failed_staging() -> Result<()> {
        let (_tmp, mut req) = sample()?;
        req.output = req.source.join("out");
        assert!(run(&req, |_| {}).is_err());
        assert!(!req.output.exists());
        req.output = req.source.parent().unwrap().join("out");
        req.bundle = false;
        #[cfg(unix)]
        {
            let link = req.source.join("malformed");
            std::os::unix::fs::symlink(&req.source, &link)?;
            assert!(run(&req, |_| {}).is_err());
            fs::remove_file(link)?;
        }
        req.source = req.output.with_extension("presenter");
        fs::write(&req.source, b"no")?;
        assert!(run(&req, |_| {}).is_err());
        assert!(!req.output.exists());
        assert!(
            !fs::read_dir(req.output.parent().unwrap())?
                .flatten()
                .any(|p| p.file_name().to_string_lossy().starts_with(".ekkya-"))
        );
        Ok(())
    }

    #[test]
    fn malformed_timers_stay_archived_and_cannot_replace_the_good_documents() -> Result<()> {
        let (_tmp, req) = sample()?;
        fs::create_dir(req.source.join("Configuration"))?;
        fs::write(req.source.join("Configuration/Timers"), [0xff, 0xff])?;
        let report = run(&req, |_| {})?;
        assert_eq!(report.counts["Таймеры"], 0);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("Configuration/Timers"))
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires private Windows workspace"]
    fn real_windows_profile_survives_native_store_and_transfer() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut req = Request {
            source: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../reference/windows/workspace/ProPresenter"),
            output: tmp.path().join("local"),
            bundle: true,
            ..Default::default()
        };
        let first = run(&req, |_| {})?;
        eprintln!("{:?} / {} warnings", first.counts, first.warnings.len());
        assert_eq!(first.counts["Темы"], 23);
        assert_eq!(first.counts["Медиафайлы"], 17);
        assert_eq!(first.counts["Плейлисты"], 4);
        assert!(first.counts["Сценические макеты"] > 0);
        assert!(first.counts["Виды зала"] > 0);
        assert!(first.counts["Таймеры"] > 0);
        req.source = req.output.join(BUNDLE);
        req.output = tmp.path().join("restored");
        req.bundle = false;
        let second = run(&req, |_| {})?;
        assert_eq!(second.counts, first.counts);
        let restored = req.output.join(DATA);
        let store = Store::open(&restored)?;
        let ws = store.load_workspace()?.unwrap();
        let (live, workspace): (presenter_core::LiveState, Workspace) =
            serde_json::from_slice(&fs::read(restored.join("show-state/show-state.json"))?)?;
        assert!(live.timers.iter().all(|t| !t.running));
        assert!(live.outputs.iter().all(|o| !o.enabled));
        assert_eq!(ws.stage_layouts, workspace.stage_layouts);
        assert!(
            ws.media
                .iter()
                .all(|m| Path::new(&m.path).starts_with(&restored))
        );
        Ok(())
    }
}
