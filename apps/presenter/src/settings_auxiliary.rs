//! Secondary dialogs and the workspace selector. Workspaces share a managed
//! asset directory, but their active documents and search indexes are isolated.
use super::*;
use egui::{Align, Align2, Context, Sense, Stroke, StrokeKind, vec2};
use std::{collections::HashSet, path::Path};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Operation {
    New,
    Copy,
    Rename,
    Archive,
}
#[derive(Default)]
pub(super) struct Manager {
    slots: Vec<presenter_store::LocalWorkspace>,
    archived: Vec<presenter_store::LocalWorkspace>,
    selected: usize,
    name: String,
    operation: Option<Operation>,
    error: Option<String>,
    focus: bool,
}
impl Manager {
    fn refresh(&mut self, store: &presenter_store::Store) -> Result<(), String> {
        self.slots = store.workspaces().map_err(|e| e.to_string())?;
        self.archived = store.archived_slots().map_err(|e| e.to_string())?;
        self.selected = self.selected.min(self.slots.len().saturating_sub(1));
        Ok(())
    }
}

impl App {
    pub(crate) fn export_legacy(
        &self,
        workspace: &Workspace,
        parent: &Path,
    ) -> Result<PathBuf, String> {
        presenter_compat::export_legacy_directory(workspace, parent, |p| {
            self.native_bytes(p)
                .map_err(presenter_compat::CompatError::Unsupported)
        })
        .map_err(|e| e.to_string())
    }
    pub(crate) fn switch_workspace(&mut self, id: &str) -> Result<(), String> {
        if self.dirty {
            self.save();
            if self.dirty {
                return Err(self.status.clone());
            }
        }
        let store = self.store.as_ref().ok_or("No workspace storage")?;
        if self.imports.busy() {
            return Err(self
                .tr(
                    "Finish or cancel the import first.",
                    "Дождитесь завершения импорта или отмените его.",
                )
                .into());
        }
        let workspace = store.switch_slot(id).map_err(|e| e.to_string())?;
        self.workspace = workspace;
        self.ui_state.look_editor = None;
        self.ui_state.documents = Default::default();
        self.ui_state.status_workspaces.clear();
        self.ui_state.settings.screen_focus = None;
        self.ui_state.settings.failed_screens = None;
        self.ui_state.settings.general = None;
        self.ui_state.settings.settings_dirty = false;
        self.ui_state.settings.screens = None;
        self.ui_state.settings.pending = None;
        self.ui_state.imports = Default::default();
        self.ui_state.bible_view.invalidate();
        self.bible_results.clear();
        self.show_stage_editor = false;
        self.show_bible = false;
        self.ui_state.capture.loaded = false;
        self.show_theme_picker = false;
        self.ui_state.rename_source = None;
        self.ui_state.views = Default::default();
        self.native.clear();
        self.undo.clear();
        self.redo.clear();
        self.search.clear();
        self.media_search.clear();
        self.features = features::Features::default();
        self.features.restore_sources(&self.workspace, Some(store));
        self.refresh_workspace_fonts();
        self.ui_state.library_scope = ui::LibraryScope::All;
        self.ui_state.grid_scroll_target = None;
        self.ui_state.grid_reveal_slide = None;
        self.ui_state.collapsed_presentations.clear();
        self.media_ui = Default::default();
        self.media_ui.activate_default_playlist(&self.workspace);
        self.select_document(0);
        self.workspace_synced = false;
        self.dirty = false;
        self.mode = Mode::Show;
        self.show_welcome = false;
        self.show_screens = false;
        Ok(())
    }
    fn import_legacy_slot(&mut self, path: &Path) -> Result<(), String> {
        let mut draft = App::open(
            &Context::default(),
            self.data_dir.clone(),
            0,
            false,
            None,
            false,
            false,
        );
        if let Some(error) = draft.storage_error {
            return Err(error);
        }
        draft.workspace = Workspace::default();
        draft.workspace.language = self.workspace.language.clone();
        draft.import_path(path.to_owned());
        if draft.workspace.presentations.is_empty()
            && draft.workspace.media.is_empty()
            && draft.workspace.playlists.is_empty()
        {
            return Err(draft.status);
        }
        draft.workspace.name = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.eq_ignore_ascii_case("propresenter"))
            .unwrap_or(self.tr("Imported workspace", "Импортированная рабочая область"))
            .into();
        let store = self.store.as_ref().ok_or("No workspace storage")?;
        let mut name = draft.workspace.name.clone();
        let slots = store.workspaces().map_err(|e| e.to_string())?;
        let mut n = 2;
        while slots
            .iter()
            .any(|s| s.name.to_lowercase() == name.to_lowercase())
        {
            name = format!("{} {n}", draft.workspace.name);
            n += 1;
        }
        draft.workspace.name = name;
        store
            .add_slot(&draft.workspace)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(super) fn workspace_manager(&mut self, ctx: &Context, draft: &mut GeneralDraft, ru: bool) {
        if !self.ui_state.settings.manager {
            return;
        }
        let mut manager = std::mem::take(&mut self.ui_state.settings.workspaces);
        let tr = |en, rus| if ru { rus } else { en };
        let mut open = true;
        let mut refresh = false;
        if manager.slots.is_empty() {
            if self.dirty {
                self.save();
            }
            if let Some(store) = &self.store {
                if let Err(error) = manager.refresh(store) {
                    manager.error = Some(error);
                }
            } else {
                manager.error = Some(tr("Library unavailable", "Хранилище недоступно").into());
            }
        }
        let mut begin = None;
        let mut activate = None;
        let mut restore = None;
        let mut import = false;
        let mut export = false;
        egui::Window::new(tr(
            "Manage Workspaces",
            "Управление рабочими пространствами",
        ))
        .id(egui::Id::new("workspace-manager"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(303.)
        .default_pos(ctx.content_rect().center() - vec2(163., 171.))
        .show(ctx, |ui| {
            ui.set_width(303.);
            ui.add_enabled_ui(manager.operation.is_none(), |ui| {
                egui::Frame::new()
                    .fill(Color32::from_gray(34))
                    .inner_margin(1)
                    .show(ui, |ui| {
                        ui.set_width(301.);
                        ui.set_height(258.);
                        egui::ScrollArea::vertical()
                            .max_height(258.)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (i, entry) in manager.slots.iter().enumerate() {
                                    let (rect, response) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 35.),
                                        Sense::click(),
                                    );
                                    if response.clicked() {
                                        manager.selected = i;
                                    }

                                    if manager.selected == i {
                                        ui.painter().rect_filled(
                                            rect,
                                            0.,
                                            Color32::from_rgb(38, 63, 76),
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            0.,
                                            Stroke::new(1., Color32::from_rgb(28, 146, 202)),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if entry.active {
                                        ui.painter().text(
                                            rect.left_center() + vec2(15., 0.),
                                            Align2::CENTER_CENTER,
                                            "✓",
                                            egui::FontId::proportional(15.),
                                            Color32::WHITE,
                                        );
                                    }
                                    ui.painter()
                                        .with_clip_rect(rect.intersect(ui.clip_rect()))
                                        .text(
                                            rect.left_center() + vec2(32., 0.),
                                            Align2::LEFT_CENTER,
                                            &entry.name,
                                            egui::FontId::proportional(12.5),
                                            Color32::WHITE,
                                        );
                                }
                            });
                    });
                ui.horizontal(|ui| {
                    ui.menu_button("+ ⌄", |ui| {
                        if ui
                            .button(tr(
                                "Create new workspace",
                                "Создать новое рабочее пространство",
                            ))
                            .clicked()
                        {
                            begin = Some(Operation::New);
                            ui.close();
                        }
                        if ui
                            .button(tr(
                                "Import legacy workspace…",
                                "Импортировать рабочую область из папки…",
                            ))
                            .clicked()
                        {
                            import = true;
                            ui.close();
                        }
                        if !manager.archived.is_empty() {
                            ui.menu_button(tr("Restore", "Восстановить"), |ui| {
                                for w in &manager.archived {
                                    if ui.button(&w.name).clicked() {
                                        restore = Some(w.id.clone());
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                    if let Some(current) = manager.slots.get(manager.selected) {
                        if ui
                            .add_enabled(!current.active, egui::Button::new("−"))
                            .on_hover_text(tr("Archive workspace", "В архив"))
                            .clicked()
                        {
                            begin = Some(Operation::Archive);
                        }
                        ui.menu_button("… ⌄", |ui| {
                            if ui
                                .add_enabled(
                                    current.active,
                                    egui::Button::new(tr("Duplicate", "Дублировать")),
                                )
                                .clicked()
                            {
                                begin = Some(Operation::Copy);
                                ui.close();
                            }
                            if ui.button(tr("Rename", "Переименовать")).clicked() {
                                begin = Some(Operation::Rename);
                                ui.close();
                            }
                            if ui
                                .button(tr(
                                    "Export workspace (Legacy)…",
                                    "Экспорт рабочей области Legacy…",
                                ))
                                .clicked()
                            {
                                export = true;
                                ui.close();
                            }
                        });
                        if !current.active && ui.button(tr("Switch", "Переключить")).clicked()
                        {
                            activate = Some(current.id.clone());
                        }
                    }
                });
            });
            if let Some(error) = &manager.error {
                ui.colored_label(Color32::LIGHT_RED, error);
            }
        });
        if let Some(op) = begin {
            let current = manager
                .slots
                .get(manager.selected)
                .map(|w| w.name.as_str())
                .unwrap_or_default();
            manager.name = match op {
                Operation::New => String::new(),
                Operation::Copy => format!("{current} {}", tr("Copy", "Копия")),
                _ => current.to_owned(),
            };
            manager.operation = Some(op);
            manager.focus = true;
            manager.error = None;
        }
        if let Some(op) = manager.operation {
            let mut cancel = false;
            let mut accept = false;
            let title = match op {
                Operation::New => tr("New workspace", "Новое рабочее пространство"),
                Operation::Copy => tr("Duplicate workspace", "Имя дублируемого проекта"),
                Operation::Rename => tr("Rename workspace", "Переименовать рабочее пространство"),
                Operation::Archive => tr("Archive workspace?", "Переместить в архив?"),
            };
            egui::Window::new(title)
                .id(egui::Id::new("workspace-operation"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(380.);
                    ui.horizontal(|ui| {
                        let (logo, _) = ui.allocate_exact_size(Vec2::splat(53.), Sense::hover());
                        brand::mark(ui, logo, None);
                        if op == Operation::Archive {
                            ui.label(&manager.name);
                        } else {
                            ui.label(tr("Name", "Название"));
                            let field = ui.add_sized(
                                [240., 22.],
                                egui::TextEdit::singleline(&mut manager.name).char_limit(200),
                            );
                            if manager.focus {
                                field.request_focus();
                                manager.focus = false;
                            }
                        }
                    });
                    if let Some(error) = &manager.error {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let label = if op == Operation::Archive {
                            tr("Archive", "В архив")
                        } else if op == Operation::New {
                            tr("Create", "Создать")
                        } else {
                            tr("Save", "Сохранить")
                        };
                        accept = ui
                            .add_enabled(
                                !manager.name.trim().is_empty(),
                                egui::Button::new(label).min_size(vec2(80., 22.)),
                            )
                            .clicked();
                        cancel = ui
                            .add_sized([80., 22.], egui::Button::new(tr("Cancel", "Отмена")))
                            .clicked();
                    });
                });
            cancel |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if cancel {
                manager.operation = None;
                manager.error = None;
            } else if accept
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
            {
                let action = (|| -> Result<(), String> {
                    let store = self.store.as_ref().ok_or("Storage is not available")?;
                    let id = manager
                        .slots
                        .get(manager.selected)
                        .map(|w| w.id.as_str())
                        .unwrap_or("active");
                    let name = manager.name.trim();
                    match op {
                        Operation::Rename => {
                            let changed = store.rename_slot(id, name).map_err(|e| e.to_string())?;
                            if id == "active" {
                                self.workspace.name = changed.name;
                                draft.name = self.workspace.name.clone();
                            }
                        }
                        Operation::New | Operation::Copy => {
                            let mut ws = if op == Operation::New {
                                startup::blank(name, &draft.language)
                            } else {
                                store.load_slot(id).map_err(|e| e.to_string())?
                            };
                            ws.name = name.to_owned();
                            let new = store.add_slot(&ws).map_err(|e| e.to_string())?;
                            activate = Some(new);
                            manager.selected = manager.slots.len();
                        }
                        Operation::Archive => {
                            store.archive_slot(id, true).map_err(|e| e.to_string())?
                        }
                    }
                    Ok(())
                })();
                match action {
                    Ok(()) => {
                        manager.operation = None;
                        manager.error = None;
                        refresh = true;
                    }
                    Err(e) => manager.error = Some(e),
                }
            }
        }
        if import && let Some(path) = rfd::FileDialog::new().pick_folder() {
            match self.import_legacy_slot(&path) {
                Ok(()) => refresh = true,
                Err(e) => manager.error = Some(e),
            }
        }
        if export
            && let Some(entry) = manager.slots.get(manager.selected)
            && let Some(store) = &self.store
            && let Some(parent) = rfd::FileDialog::new().pick_folder()
        {
            match store
                .load_slot(&entry.id)
                .map_err(|e| e.to_string())
                .and_then(|ws| self.export_legacy(&ws, &parent))
            {
                Ok(path) => self.notify(
                    format!("{} {}", tr("Exported", "Экспортировано"), path.display()),
                    false,
                ),
                Err(e) => manager.error = Some(e),
            }
        }
        if let Some(id) = restore
            && let Some(store) = &self.store
        {
            match store.archive_slot(&id, false) {
                Ok(()) => refresh = true,
                Err(e) => manager.error = Some(e.to_string()),
            }
        }
        if refresh
            && let Some(store) = &self.store
            && let Err(e) = manager.refresh(store)
        {
            manager.error = Some(e);
        }
        if let Some(id) = activate {
            match self.switch_workspace(&id) {
                Ok(()) => {
                    *draft = GeneralDraft::new(&self.workspace, &self.ui_state);
                    manager.selected = 0;
                    if let Some(store) = &self.store
                        && let Err(e) = manager.refresh(store)
                    {
                        manager.error = Some(e);
                    }
                    self.ui_state.reset_panels = true;
                }
                Err(e) => manager.error = Some(e),
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            open = false;
        }
        if !open {
            self.ui_state.settings.workspaces = Default::default();
        }
        self.ui_state.settings.manager = open;
        if open {
            self.ui_state.settings.workspaces = manager;
        }
    }

    fn unused_assets(&self) -> Result<Vec<PathBuf>, String> {
        if self.imports.busy() {
            return Err(self
                .tr("Import in progress", "Идёт импорт медиафайлов")
                .into());
        }
        let dir = self.data_dir.join("media");
        if !dir.is_dir() {
            return Ok(vec![]);
        }
        let mut paths = HashSet::new();
        fn collect(v: &serde_json::Value, paths: &mut HashSet<PathBuf>) {
            match v {
                serde_json::Value::String(s) if Path::new(s).is_absolute() => {
                    paths.insert(PathBuf::from(s));
                }
                serde_json::Value::Object(o) => {
                    for x in o.values() {
                        collect(x, paths)
                    }
                }
                serde_json::Value::Array(a) => {
                    for x in a {
                        collect(x, paths)
                    }
                }
                _ => {}
            }
        }
        let store = self.store.as_ref().ok_or("No library")?;
        let workspaces = store.inactive_documents().map_err(|e| e.to_string())?;
        for workspace in workspaces
            .iter()
            .chain(std::iter::once(&self.workspace))
            .chain(
                self.undo
                    .iter()
                    .chain(self.redo.iter())
                    .map(|step| &step.workspace),
            )
        {
            collect(
                &serde_json::to_value(workspace).map_err(|e| e.to_string())?,
                &mut paths,
            );
        }
        let live = self.client.snapshot();
        collect(
            &serde_json::to_value(live.state).map_err(|e| e.to_string())?,
            &mut paths,
        );
        collect(&live.automation, &mut paths);
        for file in [
            "show-state/automation.json",
            "show-state/show-state.json",
            "workspace.json",
        ] {
            let path = self.data_dir.join(file);
            if path.is_file() {
                let value: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                collect(&value, &mut paths);
            }
        }
        let mut files = vec![];
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_file())
                && path.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
                    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
                })
                && !paths.contains(&path)
                && !path.canonicalize().is_ok_and(|p| paths.contains(&p))
            {
                files.push(path);
            }
        }
        Ok(files)
    }
    pub(super) fn settings_auxiliary(&mut self, ctx: &Context, draft: &mut GeneralDraft, ru: bool) {
        self.workspace_manager(ctx, draft, ru);
        let tr = |en, rus| if ru { rus } else { en };
        let settings = &mut self.ui_state.settings;
        if settings.aircast {
            let mut open = true;
            let mut done = false;
            egui::Window::new("AirCast")
                .id(egui::Id::new("studio-aircast"))
                .open(&mut open)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.set_width(267.);
                    ui.vertical_centered(|ui| {
                        let (logo, _) = ui.allocate_exact_size(Vec2::splat(62.), Sense::hover());
                        brand::mark(ui, logo, None);
                        ui.add_space(18.);
                        ui.strong(tr(
                            "AirCast requires an additional plugin.",
                            "Требуется дополнительный плагин для AirCast",
                        ));
                        muted(
                            ui,
                            tr(
                                "There is no compatible adapter in this build.",
                                "Совместимый адаптер пока недоступен.",
                            ),
                        );
                        done = ui
                            .add_sized([190., 23.], egui::Button::new(tr("Cancel", "Отмена")))
                            .clicked();
                    });
                });
            settings.aircast = open && !done;
        }
        if settings.notes {
            egui::Window::new(tr("Release notes", "Примечания к версии"))
                .open(&mut settings.notes)
                .default_width(430.)
                .show(ctx, |ui| {
                    ui.heading(concat!("Ekkya Studio ", env!("CARGO_PKG_VERSION")));
                    crate::ui::views::release_notes(ui, ru);
                });
        }
        if settings.show_help {
            egui::Window::new(tr("Settings help","Справка по настройкам")).open(&mut settings.show_help).default_width(430.).show(ctx,|ui|{
                ui.label(tr("Find a setting by name or search for a control. Desktop settings save automatically. Workspace actions have their own confirmation.","Введите название раздела или параметра в поле поиска. Настройки рабочего окна сохраняются автоматически. Действия с рабочими пространствами подтверждаются отдельно."));
            });
        }
        if settings.cleanup {
            let mut open = true;
            let mut move_files = false;
            let paths = self.unused_assets();
            egui::Window::new(tr("Review unused media", "Проверка медиафайлов"))
                .open(&mut open)
                .default_width(445.)
                .show(ctx, |ui| match &paths {
                    Ok(paths) => {
                        ui.label(format!(
                            "{} {}",
                            tr("Unreferenced copies", "Непривязанные копии"),
                            paths.len()
                        ));
                        egui::ScrollArea::vertical()
                            .max_height(190.)
                            .show(ui, |ui| {
                                for path in paths {
                                    ui.weak(path.file_name().unwrap_or_default().to_string_lossy());
                                }
                            });
                        move_files = ui
                            .add_enabled(
                                !paths.is_empty(),
                                egui::Button::new(tr(
                                    "Move copies to recovery folder",
                                    "Переместить копии в папку восстановления",
                                )),
                            )
                            .clicked();
                    }
                    Err(e) => {
                        ui.colored_label(Color32::LIGHT_RED, e);
                    }
                });
            if move_files && let Ok(paths) = paths {
                let dir = self.data_dir.join("recovered-media").join(new_id());
                let result = (|| -> std::io::Result<()> {
                    std::fs::create_dir_all(&dir)?;
                    for path in paths {
                        std::fs::rename(&path, dir.join(path.file_name().unwrap()))?;
                    }
                    Ok(())
                })();
                match result {
                    Ok(()) => {
                        open = false;
                        self.notify(dir.display().to_string(), false);
                    }
                    Err(e) => self.notify(e.to_string(), true),
                }
            }
            self.ui_state.settings.cleanup = open;
        }
    }
}
