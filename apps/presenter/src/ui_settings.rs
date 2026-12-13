//! Settings and output configuration use isolated drafts; closing a window never takes a show.
use super::{MUTED, ShowControl, UiState};
use crate::*;
use egui::{Color32, RichText, Vec2};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    General,
    Screens,
    Media,
    Audio,
    Inputs,
    Network,
    Devices,
    Sync,
    Groups,
    Labels,
    SongSelect,
    Resi,
    Updates,
}
impl SettingsPage {
    const ALL: [Self; 13] = [
        Self::General,
        Self::Screens,
        Self::Media,
        Self::Audio,
        Self::Inputs,
        Self::Network,
        Self::Devices,
        Self::Sync,
        Self::Groups,
        Self::Labels,
        Self::SongSelect,
        Self::Resi,
        Self::Updates,
    ];
    fn label(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::General, false) => "General",
            (Self::General, true) => "Общие",
            (Self::Screens, false) => "Screens",
            (Self::Screens, true) => "Экраны",
            (Self::Media, false) => "Media",
            (Self::Media, true) => "Медиа",
            (Self::Audio, false) => "Audio",
            (Self::Audio, true) => "Аудио",
            (Self::Inputs, false) => "Inputs",
            (Self::Inputs, true) => "Входы",
            (Self::Network, false) => "Network",
            (Self::Network, true) => "Сеть",
            (Self::Devices, false) => "Devices",
            (Self::Devices, true) => "Устройства",
            (Self::Sync, false) => "Sync",
            (Self::Sync, true) => "Синхронизация",
            (Self::Groups, false) => "Groups",
            (Self::Groups, true) => "Группы",
            (Self::Labels, false) => "Labels",
            (Self::Labels, true) => "Метки",
            (Self::SongSelect, _) => "SongSelect",
            (Self::Resi, _) => "Resi",
            (Self::Updates, false) => "Updates",
            (Self::Updates, true) => "Обновления",
        }
    }
}

#[derive(Default)]
pub(crate) struct SettingsUiState {
    pub page: SettingsPage,
    search: String,
    general: Option<GeneralDraft>,
    screens: Option<ScreensDraft>,
    error: Option<String>,
    pending: Option<PendingScreens>,
}

#[derive(Clone)]
struct GeneralDraft {
    name: String,
    language: String,
    autosave_seconds: u64,
    library_width: f32,
    right_width: f32,
    media_height: f32,
    thumbnail_width: f32,
    media_visible: bool,
    library_outline_open: bool,
    go_to_end_seconds: f64,
    clear_group_layers: Vec<Layer>,
}
impl GeneralDraft {
    fn new(workspace: &Workspace, ui: &UiState) -> Self {
        Self {
            name: workspace.name.clone(),
            language: workspace.language.clone(),
            autosave_seconds: ui.autosave_seconds,
            library_width: ui.library_width,
            right_width: ui.right_width,
            media_height: ui.media_height,
            thumbnail_width: ui.thumbnail_width,
            media_visible: ui.media_visible,
            library_outline_open: ui.library_outline_open,
            go_to_end_seconds: ui.go_to_end_seconds,
            clear_group_layers: ui.clear_group_layers.clone(),
        }
    }
    fn validate(&self, ru: bool) -> Result<(), String> {
        let tr = |en, rus| if ru { rus } else { en };
        if self.name.trim().is_empty() || self.name.len() > 1024 {
            return Err(tr(
                "Enter a workspace name (up to 1024 bytes).",
                "Укажите название пространства (до 1024 байт).",
            )
            .into());
        }
        if !matches!(self.language.as_str(), "en" | "ru") {
            return Err(tr(
                "Choose English or Russian.",
                "Выберите русский или английский язык.",
            )
            .into());
        }
        if !(1..=300).contains(&self.autosave_seconds)
            || !self.go_to_end_seconds.is_finite()
            || !(0.0..=3600.0).contains(&self.go_to_end_seconds)
            || [
                (self.library_width, 145., 390.),
                (self.right_width, 300., 800.),
                (self.media_height, 120., 650.),
                (self.thumbnail_width, 120., 330.),
            ]
            .iter()
            .any(|(v, min, max)| !v.is_finite() || !(min..=max).contains(&v))
        {
            return Err(tr(
                "One of the settings is outside its allowed range.",
                "Одно из значений выходит за допустимый диапазон.",
            )
            .into());
        }
        Ok(())
    }
    fn apply_layout(&self, ui: &mut UiState) {
        ui.autosave_seconds = self.autosave_seconds;
        ui.library_width = self.library_width;
        ui.right_width = self.right_width;
        ui.media_height = self.media_height;
        ui.thumbnail_width = self.thumbnail_width;
        ui.media_visible = self.media_visible;
        ui.library_outline_open = self.library_outline_open;
        ui.go_to_end_seconds = self.go_to_end_seconds;
        ui.clear_group_layers = self
            .clear_group_layers
            .iter()
            .copied()
            .filter(|l| *l != Layer::ScreenColor)
            .collect();
        ui.clear_group_layers.sort();
        ui.clear_group_layers.dedup();
    }
    fn reset_layout(&mut self) {
        let defaults = UiState::default();
        self.library_width = defaults.library_width;
        self.right_width = defaults.right_width;
        self.media_height = defaults.media_height;
        self.thumbnail_width = defaults.thumbnail_width;
        self.media_visible = defaults.media_visible;
        self.library_outline_open = defaults.library_outline_open;
    }
}

#[derive(Clone)]
struct ScreensDraft {
    outputs: Vec<OutputConfig>,
    assignments: BTreeMap<String, String>,
    selected: Option<String>,
    error: Option<String>,
}
impl ScreensDraft {
    fn new(workspace: &Workspace) -> Self {
        Self {
            outputs: workspace.outputs.clone(),
            assignments: workspace.stage_assignments.clone(),
            selected: workspace.outputs.first().map(|o| o.id.clone()),
            error: None,
        }
    }
    fn add(&mut self, role: ScreenRole, ru: bool) {
        if self.outputs.len() >= 16 {
            return;
        }
        let prefix = role_label(role, ru);
        let mut number = 1;
        while self
            .outputs
            .iter()
            .any(|o| o.name == format!("{prefix} {number}"))
        {
            number += 1;
        }
        let output = OutputConfig::placeholder(&format!("{prefix} {number}"), role);
        self.selected = Some(output.id.clone());
        self.outputs.push(output);
    }
    fn duplicate_selected(&mut self, ru: bool) {
        if self.outputs.len() >= 16 {
            return;
        }
        let Some(mut output) = self
            .outputs
            .iter()
            .find(|o| Some(&o.id) == self.selected.as_ref())
            .cloned()
        else {
            return;
        };
        let source = output.id.clone();
        output.id = new_id();
        output.name = format!("{} {}", output.name, if ru { "(копия)" } else { "(copy)" });
        // Duplicating an enabled screen must not start another live output unexpectedly.
        output.enabled = false;
        if let Some(layout) = self.assignments.get(&source).cloned() {
            self.assignments.insert(output.id.clone(), layout);
        }
        self.selected = Some(output.id.clone());
        self.outputs.push(output);
    }
    fn remove_selected(&mut self) {
        let Some(id) = self.selected.take() else {
            return;
        };
        let index = self.outputs.iter().position(|o| o.id == id).unwrap_or(0);
        self.outputs.retain(|o| o.id != id);
        self.assignments.remove(&id);
        self.selected = self
            .outputs
            .get(index.min(self.outputs.len().saturating_sub(1)))
            .map(|o| o.id.clone());
    }
    fn candidate(&self, workspace: &Workspace, ru: bool) -> Result<Workspace, String> {
        validate_outputs(
            &self.outputs,
            &self.assignments,
            &workspace.stage_layouts,
            ru,
        )?;
        let mut candidate = workspace.clone();
        candidate.outputs = self.outputs.clone();
        candidate.stage_assignments = self.assignments.clone();
        candidate.validate()?;
        Ok(candidate)
    }
}

struct PendingScreens {
    outputs: Vec<OutputConfig>,
    assignments: BTreeMap<String, String>,
    started: Instant,
}

fn role_label(role: ScreenRole, ru: bool) -> &'static str {
    match (role, ru) {
        (ScreenRole::Audience, false) => "Audience",
        (ScreenRole::Audience, true) => "Аудитория",
        (ScreenRole::Stage, false) => "Stage",
        (ScreenRole::Stage, true) => "Сцена",
    }
}
fn layer_label(layer: Layer, ru: bool) -> &'static str {
    match (layer, ru) {
        (Layer::ScreenColor, false) => "Screen Color",
        (Layer::ScreenColor, true) => "Цвет экрана",
        (Layer::VideoInput, false) => "Video Input",
        (Layer::VideoInput, true) => "Видеовход",
        (Layer::Media, false) => "Media",
        (Layer::Media, true) => "Медиа",
        (Layer::Slide, false) => "Slide",
        (Layer::Slide, true) => "Слайд",
        (Layer::Announcements, false) => "Announcements",
        (Layer::Announcements, true) => "Объявления",
        (Layer::Props, false) => "Props",
        (Layer::Props, true) => "Реквизит",
        (Layer::Messages, false) => "Messages",
        (Layer::Messages, true) => "Сообщения",
        (Layer::Mask, false) => "Mask",
        (Layer::Mask, true) => "Маска",
    }
}
fn validate_outputs(
    outputs: &[OutputConfig],
    assignments: &BTreeMap<String, String>,
    layouts: &[StageLayout],
    ru: bool,
) -> Result<(), String> {
    let tr = |en, rus| if ru { rus } else { en };
    if outputs.len() > 16 {
        return Err(tr(
            "A maximum of 16 screens is supported.",
            "Поддерживается не более 16 экранов.",
        )
        .into());
    }
    let mut ids = HashSet::new();
    for output in outputs {
        if output.id.is_empty() || output.id.len() > 256 || !ids.insert(output.id.as_str()) {
            return Err(tr(
                "Screen identifiers must be unique.",
                "Идентификаторы экранов должны быть уникальными.",
            )
            .into());
        }
        if output.name.trim().is_empty() || output.name.len() > 1024 {
            return Err(tr(
                "Every screen needs a name (up to 1024 bytes).",
                "У каждого экрана должно быть название (до 1024 байт).",
            )
            .into());
        }
        if output.width == 0 || output.height == 0 || output.width > 16384 || output.height > 16384
        {
            return Err(tr(
                "Screen dimensions must be between 1 and 16384 pixels.",
                "Размеры экрана должны быть от 1 до 16384 пикселей.",
            )
            .into());
        }
        if output.enabled
            && !matches!(
                output.target,
                OutputTarget::Placeholder | OutputTarget::System { monitor: None, .. }
            )
        {
            return Err(format!(
                "{}: {}",
                output.name,
                tr(
                    "this output device is not available in this build. Choose Window or Placeholder, or disable the screen.",
                    "это устройство вывода недоступно в этой версии. Выберите окно или виртуальный экран либо отключите экран."
                )
            ));
        }
    }
    for (screen, layout) in assignments {
        if !outputs
            .iter()
            .any(|o| &o.id == screen && o.role == ScreenRole::Stage)
            || !layouts.iter().any(|l| &l.id == layout)
        {
            return Err(tr("A Stage layout assignment no longer matches a Stage screen. Select an existing layout or Default.", "Назначение макета сцены не соответствует экрану. Выберите существующий макет или основной макет.").into());
        }
    }
    Ok(())
}

#[derive(Default)]
struct SettingsActions {
    keymap: bool,
    screens: bool,
    audio: bool,
    media: bool,
    backup: bool,
    import: bool,
    reconnect: bool,
    cancel: bool,
    apply: bool,
}

struct DialogButtons {
    cancel: egui::Response,
    apply: egui::Response,
}

fn dialog_buttons(ui: &mut egui::Ui, ru: bool, can_apply: bool) -> DialogButtons {
    ui.separator();
    let buttons = ui
        .horizontal(|ui| DialogButtons {
            cancel: ui.button(if ru { "Отмена" } else { "Cancel" }),
            apply: ui.add_enabled(
                can_apply,
                egui::Button::new(if ru { "Применить" } else { "Apply" }),
            ),
        })
        .inner;
    #[cfg(test)]
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::new("settings-footer-bounds"),
            buttons.cancel.rect.union(buttons.apply.rect),
        );
    });
    buttons
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).strong().size(15.));
    ui.add_space(5.);
}
fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(MUTED)).wrap());
}

#[allow(clippy::too_many_arguments)]
fn settings_page(
    ui: &mut egui::Ui,
    page: SettingsPage,
    draft: &mut GeneralDraft,
    workspace: &Workspace,
    port: u16,
    data_dir: &std::path::Path,
    connected: bool,
    ru: bool,
) -> SettingsActions {
    let tr = |en, rus| if ru { rus } else { en };
    let mut actions = SettingsActions::default();
    heading(ui, page.label(ru));
    match page {
        SettingsPage::General => {
            actions.keymap = ui
                .button(tr("Keyboard mappings…", "Назначения клавиш…"))
                .clicked();
            ui.label(tr("Workspace", "Рабочее пространство"));
            ui.add(
                egui::TextEdit::singleline(&mut draft.name)
                    .id_salt("settings-workspace-name")
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.label(tr("Language", "Язык"));
                egui::ComboBox::from_id_salt("settings-language")
                    .selected_text(if draft.language == "ru" {
                        "Русский"
                    } else {
                        "English"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut draft.language, "ru".into(), "Русский");
                        ui.selectable_value(&mut draft.language, "en".into(), "English");
                    });
            });
            note(
                ui,
                tr(
                    "The language changes when you apply settings.",
                    "Язык изменится после применения настроек.",
                ),
            );
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr("Autosave interval", "Интервал автосохранения"));
                ui.add(
                    egui::DragValue::new(&mut draft.autosave_seconds)
                        .range(1..=300)
                        .suffix(tr(" s", " с")),
                );
            });
            ui.separator();
            heading(ui, tr("Interface", "Интерфейс"));
            ui.checkbox(
                &mut draft.media_visible,
                tr("Show media bin", "Показывать медиатеку"),
            );
            ui.checkbox(
                &mut draft.library_outline_open,
                tr("Show library sources", "Показывать источники библиотеки"),
            );
            egui::Grid::new("settings-layout-dimensions")
                .num_columns(2)
                .spacing([16., 6.])
                .show(ui, |ui| {
                    for (label, value, min, max) in [
                        (
                            tr("Library width", "Ширина библиотеки"),
                            &mut draft.library_width,
                            145.,
                            390.,
                        ),
                        (
                            tr("Preview width", "Ширина предпросмотра"),
                            &mut draft.right_width,
                            300.,
                            800.,
                        ),
                        (
                            tr("Media bin height", "Высота медиатеки"),
                            &mut draft.media_height,
                            120.,
                            650.,
                        ),
                        (
                            tr("Slide thumbnail width", "Ширина миниатюры слайда"),
                            &mut draft.thumbnail_width,
                            120.,
                            330.,
                        ),
                    ] {
                        ui.label(label);
                        ui.add(
                            egui::DragValue::new(value)
                                .range(min..=max)
                                .suffix(tr(" pt", " пт")),
                        );
                        ui.end_row();
                    }
                });
            if ui
                .button(tr("Restore default layout", "Вернуть исходную компоновку"))
                .clicked()
            {
                draft.reset_layout();
            }
        }
        SettingsPage::Screens => {
            let audience = workspace
                .outputs
                .iter()
                .filter(|o| o.role == ScreenRole::Audience)
                .count();
            let stage = workspace
                .outputs
                .iter()
                .filter(|o| o.role == ScreenRole::Stage)
                .count();
            ui.label(format!(
                "{}: {audience}    {}: {stage}",
                role_label(ScreenRole::Audience, ru),
                role_label(ScreenRole::Stage, ru)
            ));
            note(
                ui,
                tr(
                    "Configure screen roles, dimensions, layers and Stage layouts in the screen configuration window.",
                    "Настройте назначение, размер, слои и макеты сцены в окне конфигурации экранов.",
                ),
            );
            actions.screens = ui
                .button(tr("Configure Screens…", "Настроить экраны…"))
                .clicked();
            ui.separator();
            heading(ui, tr("Clear Group", "Группа очистки"));
            note(
                ui,
                tr(
                    "Choose the layers cleared by the Clear Group control.",
                    "Выберите слои, которые очищает команда группы очистки.",
                ),
            );
            for layer in Layer::ALL.into_iter().filter(|l| *l != Layer::ScreenColor) {
                let mut enabled = draft.clear_group_layers.contains(&layer);
                if ui.checkbox(&mut enabled, layer_label(layer, ru)).changed() {
                    draft.clear_group_layers.retain(|l| *l != layer);
                    if enabled {
                        draft.clear_group_layers.push(layer);
                    }
                }
            }
        }
        SettingsPage::Media => {
            heading(ui, tr("Media management", "Управление медиа"));
            ui.label(format!(
                "{}: {}",
                tr("Files in this workspace", "Файлов в пространстве"),
                workspace.media.len()
            ));
            note(
                ui,
                tr(
                    "Imported workspace packages collect their media for offline use. Media cues can be set to loop or muted in the media bin.",
                    "Пакеты рабочего пространства собирают медиа для автономной работы. Цикл и отключение звука задаются в медиатеке.",
                ),
            );
            actions.media = ui
                .button(tr("Open media bin", "Открыть медиатеку"))
                .clicked();
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr("Go to end offset", "Отступ перехода к концу"));
                ui.add(
                    egui::DragValue::new(&mut draft.go_to_end_seconds)
                        .range(0.0..=3600.0)
                        .suffix(tr(" s", " с")),
                );
            });
            let missing: Vec<_> = workspace
                .media
                .iter()
                .filter(|m| !std::path::Path::new(&m.path).is_file())
                .collect();
            if missing.is_empty() {
                ui.label(tr(
                    "No missing media files.",
                    "Отсутствующих медиафайлов нет.",
                ));
            } else {
                ui.colored_label(
                    Color32::from_rgb(245, 168, 112),
                    format!(
                        "{}: {}",
                        tr("Missing files", "Отсутствует файлов"),
                        missing.len()
                    ),
                );
                for asset in missing.iter().take(20) {
                    ui.label(&asset.name).on_hover_text(&asset.path);
                }
                note(
                    ui,
                    tr(
                        "Reimport the missing files or restore them to their original locations.",
                        "Импортируйте отсутствующие файлы заново или восстановите их в исходных папках.",
                    ),
                );
            }
        }
        SettingsPage::Audio => {
            heading(ui, tr("Audio output", "Аудиовывод"));
            ui.label(tr(
                "System default audio device",
                "Системное аудиоустройство по умолчанию",
            ));
            note(
                ui,
                tr(
                    "Playback uses the system audio output. Select cues and control playback in the Audio panel.",
                    "Воспроизведение использует системный аудиовыход. Выбор файлов и управление доступны на панели аудио.",
                ),
            );
            actions.audio = ui
                .button(tr("Open Audio panel", "Открыть панель аудио"))
                .clicked();
            ui.separator();
            note(
                ui,
                tr(
                    "Device selection, channel routing and an independent audio mixer are not available yet.",
                    "Выбор устройства, маршрутизация каналов и независимый аудиомикшер пока недоступны.",
                ),
            );
        }
        SettingsPage::Inputs => {
            note(
                ui,
                tr(
                    "Video and audio input capture are not available in this build.",
                    "Захват видео и звука со входных устройств пока недоступен.",
                ),
            );
            ui.separator();
            ui.label(tr(
                "Video · Audio · NDI · AirCast",
                "Видео · Аудио · NDI · AirCast",
            ));
            note(
                ui,
                tr(
                    "Local images, video and audio files can be imported into the media bin.",
                    "Локальные изображения, видео и аудио можно импортировать в медиатеку.",
                ),
            );
            actions.media = ui
                .button(tr("Open media bin", "Открыть медиатеку"))
                .clicked();
        }
        SettingsPage::Network => {
            heading(ui, tr("Local control API", "Локальный API управления"));
            ui.label(if connected {
                tr("Show process connected", "Процесс показа подключён")
            } else {
                tr("Show process disconnected", "Процесс показа не подключён")
            });
            let address = format!("http://127.0.0.1:{port}");
            ui.horizontal_wrapped(|ui| {
                ui.monospace(&address);
                if ui.button(tr("Copy address", "Копировать адрес")).clicked() {
                    ui.ctx().copy_text(address.clone());
                }
            });
            actions.reconnect = ui
                .button(tr("Reconnect show process", "Подключить процесс показа"))
                .clicked();
            ui.separator();
            note(
                ui,
                tr(
                    "Control is currently available on this computer. Network Link, remote discovery, passwords and the official mobile Remote connection are not available yet.",
                    "Управление пока доступно на этом компьютере. Network Link, сетевое обнаружение, пароли и подключение фирменного мобильного Remote ещё недоступны.",
                ),
            );
        }
        SettingsPage::Devices => {
            note(
                ui,
                tr(
                    "MIDI, DMX and external timecode devices are not available in this build.",
                    "Устройства MIDI, DMX и внешнего таймкода пока недоступны.",
                ),
            );
            ui.separator();
            note(
                ui,
                tr(
                    "Keyboard slide controls and local automation remain available from the main window.",
                    "Переключение слайдов с клавиатуры и локальная автоматизация доступны в главном окне.",
                ),
            );
        }
        SettingsPage::Sync => {
            heading(ui, tr("Workspace transfer", "Перенос пространства"));
            note(
                ui,
                tr(
                    "Save a portable workspace package to move presentations, media and screen settings to another computer.",
                    "Сохраните переносимый пакет для передачи презентаций, медиа и настроек экранов на другой компьютер.",
                ),
            );
            actions.backup = ui
                .button(tr(
                    "Export workspace package…",
                    "Экспорт пакета пространства…",
                ))
                .clicked();
            actions.import = ui
                .button(tr(
                    "Import workspace package…",
                    "Импорт пакета пространства…",
                ))
                .clicked();
            ui.separator();
            note(
                ui,
                tr(
                    "Automatic folder and cloud synchronization are not available yet.",
                    "Автоматическая синхронизация папок и облака пока недоступна.",
                ),
            );
            ui.label(tr("Workspace folder", "Папка пространства"));
            ui.add(egui::Label::new(data_dir.display().to_string()).wrap());
        }
        SettingsPage::Groups => {
            let mut groups: Vec<_> = workspace
                .presentations
                .iter()
                .flat_map(|p| p.slides.iter())
                .map(|s| s.group.as_str())
                .filter(|s| !s.is_empty())
                .collect();
            groups.sort_unstable();
            groups.dedup();
            note(
                ui,
                tr(
                    "Groups in the current library. Assign a slide group in the slide editor and choose group order in Arrangements.",
                    "Группы в текущей библиотеке. Группа слайда задаётся в редакторе, порядок групп — в аранжировках.",
                ),
            );
            if groups.is_empty() {
                ui.label(tr("No slide groups.", "Групп слайдов пока нет."));
            }
            for group in groups {
                ui.label(group);
            }
            ui.separator();
            note(
                ui,
                tr(
                    "Global group templates are not available yet.",
                    "Глобальные шаблоны групп пока недоступны.",
                ),
            );
        }
        SettingsPage::Labels => {
            note(
                ui,
                tr(
                    "Slide names and groups are edited with each presentation. Global color-label presets are not available yet.",
                    "Названия и группы слайдов редактируются в презентации. Глобальные цветовые метки пока недоступны.",
                ),
            );
        }
        SettingsPage::SongSelect | SettingsPage::Resi => {
            note(
                ui,
                if page == SettingsPage::SongSelect {
                    tr(
                        "SongSelect sign-in, song search and CCLI reporting are not connected in this build. Local presentations can be imported without an account.",
                        "Вход в SongSelect, поиск песен и отчёты CCLI пока не подключены. Локальные презентации можно импортировать без учётной записи.",
                    )
                } else {
                    tr(
                        "Resi streaming is not connected in this build. Recording and streaming settings will become available with the capture module.",
                        "Трансляции Resi пока не подключены. Настройки записи и трансляции будут доступны вместе с модулем захвата.",
                    )
                },
            );
        }
        SettingsPage::Updates => {
            ui.label(format!("Presentation Studio {}", env!("CARGO_PKG_VERSION")));
            note(
                ui,
                tr(
                    "Install a newer application package to update. Automatic update checks are not available in this build.",
                    "Для обновления установите новую сборку приложения. Автоматическая проверка обновлений пока недоступна.",
                ),
            );
            ui.separator();
            note(
                ui,
                tr(
                    "Workspace data is stored separately from the application installation.",
                    "Данные рабочего пространства хранятся отдельно от установки приложения.",
                ),
            );
        }
    }
    actions
}

impl App {
    pub(crate) fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            self.ui_state.settings.general = None;
            return;
        }
        let mut draft = self
            .ui_state
            .settings
            .general
            .take()
            .unwrap_or_else(|| GeneralDraft::new(&self.workspace, &self.ui_state));
        let mut page = self.ui_state.settings.page;
        let mut search = self.ui_state.settings.search.clone();
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut open = true;
        let mut actions = SettingsActions::default();
        let connected = self.client.snapshot().connected;
        let bounds = ctx.content_rect().shrink(12.);
        egui::Window::new(tr("Settings", "Настройки"))
            .id(egui::Id::new("application-settings"))
            .open(&mut open)
            .collapsible(false)
            .default_size([790., 595.])
            .min_width(650.)
            .max_width(bounds.width().max(650.))
            .constrain_to(bounds)
            .show(ctx, |ui| {
                let height = (bounds.height() - 135.).clamp(260., 445.);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(157., height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut search)
                                    .hint_text(tr("Search", "Поиск"))
                                    .desired_width(147.),
                            );
                            let query = search.to_lowercase();
                            egui::ScrollArea::vertical()
                                .id_salt("settings-navigation")
                                .max_height(height - 35.)
                                .show(ui, |ui| {
                                    let mut matches = 0;
                                    for candidate in SettingsPage::ALL {
                                        if query.is_empty()
                                            || candidate.label(ru).to_lowercase().contains(&query)
                                            || candidate.label(!ru).to_lowercase().contains(&query)
                                        {
                                            matches += 1;
                                            ui.selectable_value(
                                                &mut page,
                                                candidate,
                                                candidate.label(ru),
                                            );
                                        }
                                    }
                                    if matches == 0 {
                                        note(
                                            ui,
                                            tr("No matching settings.", "Настройки не найдены."),
                                        );
                                    }
                                });
                        },
                    );
                    ui.add_sized([8., height], egui::Separator::default().vertical());
                    let width = ui.available_width();
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("settings-page", page as u8))
                                .max_height(height)
                                .show(ui, |ui| {
                                    actions = settings_page(
                                        ui,
                                        page,
                                        &mut draft,
                                        &self.workspace,
                                        self.port,
                                        &self.data_dir,
                                        connected,
                                        ru,
                                    );
                                });
                        },
                    );
                });
                if let Some(error) = &self.ui_state.settings.error {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(245, 168, 112), error);
                }
                let buttons = dialog_buttons(ui, ru, true);
                actions.cancel = buttons.cancel.clicked();
                actions.apply = buttons.apply.clicked();
            });
        self.ui_state.settings.page = page;
        self.ui_state.settings.search = search;
        if !open || actions.cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_settings = false;
            self.ui_state.settings.error = None;
            return;
        }
        if actions.apply {
            match self.apply_general_settings(&draft, ru) {
                Ok(()) => {
                    self.ui_state.settings.error = None;
                    self.show_settings = false;
                }
                Err(error) => self.ui_state.settings.error = Some(error),
            }
        }
        if actions.screens {
            self.show_screens = true;
        }
        if actions.keymap {
            self.open_keyboard_mapping_editor(ctx);
        }
        if actions.audio {
            self.ui_state.show_control = ShowControl::Audio;
            self.show_settings = false;
        }
        if actions.media {
            self.ui_state.media_visible = true;
            self.show_settings = false;
        }
        if actions.backup {
            self.save_bundle();
        }
        if actions.import {
            self.import();
        }
        if actions.reconnect {
            self.status = client::ensure_runtime(self.port, &self.data_dir)
                .err()
                .unwrap_or_default();
        }
        if self.show_settings {
            self.ui_state.settings.general = Some(draft);
        }
    }

    fn apply_general_settings(&mut self, draft: &GeneralDraft, ru: bool) -> Result<(), String> {
        if let Some(error) = &self.storage_error {
            return Err(error.clone());
        }
        draft.validate(ru)?;
        let mut candidate = self.workspace.clone();
        candidate.name = draft.name.trim().into();
        candidate.language = draft.language.clone();
        candidate.validate()?;
        let store = self.store.as_ref().ok_or_else(|| {
            self.tr(
                "Workspace storage is unavailable.",
                "Хранилище пространства недоступно.",
            )
            .to_string()
        })?;
        store
            .save_workspace(&candidate)
            .map_err(|e| e.to_string())?;
        if candidate.name != self.workspace.name || candidate.language != self.workspace.language {
            self.checkpoint();
        }
        self.workspace = candidate;
        self.dirty = false;
        self.last_save = Instant::now();
        draft.apply_layout(&mut self.ui_state);
        self.save_ui_preferences();
        self.client.workspace(&self.workspace);
        self.status = self.tr("Settings applied", "Настройки применены").into();
        Ok(())
    }

    pub(crate) fn screens_dialog(&mut self, ctx: &egui::Context) {
        if self.show_screens && self.features.profile_pending {
            egui::Window::new(self.tr("Configure Screens", "Настройка экранов"))
                .id(egui::Id::new("screens-import-wait"))
                .show(ctx, |ui| {
                    ui.spinner();
                    ui.label(self.tr(
                        "Loading screen configuration…",
                        "Загрузка конфигурации экранов…",
                    ));
                });
            return;
        }
        self.reconcile_screen_application();
        if !self.show_screens {
            self.ui_state.settings.screens = None;
            return;
        }
        let mut draft = self
            .ui_state
            .settings
            .screens
            .take()
            .unwrap_or_else(|| ScreensDraft::new(&self.workspace));
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let connected = self.client.snapshot().connected;
        let busy = self.ui_state.settings.pending.is_some();
        let mut open = true;
        let mut cancel = false;
        let mut apply = false;
        let bounds = ctx.content_rect().shrink(12.);
        egui::Window::new(tr("Configure Screens", "Настройка экранов"))
            .id(egui::Id::new("configure-screens"))
            .open(&mut open)
            .collapsible(false)
            .default_size([850., 610.])
            .min_width(680.)
            .max_width(bounds.width().max(680.))
            .constrain_to(bounds)
            .show(ctx, |ui| {
                screens_body(
                    ui,
                    &mut draft,
                    &self.workspace.stage_layouts,
                    ru,
                    (bounds.height() - 190.).clamp(250., 440.),
                );
                if !connected {
                    note(
                        ui,
                        tr(
                            "Connect the show process to apply this configuration.",
                            "Подключите процесс показа для применения конфигурации.",
                        ),
                    );
                }
                if busy {
                    ui.label(tr(
                        "Waiting for the show to confirm the screen configuration…",
                        "Ожидание подтверждения конфигурации процессом показа…",
                    ));
                }
                if let Some(error) = draft
                    .error
                    .as_ref()
                    .or(self.ui_state.settings.error.as_ref())
                {
                    ui.colored_label(Color32::from_rgb(245, 168, 112), error);
                }
                let buttons = dialog_buttons(ui, ru, connected && !busy);
                cancel = buttons.cancel.clicked();
                apply = buttons.apply.clicked();
            });
        if !open || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_screens = false;
            return;
        }
        if apply {
            match self.apply_screen_draft(&draft, ru) {
                Ok(()) => {
                    draft.error = None;
                    self.ui_state.settings.error = None;
                }
                Err(error) => draft.error = Some(error),
            }
        }
        self.ui_state.settings.screens = Some(draft);
    }

    fn apply_screen_draft(&mut self, draft: &ScreensDraft, ru: bool) -> Result<(), String> {
        if let Some(error) = &self.storage_error {
            return Err(error.clone());
        }
        if !self.client.snapshot().connected {
            return Err(self
                .tr(
                    "The show process is disconnected.",
                    "Процесс показа не подключён.",
                )
                .into());
        }
        let candidate = draft.candidate(&self.workspace, ru)?;
        let store = self.store.as_ref().ok_or_else(|| {
            self.tr(
                "Workspace storage is unavailable.",
                "Хранилище пространства недоступно.",
            )
            .to_string()
        })?;
        store
            .save_workspace(&candidate)
            .map_err(|e| e.to_string())?;
        self.checkpoint();
        self.workspace = candidate;
        self.dirty = false;
        self.last_save = Instant::now();
        self.features.pending_outputs = self
            .workspace
            .outputs
            .iter()
            .map(|o| (o.id.clone(), o.enabled))
            .collect();
        self.ui_state.settings.pending = Some(PendingScreens {
            outputs: self.workspace.outputs.clone(),
            assignments: self.workspace.stage_assignments.clone(),
            started: Instant::now(),
        });
        self.client.workspace(&self.workspace);
        self.client.command(Command::SetOutputs {
            outputs: self.workspace.outputs.clone(),
        });
        self.client.command(Command::SetStageLayouts {
            layouts: self.workspace.stage_layouts.clone(),
            assignments: self.workspace.stage_assignments.clone(),
        });
        self.status = self
            .tr(
                "Screen configuration saved; waiting for show confirmation…",
                "Конфигурация экранов сохранена; ожидание подтверждения показа…",
            )
            .into();
        Ok(())
    }

    fn reconcile_screen_application(&mut self) {
        let Some(pending) = self.ui_state.settings.pending.take() else {
            return;
        };
        let snapshot = self.client.snapshot();
        if snapshot.connected
            && snapshot.state.outputs == pending.outputs
            && snapshot.state.stage_assignments == pending.assignments
        {
            self.status = self
                .tr(
                    "Screen configuration applied",
                    "Конфигурация экранов применена",
                )
                .into();
            self.ui_state.settings.error = None;
        } else if pending.started.elapsed() > Duration::from_secs(8) {
            let error = self.tr("The show has not confirmed the screen configuration. Check the connection and apply again.","Процесс показа не подтвердил конфигурацию экранов. Проверьте подключение и примените снова.").to_string();
            self.status = error.clone();
            self.ui_state.settings.error = Some(error);
        } else {
            self.ui_state.settings.pending = Some(pending);
        }
    }
}

fn screens_body(
    ui: &mut egui::Ui,
    draft: &mut ScreensDraft,
    layouts: &[StageLayout],
    ru: bool,
    height: f32,
) {
    let tr = |en, rus| if ru { rus } else { en };
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(184.,height),egui::Layout::top_down(egui::Align::Min),|ui| {
            egui::ScrollArea::vertical().id_salt("screens-list").max_height(height-100.).show(ui,|ui| {
                for role in [ScreenRole::Audience,ScreenRole::Stage] {
                    ui.label(RichText::new(role_label(role,ru)).strong());
                    for output in draft.outputs.iter().filter(|o|o.role == role) {
                        let text = format!("{} {}",if output.enabled { "●" } else { "○" },output.name);
                        let response = ui.add_sized([172.,26.],egui::Button::selectable(draft.selected.as_ref()==Some(&output.id),RichText::new(text)).wrap_mode(egui::TextWrapMode::Truncate));
                        if response.clicked() { draft.selected = Some(output.id.clone()); }
                        response.on_hover_text(&output.name);
                    }
                    ui.add_space(8.);
                }
            });
            ui.menu_button(tr("Add Screen","Добавить экран"),|ui| {
                for role in [ScreenRole::Audience,ScreenRole::Stage] {
                    if ui.add_enabled(draft.outputs.len()<16,egui::Button::new(role_label(role,ru))).clicked() { draft.add(role,ru); ui.close(); }
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(draft.selected.is_some()&&draft.outputs.len()<16,egui::Button::new(tr("Duplicate","Копия"))).clicked() { draft.duplicate_selected(ru); }
                if ui.add_enabled(draft.selected.is_some(),egui::Button::new(tr("Remove","Удалить"))).clicked() { draft.remove_selected(); }
            });
        });
        ui.add_sized([8., height], egui::Separator::default().vertical());
        let width = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(width,height),egui::Layout::top_down(egui::Align::Min),|ui| {
            egui::ScrollArea::vertical().id_salt("screen-properties").max_height(height).show(ui,|ui| {
                let Some(output) = draft.outputs.iter_mut().find(|o|Some(&o.id)==draft.selected.as_ref()) else {
                    ui.label(tr("Add a screen to configure output.","Добавьте экран для настройки вывода.")); return;
                };
                heading(ui,tr("Screen","Экран"));
                ui.add(egui::TextEdit::singleline(&mut output.name).id_salt("output-name").desired_width(f32::INFINITY));
                ui.checkbox(&mut output.enabled,tr("Enabled","Включён"));
                ui.horizontal(|ui| {
                    ui.label(tr("Role","Назначение"));
                    let old_role = output.role;
                    egui::ComboBox::from_id_salt("screen-role").selected_text(role_label(output.role,ru)).show_ui(ui,|ui| {
                        ui.selectable_value(&mut output.role,ScreenRole::Audience,role_label(ScreenRole::Audience,ru));
                        ui.selectable_value(&mut output.role,ScreenRole::Stage,role_label(ScreenRole::Stage,ru));
                    });
                    if old_role != output.role && output.role != ScreenRole::Stage { draft.assignments.remove(&output.id); }
                });
                ui.separator(); heading(ui,tr("Output","Вывод"));
                let current = match &output.target { OutputTarget::Placeholder => tr("Placeholder","Виртуальный экран"), OutputTarget::System{monitor:None,..} => tr("Window","Окно"), OutputTarget::System{monitor:Some(_),..} => tr("Assigned monitor (unavailable)","Назначенный монитор (недоступен)"), OutputTarget::Ndi => "NDI", OutputTarget::Blackmagic => "Blackmagic / SDI", OutputTarget::Syphon => "Syphon" };
                egui::ComboBox::from_id_salt("screen-output-target").width(240.).selected_text(current).show_ui(ui,|ui| {
                    ui.selectable_value(&mut output.target,OutputTarget::Placeholder,tr("Placeholder","Виртуальный экран"));
                    let system = matches!(output.target,OutputTarget::System {monitor:None,..});
                    if ui.selectable_label(system,tr("Window","Окно")).clicked() { output.target=OutputTarget::System{monitor:None,fullscreen:false}; }
                    ui.separator();
                    for label in [tr("Assigned monitor","Назначенный монитор"),"NDI","Blackmagic / SDI","Syphon"] { ui.add_enabled(false,egui::Button::new(label)).on_disabled_hover_text(tr("Not available in this build","Недоступно в этой версии")); }
                });
                if let OutputTarget::System{monitor:None,fullscreen}=&mut output.target { ui.checkbox(fullscreen,tr("Fullscreen on the current display","Полный экран на текущем дисплее")); }
                if matches!(output.target,OutputTarget::Placeholder) { note(ui,tr("The screen is configured without opening a display window.","Экран настраивается без открытия окна вывода.")); }
                ui.horizontal(|ui| {
                    ui.label(tr("Size","Размер")); ui.add(egui::DragValue::new(&mut output.width).range(1..=16384).suffix(" px")); ui.label("×"); ui.add(egui::DragValue::new(&mut output.height).range(1..=16384).suffix(" px"));
                });
                ui.horizontal_wrapped(|ui| {
                    for (label,w,h) in [("720p",1280,720),("1080p",1920,1080),("4K UHD",3840,2160)] { if ui.small_button(label).clicked() { output.width=w; output.height=h; } }
                });
                ui.separator();
                if output.role==ScreenRole::Stage {
                    heading(ui,tr("Stage Layout","Макет сцены"));
                    let mut assignment = draft.assignments.get(&output.id).cloned().unwrap_or_default();
                    let current = layouts.iter().find(|l|l.id==assignment).map(|l|l.name.as_str()).unwrap_or(tr("Default","Основной"));
                    egui::ComboBox::from_id_salt("stage-output-layout").selected_text(current).width(240.).show_ui(ui,|ui| {
                        ui.selectable_value(&mut assignment,String::new(),tr("Default","Основной"));
                        for layout in layouts { ui.selectable_value(&mut assignment,layout.id.clone(),&layout.name); }
                    });
                    if assignment.is_empty() { draft.assignments.remove(&output.id); } else { draft.assignments.insert(output.id.clone(),assignment); }
                    note(ui,tr("The default layout includes current and next slide, clock, timer and Stage message.","Основной макет включает текущий и следующий слайд, часы, таймер и сообщение на сцену."));
                } else {
                    heading(ui,tr("Visible Layers","Видимые слои"));
                    for layer in Layer::ALL { ui.checkbox(output.layers.entry(layer).or_insert(true),layer_label(layer,ru)); }
                }
            });
        });
    });
    ui.separator();
    note(
        ui,
        tr(
            "Changes reach the show only after Apply. Physical monitor assignment, grouped screens, edge blending and professional output devices are not available in this build.",
            "Изменения попадут в показ после применения. Назначение физических мониторов, группы экранов, сшивка и профессиональные устройства вывода пока недоступны.",
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_and_screens_windows_keep_apply_cancel_inside_the_viewport() {
        for language in ["en", "ru"] {
            for size in [Vec2::new(1280., 720.), Vec2::new(1728., 951.)] {
                for screens in [false, true] {
                    let directory = tempfile::tempdir().unwrap();
                    let context = egui::Context::default();
                    let mut app = App::open(
                        &context,
                        directory.path().into(),
                        0,
                        true,
                        None,
                        false,
                        false,
                    );
                    app.workspace.language = language.into();
                    app.show_settings = !screens;
                    app.show_screens = screens;
                    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    for _ in 0..3 {
                        let mut output = context.run_ui(
                            egui::RawInput {
                                screen_rect: Some(viewport),
                                ..Default::default()
                            },
                            |_| {
                                if screens {
                                    app.screens_dialog(&context);
                                } else {
                                    app.settings_dialog(&context);
                                }
                            },
                        );
                        output.textures_delta.clear();
                    }
                    let footer = context
                        .data(|data| {
                            data.get_temp::<egui::Rect>(egui::Id::new("settings-footer-bounds"))
                        })
                        .unwrap();
                    assert!(
                        viewport.contains_rect(footer),
                        "{language} {size:?} screens={screens}: footer {footer:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn apply_persists_language_autosave_and_layout_but_cancel_and_save_failures_do_not() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        let original = serde_json::to_value(&app.workspace).unwrap();
        app.show_settings = true;
        let mut draft = GeneralDraft::new(&app.workspace, &app.ui_state);
        draft.name = "Служение".into();
        draft.language = "ru".into();
        draft.autosave_seconds = 15;
        draft.library_width = 205.;
        app.ui_state.settings.general = Some(draft.clone());
        app.show_settings = false;
        app.settings_dialog(&context);
        assert!(app.ui_state.settings.general.is_none());
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
        app.storage_error = Some("Read-only recovery workspace".into());
        assert!(app.apply_general_settings(&draft, true).is_err());
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
        assert_eq!(app.ui_state.autosave_seconds, 4);
        app.storage_error = None;
        app.apply_general_settings(&draft, true).unwrap();
        assert_eq!(app.workspace.language, "ru");
        assert_eq!(app.workspace.name, "Служение");
        assert_eq!(app.ui_state.autosave_seconds, 15);
        assert_eq!(app.ui_state.library_width, 205.);
        let saved = app
            .store
            .as_ref()
            .unwrap()
            .load_workspace()
            .unwrap()
            .unwrap();
        assert_eq!(saved.language, "ru");
        assert_eq!(saved.name, "Служение");
        let preferences: serde_json::Value = serde_json::from_slice(
            &std::fs::read(directory.path().join("operator-layout.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(preferences["autosave_seconds"], 15);
        assert!(!app.dirty);
    }
    #[test]
    fn invalid_and_cancelled_screen_drafts_preserve_saved_and_confirmed_show() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        app.save();
        let original = serde_json::to_value(&app.workspace).unwrap();
        let live = serde_json::to_value(&app.client.snapshot().state).unwrap();
        let mut draft = ScreensDraft::new(&app.workspace);
        draft.add(ScreenRole::Audience, false);
        draft.outputs[0].width = 0;
        assert!(app.apply_screen_draft(&draft, false).is_err());
        app.ui_state.settings.screens = Some(draft);
        app.show_screens = false;
        app.screens_dialog(&context);
        assert!(app.ui_state.settings.screens.is_none());
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), original);
        assert_eq!(
            serde_json::to_value(
                app.store
                    .as_ref()
                    .unwrap()
                    .load_workspace()
                    .unwrap()
                    .unwrap()
            )
            .unwrap(),
            original
        );
        assert_eq!(
            serde_json::to_value(&app.client.snapshot().state).unwrap(),
            live
        );
    }
    #[test]
    fn dialog_footer_pointer_actions_respect_disabled_apply_and_cancel() {
        fn frame(
            context: &egui::Context,
            enabled: bool,
            events: Vec<egui::Event>,
        ) -> DialogButtons {
            let mut buttons = None;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(440., 150.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    buttons = Some(dialog_buttons(ui, true, enabled));
                },
            );
            output.textures_delta.clear();
            buttons.unwrap()
        }
        fn click(context: &egui::Context, enabled: bool, point: egui::Pos2) -> DialogButtons {
            frame(
                context,
                enabled,
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            frame(
                context,
                enabled,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            )
        }
        let context = egui::Context::default();
        let buttons = frame(&context, false, vec![]);
        assert!(
            !click(&context, false, buttons.apply.rect.center())
                .apply
                .clicked()
        );
        let buttons = frame(&context, true, vec![]);
        assert!(
            click(&context, true, buttons.apply.rect.center())
                .apply
                .clicked()
        );
        let buttons = frame(&context, true, vec![]);
        assert!(
            click(&context, true, buttons.cancel.rect.center())
                .cancel
                .clicked()
        );
    }
    #[test]
    fn settings_draft_cancel_and_invalid_values_leave_documents_and_layout_unchanged() {
        let workspace = Workspace::demo();
        let mut ui = UiState::default();
        let original = serde_json::to_value(&workspace).unwrap();
        let mut draft = GeneralDraft::new(&workspace, &ui);
        draft.name = "Changed".into();
        draft.language = "ru".into();
        draft.library_width = 250.;
        drop(draft);
        assert_eq!(serde_json::to_value(&workspace).unwrap(), original);
        assert_eq!(ui.library_width, 172.);
        let mut draft = GeneralDraft::new(&workspace, &ui);
        draft.library_width = f32::NAN;
        assert!(draft.validate(false).is_err());
        assert_eq!(ui.library_width, 172.);
        draft.library_width = 250.;
        draft.autosave_seconds = 12;
        draft.clear_group_layers = vec![Layer::Slide, Layer::Slide, Layer::ScreenColor];
        draft.validate(false).unwrap();
        draft.apply_layout(&mut ui);
        assert_eq!(ui.library_width, 250.);
        assert_eq!(ui.autosave_seconds, 12);
        assert_eq!(ui.clear_group_layers, vec![Layer::Slide]);
        assert_eq!(serde_json::to_value(&workspace).unwrap(), original);
    }
    #[test]
    fn screens_duplicate_remove_and_role_assignments_preserve_source_and_stable_ids() {
        let mut workspace = Workspace {
            outputs: vec![OutputConfig::placeholder("Audience", ScreenRole::Audience)],
            ..Default::default()
        };
        workspace.outputs[0].enabled = true;
        let original = serde_json::to_value(&workspace).unwrap();
        let mut draft = ScreensDraft::new(&workspace);
        draft.duplicate_selected(false);
        assert_eq!(draft.outputs.len(), 2);
        assert!(!draft.outputs[1].enabled);
        assert_ne!(draft.outputs[0].id, draft.outputs[1].id);
        draft.remove_selected();
        assert_eq!(draft.outputs, workspace.outputs);
        draft.add(ScreenRole::Stage, true);
        assert_eq!(draft.outputs[1].role, ScreenRole::Stage);
        let candidate = draft.candidate(&workspace, true).unwrap();
        assert_eq!(candidate.outputs.len(), 2);
        assert_eq!(serde_json::to_value(&workspace).unwrap(), original);
        draft
            .assignments
            .insert(draft.outputs[0].id.clone(), "missing".into());
        assert!(draft.candidate(&workspace, true).is_err());
    }
    #[test]
    fn screen_validation_refuses_bad_geometry_duplicate_ids_and_unavailable_enabled_outputs() {
        let workspace = Workspace::default();
        let mut draft = ScreensDraft::new(&workspace);
        draft.add(ScreenRole::Audience, false);
        draft.outputs[0].target = OutputTarget::Ndi;
        draft.outputs[0].enabled = true;
        assert!(
            draft
                .candidate(&workspace, false)
                .unwrap_err()
                .contains("not available")
        );
        draft.outputs[0].enabled = false;
        assert!(draft.candidate(&workspace, false).is_ok());
        draft.outputs[0].width = 0;
        assert!(draft.candidate(&workspace, false).is_err());
        draft.outputs[0].width = 1920;
        draft.outputs.push(draft.outputs[0].clone());
        assert!(draft.candidate(&workspace, false).is_err());
    }
    #[test]
    fn all_settings_pages_and_screen_editor_fit_both_languages() {
        let ctx = egui::Context::default();
        super::super::configure_style(&ctx);
        let workspace = Workspace::demo();
        let mut draft = GeneralDraft::new(&workspace, &UiState::default());
        for ru in [false, true] {
            for page in SettingsPage::ALL {
                let mut used = egui::Rect::NOTHING;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(520., 580.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(480.)
                            .show(ui, |ui| {
                                settings_page(
                                    ui,
                                    page,
                                    &mut draft,
                                    &workspace,
                                    18180,
                                    std::path::Path::new("/home/user/Presentation Studio"),
                                    false,
                                    ru,
                                );
                            });
                        used = ui.min_rect();
                    },
                );
                output.textures_delta.clear();
                assert!(used.width() <= 520.1, "{}: {:?}", page.label(ru), used);
            }
        }
        for ru in [false, true] {
            let mut screens = ScreensDraft::new(&workspace);
            screens.add(ScreenRole::Stage, ru);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(800., 580.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    screens_body(ui, &mut screens, &[], ru, 420.);
                    assert!(ui.min_rect().width() <= 800.1);
                },
            );
            output.textures_delta.clear();
        }
    }
}
