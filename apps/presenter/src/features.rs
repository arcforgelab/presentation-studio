use super::*;
use presenter_profile::{ConfigurationFile, NativeProfile};
#[path = "ui_arrangements.rs"]
mod arrangements;

#[derive(Default)]
pub(crate) struct Features {
    arrangement_editor: Option<arrangements::Draft>,
    pub playlist_editor: Option<crate::native_playlist_editor::PlaylistEditor>,
    pub timer_editor: Option<ShowTimer>,
    pub pending_outputs: HashMap<String, bool>,
    pub playback_selection: Option<(String, usize)>,
    pub profile: Option<NativeProfile>,
    profile_review: bool,
    theme_all_slides: bool,
    theme_media: bool,
    theme_query: String,
    pub(crate) theme_target: Option<String>,
    pub stage_selection: Option<String>,
    pub stage_object: Option<String>,
    pub show_sources: bool,
    pub profile_pending: bool,
    pub import_warnings: Vec<String>,
    pub show_import_report: bool,
}

impl Features {
    pub(crate) fn restore_sources(
        &mut self,
        workspace: &Workspace,
        store: Option<&presenter_store::Store>,
    ) {
        let Some(store) = store else {
            return;
        };
        let files: Vec<_> = ConfigurationFile::ALL
            .into_iter()
            .filter_map(|kind| {
                let source = workspace.native_sources.iter().find(|s| {
                    s.kind == "propresenter-configuration" && s.name == kind.filename()
                })?;
                store
                    .load_native(&source.id)
                    .ok()
                    .flatten()
                    .map(|bytes| (kind, bytes))
            })
            .collect();
        if !files.is_empty() {
            self.profile = NativeProfile::from_files(files).ok();
        }
    }
    pub(crate) fn load(directory: &std::path::Path) -> Self {
        let profile = std::fs::read(directory.join("active-profile.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok())
            .filter(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
            .and_then(|id| NativeProfile::load(&directory.join("native-profiles").join(id)).ok());
        Self {
            profile,
            theme_all_slides: true,
            ..Default::default()
        }
    }
}

impl App {
    pub(crate) fn import_workspace(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title(self.tr("Import workspace", "Импорт рабочей области"))
            .pick_folder()
        {
            self.import_path(path);
        }
    }
    pub(crate) fn export_native_bundle(&mut self) {
        let Some(p) = self.selected().cloned() else {
            return;
        };
        if p.category == "Theme" {
            self.status = self
                .tr(
                    "Select a presentation to export a media bundle.",
                    "Выберите презентацию для экспорта пакета с медиа.",
                )
                .into();
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.proBundle", p.name))
            .add_filter(
                "Native presentation and media ZIP (experimental)",
                &["proBundle", "zip"],
            )
            .save_file()
        {
            let result = (|| -> Result<_, String> {
                let bytes = self.native_bytes(&p)?;
                let doc =
                    presenter_compat::ProDocument::parse(&bytes).map_err(|e| e.to_string())?;
                presenter_compat::export_bundle(&doc, &p, &path).map_err(|e| e.to_string())
            })();
            match result {
                Ok(report) => {
                    self.features.import_warnings = report.warnings;
                    self.status = format!(
                        "{} {}",
                        self.tr(
                            "Native ZIP exported; media files:",
                            "Родной ZIP экспортирован; файлов медиа:"
                        ),
                        report.media_files
                    );
                }
                Err(error) => self.status = error,
            }
        }
    }
    pub(crate) fn import_powerpoint(&mut self, path: &std::path::Path) {
        let result = (|| -> Result<_, String> {
            if self.storage_error.is_some() {
                return Err("Workspace storage is unavailable".into());
            }
            let store = self.store.as_ref().ok_or("Storage unavailable")?;
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|e| e.to_string())?
                .take(256 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > 256 * 1024 * 1024 {
                return Err("PowerPoint exceeds 256 MiB".into());
            }
            let report = presenter_pptx::import_bytes(
                &bytes,
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("PowerPoint"),
                &self.data_dir.join("assets"),
            )
            .map_err(|e| e.to_string())?;
            let source = NativeSource {
                id: format!("pptx-original-{}", report.presentation.id),
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                kind: "powerpoint-original".into(),
            };
            store
                .save_native(&source.id, &bytes)
                .map_err(|e| e.to_string())?;
            Ok((report, source))
        })();
        match result {
            Ok((report, source)) => {
                self.checkpoint();
                self.selected_presentation = self.workspace.presentations.len();
                self.selected_slide = 0;
                self.selected_object = None;
                self.workspace.presentations.push(report.presentation);
                self.reveal_added_presentation(self.selected_presentation, false);
                self.workspace.native_sources.push(source);
                self.status = format!(
                    "{} {} {}",
                    self.tr(
                        "PowerPoint imported as editable objects.",
                        "PowerPoint импортирован как редактируемые объекты."
                    ),
                    self.tr("Warnings:", "Замечаний:"),
                    report.warnings.len()
                );
                self.features.import_warnings = report.warnings;
            }
            Err(error) => self.status = error,
        }
    }
    pub(crate) fn play_order(&self) -> Vec<usize> {
        self.selected()
            .map(|p| arrangement_order(p, p.selected_arrangement.as_deref()))
            .unwrap_or_default()
    }
    pub(crate) fn take_order_position(&mut self, position: usize) {
        let order = self.play_order();
        if let Some(p) = self.selected()
            && let Some(index) = order.get(position).copied()
            && let Some(slide) = p.slides.get(index)
        {
            if slide.behavior.disabled {
                return;
            }
            let id = p.id.clone();
            let enabled = |i: &usize| !p.slides[order[*i]].behavior.disabled;
            let next_pos = (position + 1..order.len()).find(enabled).or_else(|| {
                if slide.behavior.loop_to_first {
                    (0..position).find(enabled)
                } else {
                    None
                }
            });
            let next = next_pos.map(|i| &p.slides[order[i]]);
            let advance =
                slide
                    .behavior
                    .advance_ms
                    .zip(next_pos)
                    .map(|(ms, i)| ui::cues::Advance {
                        presentation: id.clone(),
                        source: slide.id.clone(),
                        destination: p.slides[order[i]].id.clone(),
                        position: i,
                        occurrence: self.ui_state.library_occurrence.clone(),
                        armed: Instant::now(),
                        delay: Duration::from_millis(ms.max(100) as u64),
                        observed: false,
                    });
            let destination = p.announcement;
            let occurrence = self
                .ui_state
                .library_occurrence
                .as_ref()
                .map(|(list, index)| (list.clone(), *index, slide.id.clone(), position));
            let channel = if destination {
                Some(presenter_media::transport::Channel::Announcements)
            } else {
                slide.media.as_ref().map(|m| {
                    if m.kind == MediaKind::Audio {
                        presenter_media::transport::Channel::Audio
                    } else {
                        presenter_media::transport::Channel::Background
                    }
                })
            };
            self.client.command(p.cue(slide, next));
            self.run_slide_actions(&slide.id);
            if !destination {
                self.ui_state.advance = advance;
            }
            self.ui_state.transport_focus = None;
            if self.client.connected() {
                if destination {
                    self.ui_state.live_announcement_occurrence = occurrence;
                } else {
                    self.ui_state.live_occurrence = occurrence;
                }
                if let Some(channel) = channel {
                    self.ui_state.transport = channel;
                }
            }
            self.selected_slide = index;
            self.selected_object = None;
            self.ui_state.slide_selection.clear();
            self.features.playback_selection = Some((id, position));
        }
    }

    pub(crate) fn import_profile(&mut self) {
        if self.storage_error.is_some() {
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .set_title(self.tr(
                "Select a legacy workspace folder",
                "Выберите папку с библиотекой и настройками",
            ))
            .pick_folder()
        {
            match NativeProfile::load(&path) {
                Ok(profile) => {
                    self.features.profile = Some(profile);
                    self.features.profile_review = true;
                }
                Err(error) => self.status = error.to_string(),
            }
        }
    }

    pub(crate) fn apply_profile(&mut self) -> Result<(), String> {
        let profile = self
            .features
            .profile
            .as_ref()
            .ok_or("No configuration selected")?;
        if self.storage_error.is_some() {
            return Err("Workspace storage is unavailable".into());
        }
        let outputs = profile.to_core_outputs();
        if outputs.is_empty() {
            return Err("No supported logical screens in the configuration".into());
        }
        let timers = profile.paused_timers();
        let layouts = profile.to_core_stage_layouts();
        let assignments = profile.to_core_stage_assignments();
        let id = new_id();
        let directory = self
            .data_dir
            .join("native-profiles")
            .join(&id)
            .join("Configuration");
        let store = self.store.as_ref().ok_or("Storage unavailable")?;
        let mut sources = Vec::new();
        for kind in ConfigurationFile::ALL {
            if let Some(bytes) = profile.original_file(kind) {
                presenter_store::atomic_write(&directory.join(kind.filename()), bytes)
                    .map_err(|e| e.to_string())?;
                let source_id = format!("native-config-{id}-{}", kind.filename());
                store
                    .save_native(&source_id, bytes)
                    .map_err(|e| e.to_string())?;
                sources.push(NativeSource {
                    id: source_id,
                    name: kind.filename().into(),
                    kind: "propresenter-configuration".into(),
                });
            }
        }
        self.checkpoint();
        self.features.pending_outputs.clear();
        self.workspace.outputs = outputs.clone();
        self.workspace.stage_layouts = layouts.clone();
        self.workspace.stage_assignments = assignments.clone();
        self.workspace
            .native_sources
            .retain(|source| source.kind != "propresenter-configuration");
        self.workspace.native_sources.extend(sources);
        self.save();
        if self.dirty {
            return Err(self.status.clone());
        }
        presenter_store::atomic_write(
            &self.data_dir.join("active-profile.json"),
            &serde_json::to_vec(&id).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        self.client.command(Command::SetOutputs { outputs });
        self.client.command(Command::SetStageLayouts {
            layouts,
            assignments,
        });
        for timer in timers {
            self.client.command(Command::SetTimer { timer });
        }
        self.status = self
            .tr(
                "Configuration imported. Assign and enable outputs in Screens.",
                "Конфигурация импортирована. Назначьте и включите выходы в настройке экранов.",
            )
            .into();
        Ok(())
    }

    pub(crate) fn feature_dialogs(&mut self, ctx: &egui::Context) {
        self.theme_dialog(ctx);
        self.arrangement_dialog(ctx);
        if !self.ui_state.desktop_layout || self.features.profile_pending || !self.show_stage_editor
        {
            self.stage_editor_dialog(ctx);
        }
        self.sources_dialog(ctx);
        self.native_playlist_dialog(ctx);
        self.countdown_editor_dialog(ctx);
        if self.features.show_import_report {
            let mut open = true;
            egui::Window::new(self.tr("Import / export report", "Отчёт импорта / экспорта"))
                .open(&mut open)
                .default_size([760.0, 490.0])
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if self.features.import_warnings.is_empty() {
                            ui.label(self.tr(
                                "No warnings in the latest operation.",
                                "В последней операции замечаний нет.",
                            ));
                        }
                        for warning in &self.features.import_warnings {
                            ui.label(warning);
                            ui.separator();
                        }
                    });
                });
            self.features.show_import_report = open;
        }
        if self.features.profile_review {
            let mut open = true;
            let title = self
                .tr(
                    "Import screen and timer settings",
                    "Импорт настроек экранов и таймеров",
                )
                .to_owned();
            let mut apply = false;
            egui::Window::new(title).open(&mut open).default_size([670.0, 540.0]).show(ctx, |ui| {
                if let Some(profile) = &self.features.profile {
                    let summary = profile.summary();
                    ui.label(self.tr("Native configuration originals are kept for recovery.", "Исходные файлы конфигурации сохраняются для восстановления."));
                    for version in &summary.application_versions { ui.small(format!("{} {}.{}.{} ({})",self.tr("Source version","Версия источника"),version.major, version.minor, version.patch, version.build)); }
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        ui.strong(self.tr("Screens", "Экраны"));
                        for screen in &summary.screens {
                            ui.label(format!("{} · {:?} · {:?}", screen.name, screen.role, screen.arrangement));
                            for output in &screen.outputs { ui.small(format!("{} × {} · {}", output.width, output.height, output.name)); }
                        }
                        ui.separator(); ui.strong(self.tr("Timers", "Таймеры"));
                        for timer in profile.paused_timers() {
                            let caption=match timer.kind(){
                                TimerKind::Countdown=>self.tr("Countdown timer","Таймер обратного отсчета"),
                                TimerKind::Clock=>self.tr("Countdown to time","Отсчет до времени"),
                                TimerKind::Elapsed=>self.tr("Elapsed time","Прошедшее время"),
                            };
                            let time=if let Some(m)=timer.local_minute{format!("{:02}:{:02}:{:02}",m/60,m%60,timer.timing.local_second)}else{format_stage_timer(&timer,StageTimerFormat::HoursMinutesSeconds)};
                            ui.label(format!("{} · {}  {}",timer.name,caption,time));
                        }
                        ui.separator(); ui.strong(self.tr("Stage layouts", "Сценические макеты"));
                        for layout in &summary.stage_layouts { ui.label(format!("{} · {}", layout.slide.name, layout.elements.len())); }
                        for warning in &summary.warnings { ui.small(warning); }
                    });
                    ui.separator();
                    ui.label(self.tr("Imported outputs start as disabled placeholders. Timers start paused.",
                        "Импортированные выходы создаются отключёнными. Все таймеры создаются на паузе."));
                    apply = ui.add_enabled(self.client.snapshot().connected, egui::Button::new(self.tr("Import screens, Stage and timers", "Импортировать экраны, Stage и таймеры"))).clicked();
                }
            });
            if apply {
                match self.apply_profile() {
                    Ok(()) => open = false,
                    Err(error) => self.status = error,
                }
            }
            self.features.profile_review = open;
        }
    }

    fn stored_profile_for_source(&self, source: &NativeSource) -> Result<NativeProfile, String> {
        if source.kind != "propresenter-configuration"
            || !self.workspace.native_sources.contains(source)
        {
            return Err(
                "The selected configuration source is not attached to this workspace".into(),
            );
        }
        let kind = match source.name.as_str() {
            "Stage" => ConfigurationFile::Stage,
            "Timers" => ConfigurationFile::Timers,
            _ => return Err("This configuration export is unsupported".into()),
        };
        let workspaces: Vec<_> = self
            .workspace
            .native_sources
            .iter()
            .filter(|entry| entry.kind == "propresenter-configuration" && entry.name == "Workspace")
            .collect();
        if workspaces.len() != 1 {
            return Err("The original Workspace source is missing or ambiguous".into());
        }
        let store = self.store.as_ref().ok_or("Storage unavailable")?;
        let mut files = vec![];
        for (kind, entry) in [
            (ConfigurationFile::Workspace, workspaces[0]),
            (kind, source),
        ] {
            let bytes = store
                .load_native(&entry.id)
                .map_err(|error| error.to_string())?
                .ok_or("Required original source is missing")?;
            files.push((kind, bytes));
        }
        NativeProfile::from_files(files).map_err(|error| error.to_string())
    }

    fn sources_dialog(&mut self, ctx: &egui::Context) {
        if !self.features.show_sources {
            return;
        }
        let mut open = true;
        let mut export = None;
        let mut edit = None;
        let mut export_stage = None;
        let mut export_timers = None;
        let sources = self.workspace.native_sources.clone();
        let title = self
            .tr("Original import files", "Исходные файлы импорта")
            .to_owned();
        egui::Window::new(title)
            .open(&mut open)
            .default_size([760.0, 460.0])
            .show(ctx, |ui| {
                ui.label(self.tr(
                    "These originals preserve information beyond the editable projection.",
                    "Эти исходники сохраняют данные, не представленные в редактируемой модели.",
                ));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for source in &sources {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(&source.name);
                            ui.small(match source.kind.as_str() {
                                "propresenter-playlist" => {
                                    self.tr("Imported playlist", "Импортированный плейлист")
                                }
                                "propresenter-configuration" => {
                                    self.tr("Imported settings", "Импортированные настройки")
                                }
                                "font" => self.tr("Embedded font", "Встроенный шрифт"),
                                "powerpoint" => "PowerPoint",
                                _ => &source.kind,
                            });
                            if ui
                                .button(self.tr("Export original…", "Экспорт исходника…"))
                                .clicked()
                            {
                                export = Some((source.clone(), false));
                            }
                            if source.kind == "propresenter-playlist"
                                && ui
                                    .button(self.tr(
                                        "Export with current playlist names…",
                                        "Экспорт с текущими именами плейлистов…",
                                    ))
                                    .clicked()
                            {
                                export = Some((source.clone(), true));
                            }
                            if source.kind == "propresenter-playlist"
                                && ui
                                    .button(self.tr("Edit tree…", "Редактировать дерево…"))
                                    .clicked()
                            {
                                edit = Some(source.clone());
                            }
                            if source.kind == "propresenter-configuration"
                                && source.name == "Stage"
                                && ui
                                    .button(
                                        self.tr(
                                            "Export edited Stage…",
                                            "Экспорт изменённого Stage…",
                                        ),
                                    )
                                    .clicked()
                            {
                                export_stage = Some(source.clone());
                            }
                            if source.kind == "propresenter-configuration"
                                && source.name == "Timers"
                                && ui
                                    .button(
                                        self.tr(
                                            "Export timer settings…",
                                            "Экспорт настроек таймеров…",
                                        ),
                                    )
                                    .clicked()
                            {
                                export_timers = Some(source.clone());
                            }
                        });
                    }
                    if sources.is_empty() {
                        ui.label(self.tr(
                            "No additional source files.",
                            "Дополнительных исходников нет.",
                        ));
                    }
                });
            });
        if let Some(source) = edit {
            let result = self
                .store
                .as_ref()
                .ok_or("Storage unavailable".to_owned())
                .and_then(|store| store.load_native(&source.id).map_err(|e| e.to_string()))
                .and_then(|bytes| bytes.ok_or("Required original source is missing".to_owned()))
                .and_then(|bytes| {
                    crate::native_playlist_editor::PlaylistEditor::new(source.name, &bytes)
                });
            match result {
                Ok(editor) => self.features.playlist_editor = Some(editor),
                Err(error) => self.status = error,
            }
        }
        if let Some(source) = export_stage {
            let result = self.stored_profile_for_source(&source).and_then(|profile| {
                profile
                    .export_stage(&self.workspace.stage_layouts)
                    .map_err(|e| e.to_string())
            });
            match result {
                Ok(bytes) => {
                    if let Some(path) = rfd::FileDialog::new().set_file_name("Stage").save_file() {
                        if let Err(error) = presenter_store::atomic_write(&path, &bytes) {
                            self.status = error.to_string();
                        } else {
                            self.status = self
                                .tr(
                                    "Stage configuration exported.",
                                    "Конфигурация Stage экспортирована.",
                                )
                                .into();
                        }
                    }
                }
                Err(error) => self.status = error,
            }
        }
        if let Some(source) = export_timers {
            let result = self.stored_profile_for_source(&source).and_then(|profile| {
                let timer_ids: std::collections::HashSet<_> = profile
                    .paused_timers()
                    .into_iter()
                    .map(|timer| timer.id)
                    .collect();
                let timers: Vec<_> = self
                    .client
                    .snapshot()
                    .state
                    .timers
                    .into_iter()
                    .filter(|timer| timer_ids.contains(&timer.id))
                    .collect();
                profile
                    .export_countdowns(&timers)
                    .map_err(|e| e.to_string())
            });
            match result {
                Ok(bytes) => {
                    if let Some(path) = rfd::FileDialog::new().set_file_name("Timers").save_file() {
                        match presenter_store::atomic_write(&path, &bytes) {
                            Ok(()) => {
                                self.status = self
                                    .tr(
                                        "Timer settings exported.",
                                        "Настройки таймеров экспортированы.",
                                    )
                                    .into()
                            }
                            Err(error) => self.status = error.to_string(),
                        }
                    }
                }
                Err(error) => self.status = error,
            }
        }
        if let Some((source, rename)) = export {
            let result = (|| -> Result<(), String> {
                let store = self.store.as_ref().ok_or("Storage unavailable")?;
                let mut bytes = store
                    .load_native(&source.id)
                    .map_err(|e| e.to_string())?
                    .ok_or("Required original source is missing")?;
                if rename {
                    let document = presenter_compat::ProPlaylistDocument::parse(&bytes)
                        .map_err(|e| e.to_string())?;
                    let mut ids = std::collections::HashSet::new();
                    playlist_ids(document.root(), &mut ids);
                    let names = self
                        .workspace
                        .playlists
                        .iter()
                        .filter(|p| ids.contains(&p.id))
                        .map(|p| (p.id.clone(), p.name.clone()))
                        .collect();
                    bytes = document.export_renamed(&names).map_err(|e| e.to_string())?;
                }
                let name = source.name.replace(['/', '\\'], "_");
                if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
                    presenter_store::atomic_write(&path, &bytes).map_err(|e| e.to_string())?;
                }
                Ok(())
            })();
            if let Err(error) = result {
                self.status = error;
            }
        }
        self.features.show_sources = open;
    }

    fn theme_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_theme_picker {
            return;
        }
        if self.ui_state.desktop_layout {
            self.desktop_gallery(ctx);
            return;
        }
        let mut open = true;
        let mut apply = None;
        let mut edit_theme = None;
        let mut theme_command = None;
        if self.features.theme_target.is_none() {
            self.features.theme_target = self
                .selected()
                .filter(|p| p.category != "Theme")
                .map(|p| p.id.clone());
        }
        let title = self.tr("Themes", "Темы").to_owned();
        let themes: Vec<_> = self
            .workspace
            .presentations
            .iter()
            .filter(|p| p.category == "Theme")
            .cloned()
            .collect();
        egui::Window::new(title)
            .id(egui::Id::new("theme_gallery_window"))
            .open(&mut open)
            .default_size([790.0, 570.0])
            .max_size(
                (ctx.content_rect().size() - egui::vec2(24.0, 48.0)).max(egui::vec2(280.0, 220.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .button(self.tr("Import theme…", "Импортировать тему…"))
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter(self.tr("Theme", "Тема"), &["proTheme", "zip"])
                            .pick_file()
                    {
                        self.import_path(path);
                    }
                    if ui
                        .button(self.tr("Import Theme folder…", "Папка с файлом Theme…"))
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                    {
                        self.import_path(path.join("Theme"));
                    }
                    if ui
                        .add_enabled(
                            self.selected().is_some(),
                            egui::Button::new(
                                self.tr("Create from selected", "Создать из выбранного"),
                            ),
                        )
                        .clicked()
                        && let Some(mut theme) = self.selected().cloned()
                    {
                        self.checkpoint();
                        theme.id = new_id();
                        theme.name = format!("{} — {}", theme.name, self.tr("Theme", "Тема"));
                        theme.category = "Theme".into();
                        theme.announcement = false;
                        theme.source_path = None;
                        theme.arrangements.clear();
                        theme.selected_arrangement = None;
                        for slide in &mut theme.slides {
                            slide.id = new_id();
                            slide.notes.clear();
                            slide.transition_ms = 350;
                            for object in &mut slide.objects {
                                object.renew_id();
                            }
                        }
                        self.workspace.presentations.push(theme);
                    }
                });
                ui.text_edit_singleline(&mut self.features.theme_query);
                let mut target = self.features.theme_target.clone().unwrap_or_default();
                egui::ComboBox::from_id_salt("theme_target_presentation")
                    .selected_text(
                        self.workspace
                            .presentations
                            .iter()
                            .find(|p| p.id == target)
                            .map_or(
                                self.tr("Choose a presentation", "Выберите презентацию"),
                                |p| p.name.as_str(),
                            ),
                    )
                    .show_ui(ui, |ui| {
                        for p in self
                            .workspace
                            .presentations
                            .iter()
                            .filter(|p| p.category != "Theme")
                        {
                            ui.selectable_value(&mut target, p.id.clone(), &p.name);
                        }
                    });
                self.features.theme_target = (!target.is_empty()).then_some(target);
                let entire_label = self.tr("Entire presentation", "Вся презентация");
                let media_label = self.tr("Include media actions", "Применять медиа");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.features.theme_all_slides, entire_label);
                    ui.checkbox(&mut self.features.theme_media, media_label);
                });
                ui.separator();
                let query = self.features.theme_query.to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(ui.available_height().max(80.0))
                    .show(ui, |ui| {
                        let card_width = 170.0;
                        let gap = ui.spacing().item_spacing.x;
                        let columns = ((ui.available_width() + gap) / (card_width + gap))
                            .floor()
                            .max(1.0) as usize;
                        for theme in &themes {
                            if !theme.name.to_lowercase().contains(&query) {
                                continue;
                            }
                            ui.strong(&theme.name);
                            for row in theme.slides.chunks(columns) {
                                ui.horizontal_top(|ui| {
                                    for slide in row {
                                        ui.vertical(|ui| {
                                            ui.set_width(card_width);
                                            let (rect, response) = ui.allocate_exact_size(
                                                egui::vec2(card_width, 112.0),
                                                egui::Sense::click(),
                                            );
                                            if ui.is_rect_visible(rect) {
                                                ui.painter().rect_filled(
                                                    rect,
                                                    0.0,
                                                    egui::Color32::from_gray(20),
                                                );
                                                self.renderer.paint_slide(
                                                    ui,
                                                    rect.shrink(4.0),
                                                    slide,
                                                    &RenderOptions::default(),
                                                );
                                            }
                                            ui.add_sized(
                                                [card_width, 18.0],
                                                egui::Label::new(
                                                    egui::RichText::new(&slide.name).small(),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(&slide.name);
                                            response.context_menu(|ui| {
                                                if ui
                                                    .button(self.tr(
                                                        "Edit theme slide…",
                                                        "Редактировать слайд темы…",
                                                    ))
                                                    .clicked()
                                                {
                                                    edit_theme =
                                                        Some((theme.id.clone(), slide.id.clone()));
                                                    ui.close();
                                                }
                                                if ui
                                                    .button(
                                                        self.tr(
                                                            "Theme properties…",
                                                            "Свойства темы…",
                                                        ),
                                                    )
                                                    .clicked()
                                                {
                                                    theme_command = Some((theme.id.clone(), 0));
                                                    ui.close();
                                                }
                                                if ui
                                                    .button(
                                                        self.tr(
                                                            "Duplicate theme",
                                                            "Дублировать тему",
                                                        ),
                                                    )
                                                    .clicked()
                                                {
                                                    theme_command = Some((theme.id.clone(), 1));
                                                    ui.close();
                                                }
                                            });
                                            if response.double_clicked() {
                                                edit_theme =
                                                    Some((theme.id.clone(), slide.id.clone()));
                                            } else if response.clicked() {
                                                apply = Some(slide.clone());
                                            }
                                        });
                                    }
                                });
                            }
                            ui.separator();
                        }
                        if themes.is_empty() {
                            ui.label(self.tr(
                                "Import a native theme or create one from a presentation.",
                                "Импортируйте родную тему или создайте её из презентации.",
                            ));
                        }
                    });
            });
        if let Some(template) = apply
            && let Some(target) = self.features.theme_target.as_ref().and_then(|id| {
                self.workspace
                    .presentations
                    .iter()
                    .position(|p| &p.id == id)
            })
        {
            self.checkpoint();
            let all = self.features.theme_all_slides;
            let media = self.features.theme_media;
            self.selected_presentation = target;
            let p = &mut self.workspace.presentations[target];
            for (index, slide) in p.slides.iter_mut().enumerate() {
                if all || index == self.selected_slide {
                    *slide = themed_slide(slide, &template, media);
                }
            }
            self.status = self.tr("Theme applied", "Тема применена").into();
            open = false;
        }
        if let Some((id, action)) = theme_command
            && let Some(index) = self.workspace.presentations.iter().position(|p| p.id == id)
        {
            if action == 0 {
                self.open_presentation_properties(index);
            } else {
                self.duplicate_presentation(index);
            }
        }
        if let Some((id, slide_id)) = edit_theme
            && let Some(index) = self.workspace.presentations.iter().position(|p| p.id == id)
        {
            self.select_document(index);
            self.selected_slide = self.workspace.presentations[index]
                .slides
                .iter()
                .position(|s| s.id == slide_id)
                .unwrap_or(0);
            self.mode = Mode::Edit;
            open = false;
        }
        self.show_theme_picker = open;
        if !open {
            self.features.theme_target = None;
        }
    }

    fn arrangement_dialog(&mut self, ctx: &egui::Context) {
        self.arrangements_window(ctx);
    }
}

pub(crate) fn arrangement_order(p: &Presentation, active: Option<&str>) -> Vec<usize> {
    match active.and_then(|id| p.arrangements.iter().find(|a| a.id == id)) {
        Some(arrangement) => arrangement
            .groups
            .iter()
            .flat_map(|group| {
                p.slides
                    .iter()
                    .enumerate()
                    .filter_map(move |(i, s)| (&s.group == group).then_some(i))
            })
            .collect(),
        None => (0..p.slides.len()).collect(),
    }
}

fn playlist_ids(
    node: &presenter_compat::NativePlaylistNode,
    ids: &mut std::collections::HashSet<String>,
) {
    ids.insert(node.id.clone());
    for child in &node.children {
        playlist_ids(child, ids);
    }
}

pub(crate) use presenter_core::themed_slide;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn applying_theme_keeps_slide_artwork_and_does_not_duplicate_decorations() {
        let mut source = Slide::text("Source", "Original content", "");
        let artwork = SlideObject {
            builds: Default::default(),
            appearance: Default::default(),
            id: new_id(),
            name: "Slide logo".into(),
            rect: Default::default(),
            rotation: 12.0,
            visible: true,
            fill: None,
            content: ObjectContent::Image {
                path: "/managed/logo.png".into(),
                opacity: 0.8,
            },
        };
        source.objects.push(artwork.clone());
        let mut theme = Slide::text("Theme", "Template", "");
        let mut decoration = artwork.clone();
        decoration.id = new_id();
        decoration.name = "Theme decoration".into();
        theme.objects.insert(0, decoration);
        let first = themed_slide(&source, &theme, false);
        assert!(first.objects.contains(&artwork));
        assert_eq!(first.plain_text(), "Original content");
        let second = themed_slide(&first, &theme, false);
        assert!(second.objects.contains(&artwork));
        assert_eq!(second.objects.len(), first.objects.len());
    }
    #[test]
    fn applying_theme_keeps_overflowing_text_in_the_last_slot() {
        let mut source = Slide::text("Source", "A", "");
        for value in ["B", "C"] {
            source
                .objects
                .push(Slide::text("", value, "").objects.remove(0));
        }
        let mut theme = Slide::text("Theme", "placeholder", "");
        theme
            .objects
            .push(Slide::text("", "placeholder2", "").objects.remove(0));
        let result = themed_slide(&source, &theme, false);
        assert_eq!(result.plain_text(), "A\nB\nC");
        theme.objects.clear();
        assert_eq!(themed_slide(&source, &theme, false).plain_text(), "A\nB\nC");
    }
    #[test]
    #[ignore = "requires the private Windows Documents configuration supplied by the user"]
    fn native_profile_sources_and_stage_survive_portable_workspace() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter");
        let directory = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            directory.path().into(),
            0,
            false,
            None,
            false,
            false,
        );
        app.features.profile = Some(NativeProfile::load(&root).unwrap());
        app.apply_profile().unwrap();
        assert_eq!(app.workspace.native_sources.len(), 5);
        assert_eq!(app.workspace.stage_layouts.len(), 2);
        assert!(app.workspace.outputs.iter().all(|o| !o.enabled));
        let archive = directory.path().join("profile.presenter");
        app.store
            .as_ref()
            .unwrap()
            .export_bundle(&archive, &app.workspace)
            .unwrap();
        let destination = tempfile::tempdir().unwrap();
        let mut reopened = App::open(
            &egui::Context::default(),
            destination.path().into(),
            0,
            false,
            None,
            false,
            false,
        );
        reopened.open_bundle(archive);
        assert_eq!(
            reopened.workspace.stage_layouts,
            app.workspace.stage_layouts
        );
        assert_eq!(
            reopened
                .features
                .profile
                .as_ref()
                .unwrap()
                .inspection()
                .original_bytes,
            21022
        );
        for source in &app.workspace.native_sources {
            assert_eq!(
                app.store.as_ref().unwrap().load_native(&source.id).unwrap(),
                reopened
                    .store
                    .as_ref()
                    .unwrap()
                    .load_native(&source.id)
                    .unwrap()
            );
        }
    }
    #[test]
    fn theme_gallery_keeps_many_long_named_cards_inside_window_width() {
        let directory = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        app.workspace.language = "en".into();
        let mut theme = app.workspace.presentations[0].clone();
        theme.id = "gallery-width-test".into();
        theme.name = "Many templates".into();
        theme.category = "Theme".into();
        theme.slides=(0..12).map(|index|Slide::text(&format!("Template {index}: a deliberately long caption that must not expand its card"),"Body","Group")).collect();
        app.workspace.presentations.push(theme);
        app.show_theme_picker = true;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 680.0));
        let mut cards = Vec::new();
        for _ in 0..4 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |_| app.theme_dialog(&ctx),
            );
            cards = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Rect(rect)
                        if rect.rect.size() == egui::vec2(170.0, 112.0) =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
        }
        let window = ctx
            .memory(|memory| memory.area_rect(egui::Id::new("theme_gallery_window")))
            .unwrap();
        assert!(
            window.width() <= screen.width(),
            "Gallery window expanded beyond viewport: {window:?}"
        );
        assert!(cards.len() >= 4, "Expected multiple visible theme cards");
        assert!(
            cards
                .iter()
                .all(|card| card.left() >= window.left() && card.right() <= window.right()),
            "A card is outside the gallery's horizontal bounds: {cards:?}"
        );
    }
    #[test]
    fn next_tracks_repeated_arrangement_positions_and_manual_overrides() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            directory.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        app.selected_presentation = 1;
        app.workspace.presentations[1]
            .arrangements
            .push(Arrangement {
                id: "set".into(),
                name: "Set".into(),
                groups: vec!["Chorus".into(), "Verse 1".into(), "Chorus".into()],
            });
        app.workspace.presentations[1].selected_arrangement = Some("set".into());
        app.take_order_position(0);
        assert_eq!(app.selected_slide, 1);
        app.next(1);
        assert_eq!(app.selected_slide, 3);
        app.next(1);
        assert_eq!(app.selected_slide, 0);
        app.next(1);
        assert_eq!(app.selected_slide, 1);
        app.next(1);
        assert_eq!(app.selected_slide, 3);
        app.take(5);
        assert_eq!(app.selected_slide, 5);
        app.next(1);
        assert_eq!(app.selected_slide, 1);
    }
    #[test]
    fn repeated_groups_expand_in_requested_order_without_mutating_original() {
        let mut p = Workspace::demo().presentations.remove(1);
        p.arrangements.push(Arrangement {
            id: "set".into(),
            name: "Set".into(),
            groups: vec!["Chorus".into(), "Verse 1".into(), "Chorus".into()],
        });
        assert_eq!(arrangement_order(&p, Some("set")), [1, 3, 0, 1, 3]);
        assert_eq!(arrangement_order(&p, None), [0, 1, 2, 3, 4, 5]);
        assert_eq!(p.slides[0].group, "Verse 1");
    }
    #[test]
    fn applying_theme_preserves_content_and_scales_without_live_mutation() {
        let source = Slide::text("Original", "Текст\nSecond line", "Verse");
        let mut template = Slide::text("Theme", "PLACEHOLDER", "Theme");
        template.width = 960.0;
        template.height = 540.0;
        template.objects[0].rect = presenter_core::Rect {
            x: 10.0,
            y: 20.0,
            width: 400.0,
            height: 100.0,
        };
        if let ObjectContent::Text { text } = &mut template.objects[0].content {
            text.font_size = 30.0;
            text.bold = true;
        }
        let applied = themed_slide(&source, &template, false);
        assert_eq!(applied.id, source.id);
        assert_eq!(applied.group, "Verse");
        assert_eq!(applied.plain_text(), source.plain_text());
        assert_eq!(source.objects[0].rect.x, 160.0);
        assert_eq!(applied.objects[0].id, source.objects[0].id);
        assert_eq!(applied.objects[0].rect.x, 20.0);
        if let ObjectContent::Text { text } = &applied.objects[0].content {
            assert_eq!(text.font_size, 60.0);
            assert!(text.bold);
        }
    }
}

#[cfg(test)]
mod native_export_source_tests {
    use super::*;
    #[test]
    fn exports_bind_to_the_clicked_retained_source_even_when_import_review_has_another_profile() {
        use presenter_compat::wire::Message;
        fn timer_bytes(id: &str) -> Vec<u8> {
            let mut uuid = Message::default();
            uuid.set_text(1, id);
            let mut duration = Message::default();
            duration.set_double(1, 60.);
            let mut config = Message::default();
            config.set_child(1, &duration);
            let mut timer = Message::default();
            timer.set_child(1, &uuid);
            timer.set_text(2, id);
            timer.set_child(10, &config);
            let mut doc = Message::default();
            doc.push(3, 2, timer.encode());
            doc.encode()
        }
        let directory = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            directory.path().into(),
            0,
            false,
            None,
            false,
            false,
        );
        let workspace = NativeSource {
            id: new_id(),
            name: "Workspace".into(),
            kind: "propresenter-configuration".into(),
        };
        let timers = NativeSource {
            id: new_id(),
            name: "Timers".into(),
            kind: "propresenter-configuration".into(),
        };
        let original = timer_bytes("original-a");
        app.store
            .as_ref()
            .unwrap()
            .save_native(&workspace.id, &[])
            .unwrap();
        app.store
            .as_ref()
            .unwrap()
            .save_native(&timers.id, &original)
            .unwrap();
        app.workspace.native_sources = vec![workspace.clone(), timers.clone()];
        app.features.profile = Some(
            NativeProfile::from_files([
                (ConfigurationFile::Workspace, vec![]),
                (ConfigurationFile::Timers, timer_bytes("unapplied-b")),
            ])
            .unwrap(),
        );
        let selected = app.stored_profile_for_source(&timers).unwrap();
        assert_eq!(
            selected.original_file(ConfigurationFile::Timers).unwrap(),
            original
        );
        assert_eq!(selected.paused_timers()[0].id, "original-a");
        app.workspace.native_sources.push(workspace);
        assert!(app.stored_profile_for_source(&timers).is_err());
        app.workspace.native_sources.clear();
        assert!(app.stored_profile_for_source(&timers).is_err());
    }
}
