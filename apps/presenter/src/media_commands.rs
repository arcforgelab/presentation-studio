//! Commands have a media target independent of the current presentation.
//! Clipboard contents are workspace-local. No operation here removes a disk file.
use super::*;
use crate::media_monitor::MediaDurations;
use crate::ui::toolbar::{
    menu::{self, Action},
    popovers::row as item,
};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct MediaCommands {
    pub focused: bool,
    clipboard: Option<MediaAsset>,
    sort: Option<Sorting>,
    rename: Option<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Type,
    Name,
    Path,
    Behavior,
    Duration,
    Format,
    OriginalDuration,
}
struct Sorting {
    kind: Sort,
    collection: Option<String>,
    ids: Vec<String>,
    durations: MediaDurations,
}

pub(super) fn title(asset: &MediaAsset) -> &str {
    let path = Path::new(&asset.name);
    if path.extension().is_some_and(|ext| {
        Path::new(&asset.path)
            .extension()
            .is_some_and(|file| ext.eq_ignore_ascii_case(file))
    }) {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&asset.name)
    } else {
        &asset.name
    }
}

impl MediaCommands {
    pub fn reset_focus(&mut self, ctx: &egui::Context, region: Option<egui::Rect>) {
        if self.focused
            && !egui::Popup::is_any_open(ctx)
            && crate::ui::control_bin::last_press(ctx)
                .is_some_and(|p| p.y > 24. && !region.is_some_and(|r| r.contains(p)))
        {
            self.focused = false;
        }
    }
    pub fn dialog_open(&self) -> bool {
        self.rename.is_some()
    }
}

fn remove(ws: &mut Workspace, collection: Option<&str>, id: &str) {
    if collection.is_none() {
        // An attached slide owns a snapshot. Keep those snapshots usable,
        // and remove only actions which require a library lookup by ID.
        ws.media.retain(|m| m.id != id);
        ws.settings.cues.retain(|_, actions| {
            actions.retain(|a| !matches!(a,SlideAction::Media{id:source} if source==id));
            !actions.is_empty()
        });
    }
    for c in &mut ws.media_collections {
        if collection.is_none_or(|target| target == c.id) {
            c.asset_ids.retain(|value| value != id);
        }
    }
}

fn extension(asset: &MediaAsset) -> String {
    Path::new(&asset.path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn sorted_ids(workspace: &Workspace, job: &Sorting) -> Vec<String> {
    let mut ids = job.ids.clone();
    let by_id: HashMap<_, _> = workspace.media.iter().map(|a| (a.id.as_str(), a)).collect();
    ids.sort_by_cached_key(|id| {
        let Some(asset) = by_id.get(id.as_str()) else {
            return (u64::MAX, String::new());
        };
        let value = match job.kind {
            Sort::Type => match asset.kind {
                MediaKind::Image => 0,
                MediaKind::Video => 1,
                MediaKind::Audio => 2,
            },
            Sort::Behavior => asset.presentation.foreground as u64,
            Sort::Name => return (0, title(asset).to_lowercase()),
            Sort::Path => return (0, asset.path.to_lowercase()),
            Sort::Format => return (0, extension(asset)),
            Sort::Duration | Sort::OriginalDuration => {
                if asset.kind == MediaKind::Image {
                    if job.kind == Sort::OriginalDuration {
                        0
                    } else {
                        u64::from(asset.presentation.duration_ms)
                    }
                } else {
                    if job.kind == Sort::OriginalDuration {
                        job.durations.raw_seconds(asset)
                    } else {
                        job.durations.seconds(asset)
                    }
                    .map_or(u64::MAX, |s| (s * 1000.).round() as u64)
                }
            }
        };
        (value, String::new())
    });
    ids
}

impl App {
    pub(crate) fn media_menu_action_enabled(&self, action: Action) -> Option<bool> {
        if !self.media_ui.commands.focused
            || !self.ui_state.media_visible
            || self.mode == Mode::Edit
            || self.show_stage_editor
            || !matches!(
                self.media_ui.source,
                MediaSource::All | MediaSource::Collection
            )
        {
            return None;
        }
        match action {
            Action::Cut | Action::Copy | Action::Delete | Action::Duplicate => {
                Some(self.media_ui.selected_asset.as_ref().is_some_and(|id| {
                    filtered_media(
                        &self.workspace,
                        &self.media_ui,
                        self.ui_state.media_filter,
                        &self.media_search,
                    )
                    .iter()
                    .any(|m| &m.id == id)
                }))
            }
            Action::Paste => Some(self.media_ui.commands.clipboard.is_some()),
            _ => None,
        }
    }
    pub(crate) fn execute_media_menu_action(&mut self, action: Action) {
        let mut state = std::mem::take(&mut self.media_ui);
        let asset = state
            .selected_asset
            .as_ref()
            .and_then(|id| self.workspace.media.iter().find(|m| m.id == *id))
            .cloned();
        self.edit_bin_item(&mut state, asset.as_ref(), action);
        self.media_ui = state;
    }
    fn edit_bin_item(
        &mut self,
        state: &mut MediaUiState,
        target: Option<&MediaAsset>,
        action: Action,
    ) {
        let collection = state.media_collection().map(str::to_owned);
        if let Some(id) = &collection
            && !self
                .workspace
                .media_collections
                .iter()
                .any(|c| &c.id == id && c.kind == MediaCollectionKind::Media && !c.folder)
        {
            return;
        }
        match action {
            Action::Copy | Action::Cut | Action::Delete => {
                let Some(asset) = target else { return };
                if action != Action::Delete {
                    state.commands.clipboard = Some(asset.clone());
                }
                if action != Action::Copy {
                    self.checkpoint();
                    remove(&mut self.workspace, collection.as_deref(), &asset.id);
                    state.selected_asset = None;
                    if collection.is_none()
                        && state
                            .inspector
                            .as_ref()
                            .is_some_and(|p| p.asset == asset.id)
                    {
                        state.inspector = None;
                    }
                }
            }
            Action::Paste | Action::Duplicate => {
                let Some(original) = (if action == Action::Paste {
                    state.commands.clipboard.as_ref()
                } else {
                    target
                }) else {
                    return;
                };
                if self.workspace.media.len() >= 65536 {
                    self.notify(
                        self.tr("Media limit reached", "Достигнут лимит медиа")
                            .into(),
                        true,
                    );
                    return;
                }
                let mut asset = original.clone();
                asset.id = new_id();
                let at = target
                    .and_then(|t| self.workspace.media.iter().position(|m| m.id == t.id))
                    .map_or(self.workspace.media.len(), |i| i + 1);
                self.checkpoint();
                if let Some(c) = self
                    .workspace
                    .media_collections
                    .iter_mut()
                    .find(|c| Some(&c.id) == collection.as_ref())
                {
                    let next = target
                        .and_then(|t| c.asset_ids.iter().position(|id| *id == t.id))
                        .map_or(c.asset_ids.len(), |i| i + 1);
                    c.asset_ids.insert(next, asset.id.clone());
                }
                state.selected_asset = Some(asset.id.clone());
                self.workspace.media.insert(at, asset);
            }
            _ => {}
        }
    }
    pub(super) fn reveal_asset(&mut self, asset: &MediaAsset) {
        let p = Path::new(&asset.path);
        // Do not hand a filename, URL or executable to the generic opener.
        let Some(dir) = p
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .filter(|p| p.is_dir())
        else {
            self.notify(
                self.tr("Folder unavailable", "Папка недоступна").into(),
                true,
            );
            return;
        };
        #[cfg(windows)]
        let opened = p
            .canonicalize()
            .ok()
            .filter(|p| p.is_file())
            .is_some_and(|p| {
                std::process::Command::new("explorer.exe")
                    .arg("/select,")
                    .arg(p)
                    .spawn()
                    .is_ok()
            });
        #[cfg(target_os = "macos")]
        let opened = p
            .canonicalize()
            .ok()
            .filter(|p| p.is_file())
            .is_some_and(|p| {
                std::process::Command::new("/usr/bin/open")
                    .arg("-R")
                    .arg(p)
                    .spawn()
                    .is_ok()
            });
        #[cfg(not(any(windows, target_os = "macos")))]
        let opened = false;
        if !opened && let Err(err) = open::that_detached(dir) {
            self.notify(err.to_string(), true);
        }
    }
    fn request_media_sort(&mut self, state: &mut MediaUiState, kind: Sort, ctx: &egui::Context) {
        let collection = state.media_collection().map(str::to_owned);
        let ids = local_ids(&self.workspace, collection.as_deref(), false);
        if ids.len() <= 1 {
            return;
        }
        let mut durations = MediaDurations::default();
        if matches!(kind, Sort::Duration | Sort::OriginalDuration) {
            let members = ids.iter().collect::<std::collections::HashSet<_>>();
            let assets = self
                .workspace
                .media
                .iter()
                .filter(|m| members.contains(&m.id))
                .cloned()
                .collect::<Vec<_>>();
            durations.start(ctx, &assets);
        }
        state.commands.sort = Some(Sorting {
            kind,
            collection,
            ids,
            durations,
        });
    }
    pub(crate) fn poll_media_commands(&mut self, ctx: &egui::Context) {
        if let Some((id, mut label)) = self.media_ui.commands.rename.take() {
            let mut response = None;
            let mut close = false;
            egui::Modal::new(egui::Id::new("media-rename")).show(ctx, |ui| {
                ui.set_width(298.);
                ui.label(self.tr("Rename", "Переименовать"));
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut label)
                        .desired_width(f32::INFINITY)
                        .char_limit(256),
                );
                if !edit.has_focus() && !edit.lost_focus() {
                    edit.request_focus();
                }
                let accept = edit.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    close = ui.button(self.tr("Cancel", "Отмена")).clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape));
                    if (ui
                        .add_enabled(!label.trim().is_empty(), egui::Button::new("OK"))
                        .clicked()
                        || accept)
                        && !label.trim().is_empty()
                    {
                        response = Some(label.trim().to_owned());
                    }
                });
            });
            if let Some(name) = response {
                if let Some(mut m) = self.workspace.media.iter().find(|a| a.id == id).cloned() {
                    m.name = name;
                    self.update_media_options(m);
                }
            } else if !close {
                self.media_ui.commands.rename = Some((id, label));
            }
        }
        let Some(mut job) = self.media_ui.commands.sort.take() else {
            return;
        };
        job.durations.poll();
        if job.durations.pending() {
            let mut cancel = false;
            egui::Window::new(self.tr("Reading media durations", "Определение длительности"))
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        cancel = ui.button(self.tr("Cancel", "Отмена")).clicked();
                    });
                });
            if cancel {
                job.durations.clear()
            } else {
                self.media_ui.commands.sort = Some(job);
            }
            return;
        }
        if local_ids(&self.workspace, job.collection.as_deref(), false) != job.ids {
            return;
        }
        let sorted = sorted_ids(&self.workspace, &job);
        if sorted == job.ids {
            return;
        }
        if let Some(id) = &job.collection {
            if let Some(index) = self
                .workspace
                .media_collections
                .iter()
                .position(|c| &c.id == id)
            {
                self.checkpoint();
                self.workspace.media_collections[index].asset_ids = sorted;
            }
        } else {
            self.checkpoint();
            let indices = sorted
                .into_iter()
                .enumerate()
                .map(|(i, id)| (id, i))
                .collect::<HashMap<_, _>>();
            self.workspace
                .media
                .sort_by_key(|m| indices.get(&m.id).copied());
        }
    }
    pub(super) fn desktop_media_menu(
        &mut self,
        ui: &mut Ui,
        asset: &MediaAsset,
        state: &mut MediaUiState,
    ) {
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        menu::desktop_menu_style(ui);
        ui.set_width(298.);
        let sep = |ui: &mut Ui| {
            ui.add(egui::Separator::default().spacing(1.));
        };
        let mut edited = asset.clone();
        for (tab, en, rus) in [
            (inspector::Tab::Info, "Inspector…", "Инспектор…"),
            (inspector::Tab::Transition, "Transitions…", "Переходы…"),
        ] {
            if item(ui, tr(en, rus), "", false, true).clicked() {
                self.open_media_inspector(state, asset, tab);
                ui.close();
            }
        }
        sep(ui);
        ui.menu_button(
            tr("         Behavior", "         Поведение"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(164.);
                for (value, en, rus) in [
                    (false, "Background", "Фон"),
                    (true, "Foreground", "Передний план"),
                ] {
                    if item(
                        ui,
                        tr(en, rus),
                        "",
                        edited.presentation.foreground == value,
                        true,
                    )
                    .clicked()
                    {
                        edited.presentation.foreground = value;
                        ui.close();
                    }
                }
                menu::desktop_menu_divider(ui);
            },
        );
        ui.menu_button(
            tr("         Scaling", "         Масштабирование"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(255.);
                for (v, en, rus) in inspector::SCALES {
                    if item(ui, tr(en, rus), "", edited.presentation.scale == v, true).clicked() {
                        edited.presentation.scale = v;
                        ui.close();
                    }
                }
                menu::desktop_menu_divider(ui);
            },
        );
        if asset.kind == MediaKind::Video {
            ui.menu_button(
                tr("         Playback", "         Воспроизведение"),
                |ui| {
                    menu::desktop_menu_style(ui);
                    ui.set_width(155.);
                    for (v, en, rus) in
                        [(false, "Stop", "Остановить"), (true, "Loop", "Зацикливать")]
                    {
                        if item(ui, tr(en, rus), "", edited.looping == v, true).clicked() {
                            edited.looping = v;
                            ui.close();
                        }
                    }
                    menu::desktop_menu_divider(ui);
                },
            );
            if item(ui, tr("Mute", "Без звука"), "", edited.muted, true).clicked() {
                edited.muted = !edited.muted;
                ui.close();
            }
        }
        sep(ui);
        ui.menu_button(
            tr("         Next Cue", "         Следующая вставка"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(148.);
                for (v, en, rus) in inspector::NEXT {
                    if item(ui, tr(en, rus), "", edited.presentation.next == v, true).clicked() {
                        edited.presentation.next = v;
                        if v != MediaNext::None {
                            edited.looping = false;
                        }
                        ui.close();
                    }
                }
                menu::desktop_menu_divider(ui);
            },
        );
        if edited != *asset {
            self.update_media_options(edited);
        }
        sep(ui);
        for (cmd, en, rus, keys) in [
            (Action::Cut, "Cut", "Вырезать", "Ctrl+X"),
            (Action::Copy, "Copy", "Копировать", "Ctrl+C"),
            (Action::Paste, "Paste", "Вставить", "Ctrl+V"),
            (Action::Duplicate, "Duplicate", "Дублировать", "Ctrl+D"),
        ] {
            if item(
                ui,
                tr(en, rus),
                keys,
                false,
                cmd != Action::Paste || state.commands.clipboard.is_some(),
            )
            .clicked()
            {
                self.edit_bin_item(state, Some(asset), cmd);
                ui.close();
            }
        }
        if item(ui, tr("Rename", "Переименовать"), "", false, true).clicked() {
            state.commands.rename = Some((asset.id.clone(), title(asset).to_owned()));
            ui.close();
        }
        if item(ui, tr("Delete", "Удалить"), "Delete", false, true).clicked() {
            self.edit_bin_item(state, Some(asset), Action::Delete);
            ui.close();
        }
        sep(ui);
        if item(
            ui,
            tr("Reveal file location", "Открыть местоположение файла"),
            "",
            false,
            true,
        )
        .clicked()
        {
            self.reveal_asset(asset);
            ui.close();
        }
        ui.menu_button(
            tr("         Clean Up By", "         Упорядочить по"),
            |ui| {
                menu::desktop_menu_style(ui);
                ui.set_width(167.);
                for (v, en, rus) in [
                    (Sort::Type, "Type", "Типу"),
                    (Sort::Name, "Name", "Названию"),
                    (Sort::Path, "Path", "Пути"),
                    (Sort::Behavior, "Behavior", "Виду"),
                    (Sort::Duration, "Duration", "Продолжительности"),
                    (Sort::Format, "Format", "Формату"),
                    (Sort::OriginalDuration, "Original length", "Исходной длине"),
                ] {
                    if item(ui, tr(en, rus), "", false, true).clicked() {
                        self.request_media_sort(state, v, ui.ctx());
                        ui.close();
                    }
                }
                menu::desktop_menu_divider(ui);
            },
        );
        menu::desktop_menu_divider(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(name: &str) -> MediaAsset {
        MediaAsset {
            markers: Vec::new(),
            id: name.into(),
            path: format!("{name}.png"),
            name: format!("{name}.png"),
            kind: MediaKind::Image,
            looping: false,
            muted: false,
            presentation: Default::default(),
        }
    }
    #[test]
    fn bin_editing_isolated_from_slide_and_its_original_file() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        let asset = sample("a");
        app.workspace.media = vec![asset.clone(), sample("b")];
        app.workspace.media_collections = vec![MediaCollection {
            id: "order".into(),
            name: "Order".into(),
            asset_ids: vec!["b".into(), "a".into()],
            kind: MediaCollectionKind::Media,
            folder: false,
            parent_id: None,
        }];
        let before = app.workspace.presentations.clone();
        app.ui_state.media_visible = true;
        app.media_ui.source = MediaSource::Collection;
        app.media_ui.selected_collection = Some("order".into());
        app.media_ui.selected_asset = Some("a".into());
        app.media_ui.commands.focused = true;
        app.execute_menu_action(&ctx, Action::Cut);
        assert_eq!(app.workspace.media.len(), 2);
        assert_eq!(app.workspace.media_collections[0].asset_ids, ["b"]);
        app.execute_menu_action(&ctx, Action::Paste);
        assert_eq!(app.workspace.media_collections[0].asset_ids.len(), 2);
        let copy = app.workspace.media.last().unwrap().clone();
        assert_ne!(copy.id, asset.id);
        assert_eq!(copy.path, asset.path);
        app.execute_menu_action(&ctx, Action::Duplicate);
        assert_eq!(app.workspace.media.len(), 4);
        app.execute_menu_action(&ctx, Action::Delete);
        assert_eq!(app.workspace.media_collections[0].asset_ids.len(), 2);
        assert_eq!(app.workspace.presentations, before);
        app.undo();
        assert_eq!(app.workspace.media_collections[0].asset_ids.len(), 3);
        app.workspace.validate().unwrap();
    }
    #[test]
    fn sorting_ignores_filters_and_uses_one_undo_step_per_change() {
        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let mut app = App::open(&ctx, directory.path().into(), 0, true, None, false, false);
        app.workspace.media_collections.clear();
        app.workspace.media = vec![sample("Б"), sample("а"), sample("я")];
        app.workspace.media[0].presentation.duration_ms = 32;
        app.workspace.media[1].presentation.duration_ms = 14;
        let mut state = MediaUiState {
            source: MediaSource::All,
            ..Default::default()
        };
        app.media_search = "а".into();
        app.request_media_sort(&mut state, Sort::Name, &ctx);
        app.media_ui = state;
        app.poll_media_commands(&ctx);
        assert_eq!(app.workspace.media[0].name, "а.png");
        let mut state = std::mem::take(&mut app.media_ui);
        app.request_media_sort(&mut state, Sort::Duration, &ctx);
        app.media_ui = state;
        app.poll_media_commands(&ctx);
        assert_eq!(app.workspace.media[0].name, "я.png");
        app.undo();
        assert_eq!(app.workspace.media[0].name, "а.png");
        app.undo();
        assert_eq!(app.workspace.media[0].name, "Б.png");
    }
}
