//! Desktop preferences save validated changes. Screen routing uses a separate draft.
use super::{Icon, MUTED, ShowControl, UiState};
#[path = "settings_auxiliary.rs"]
mod auxiliary;
#[path = "settings_controls.rs"]
pub(super) mod controls;
#[path = "midi_map.rs"]
mod midi_map;
#[path = "screens_body.rs"]
mod screen;
use crate::*;
use controls::{disabled, link_row, muted, option, row, section, setting};
use egui::{Color32, RichText, Vec2};
use screen::screens_body;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SettingsPage {
    Account,
    #[default]
    General,
    Updates,
    Screens,
    Audio,
    Network,
    Inputs,
    Devices,
    Media,
    Import,
    Integrations,
    Groups,
    Labels,
}
impl SettingsPage {
    pub(crate) const ALL: [Self; 13] = [
        Self::Account,
        Self::General,
        Self::Updates,
        Self::Screens,
        Self::Audio,
        Self::Network,
        Self::Inputs,
        Self::Devices,
        Self::Media,
        Self::Import,
        Self::Integrations,
        Self::Groups,
        Self::Labels,
    ];
    pub(crate) fn label(self, ru: bool) -> &'static str {
        let (en, rus) = match self {
            Self::Account => ("Account", "Аккаунт"),
            Self::General => ("General", "Общее"),
            Self::Updates => ("Updates", "Обновления"),
            Self::Screens => ("Screens", "Экраны"),
            Self::Audio => ("Audio", "Аудио"),
            Self::Network => ("Network", "Сеть"),
            Self::Inputs => ("Inputs", "Входы"),
            Self::Devices => ("Devices", "Устройства"),
            Self::Media => ("Media", "Медиафайл"),
            Self::Import => ("Import", "Импорт"),
            Self::Integrations => ("Integrations", "Интеграции"),
            Self::Groups => ("Groups", "Группы"),
            Self::Labels => ("Slide Labels", "Ярлыки слайдов"),
        };
        if ru { rus } else { en }
    }
}
#[derive(Default)]
pub(crate) struct SettingsUiState {
    pub page: SettingsPage,
    pub preferences_size: Option<[f32; 2]>,
    pub screens_size: Option<[f32; 2]>,
    pub media_inspector_size: Option<[f32; 2]>,
    back: Vec<SettingsPage>,
    forward: Vec<SettingsPage>,
    pub(crate) manager: bool,
    workspaces: auxiliary::Manager,
    bounds: Option<egui::Rect>,
    cleanup: bool,
    aircast: bool,
    midi: bool,
    midi_start: u8,
    probed: bool,
    discovery: Option<std::sync::mpsc::Receiver<Vec<(String, String)>>>,
    pub(crate) minimized: bool,
    local: bool,
    settings_dirty: bool,
    configure_button: Option<egui::Rect>,
    notes: bool,
    show_help: bool,
    search: String,
    general: Option<GeneralDraft>,
    screens: Option<ScreensDraft>,
    failed_screens: Option<Vec<OutputConfig>>,
    screen_focus: Option<(String, screen::ScreenTab, usize, Option<usize>)>,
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
    clear_audio: bool,
    options: StudioSettings,
    group_index: Option<usize>,
    label_index: Option<usize>,
    slots: Vec<presenter_store::LocalWorkspace>,
    detail: Option<String>,
    audio_mode: bool,
    input_index: usize,
    devices: Vec<(String, String)>,
    selected_device: Option<usize>,
    active_midi: HashSet<usize>,
    page: SettingsPage,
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
            clear_audio: ui.clear_group_audio,
            options: workspace.settings.clone(),
            group_index: None,
            label_index: None,
            slots: vec![],
            detail: None,
            audio_mode: false,
            input_index: 0,
            devices: vec![],
            selected_device: None,
            active_midi: HashSet::new(),
            page: SettingsPage::General,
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
                (self.right_width, 280., 800.),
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
        ui.clear_group_audio = self.clear_audio;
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
    choice: screen::matrix::Selection,
    identify: bool,
    patterns: bool,
    tab: screen::ScreenTab,
    custom: Option<screen::NewScreen>,
    outputs: Vec<OutputConfig>,
    assignments: BTreeMap<String, String>,
    selected: Option<String>,
    error: Option<String>,
}
impl ScreensDraft {
    fn new(workspace: &Workspace) -> Self {
        Self {
            outputs: workspace.outputs.clone(),
            choice: Default::default(),
            identify: false,
            patterns: false,
            tab: Default::default(),
            custom: None,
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
        (Layer::Props, true) => "Объекты",
        (Layer::Messages, false) => "Messages",
        (Layer::Messages, true) => "Титры",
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
        for endpoint in output.projected_devices() {
            if !matches!(
                endpoint.target,
                OutputTarget::Placeholder
                    | OutputTarget::System { monitor: None, .. }
                    | OutputTarget::System {
                        fullscreen: true,
                        ..
                    }
            ) {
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
    website: Option<&'static str>,
    manager: bool,
    switch_to: Option<String>,
    notes: bool,
    updates: bool,
    group_keys: bool,
    cleanup: bool,
    legacy: bool,
    aircast: bool,
    midi: bool,
    midi_toggle: Option<usize>,
    video_inputs: bool,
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

fn local_preferences(
    ui: &mut egui::Ui,
    draft: &mut GeneralDraft,
    workspace: &Workspace,
    data_dir: &std::path::Path,
    ru: bool,
) -> SettingsActions {
    let tr = |en, rus| if ru { rus } else { en };
    let mut actions = SettingsActions::default();
    controls::set_widths(ui);
    section(ui, tr("Local preferences", "Локальные настройки"));
    ui.horizontal(|ui| {
        actions.audio = ui
            .button(tr("Open Audio Bin", "Открыть панель аудио"))
            .clicked();
        actions.reconnect = ui
            .button(tr("Reconnect Show", "Подключить показ"))
            .clicked();
    });
    ui.add(
        egui::TextEdit::singleline(&mut draft.name)
            .id_salt("settings-workspace-name")
            .desired_width(f32::INFINITY),
    );
    actions.keymap = ui
        .button(tr("Keyboard mappings…", "Назначения клавиш…"))
        .clicked();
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
                    280.,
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
        draft.library_width = 190.;
        draft.right_width = 374.;
        draft.media_height = 234.;
        draft.thumbnail_width = 320.;
    }
    ui.add_space(18.);
    ui.separator();
    heading(ui, tr("Clear Group", "Группа очистки"));
    note(
        ui,
        tr(
            "Choose the layers cleared by the Clear Group control.",
            "Выберите слои, которые очищает команда группы очистки.",
        ),
    );
    ui.checkbox(&mut draft.clear_audio, tr("Audio", "Аудио"));
    for layer in Layer::ALL.into_iter().filter(|l| *l != Layer::ScreenColor) {
        let mut enabled = draft.clear_group_layers.contains(&layer);
        if ui.checkbox(&mut enabled, layer_label(layer, ru)).changed() {
            draft.clear_group_layers.retain(|l| *l != layer);
            if enabled {
                draft.clear_group_layers.push(layer);
            }
        }
    }
    ui.add_space(23.);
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
    section(ui, tr("Text import", "Импорт текста"));
    option(
        ui,
        tr("Split at blank lines", "Разделять по пустым строкам"),
        "",
        &mut draft.options.import_empty_lines,
    );
    row(ui, 41., |ui| {
        setting(
            ui,
            tr(
                "Lines per slide (0 = no limit)",
                "Строк на слайде (0 — без ограничения)",
            ),
            |ui| ui.add(egui::DragValue::new(&mut draft.options.import_lines).range(0..=64)),
        );
    });
    section(ui, tr("Workspace transfer", "Перенос пространства"));
    actions.legacy = ui
        .button(tr(
            "Import legacy workspace…",
            "Импортировать рабочую область из папки…",
        ))
        .clicked();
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

    actions
}

#[allow(clippy::too_many_arguments)]
fn settings_page(
    ui: &mut egui::Ui,
    page: SettingsPage,
    draft: &mut GeneralDraft,
    workspace: &Workspace,
    port: u16,
    _data_dir: &std::path::Path,
    account: &mut online::account::Account,
    connected: bool,
    ru: bool,
) -> SettingsActions {
    let tr = |en, rus| if ru { rus } else { en };
    let mut actions = SettingsActions::default();
    controls::set_widths(ui);
    match page {
        SettingsPage::General => {
            ui.label(
                RichText::new(tr("Workspace", "Раб. пространство")).font(brand::font(12., true)),
            );
            ui.add_space(6.);
            row(ui, 68., |ui| {
                setting(
                    ui,
                    tr("Active workspace", "Активное рабочее пространство"),
                    |ui| {
                        let button = ui.add_sized(
                            [175., 22.],
                            egui::Button::new(
                                RichText::new(format!("{}  ⌄", draft.name)).color(MUTED),
                            )
                            .truncate()
                            .frame(false),
                        );
                        egui::Popup::menu(&button)
                            .frame(crate::ui::toolbar::menu::menu_frame_for(true))
                            .show(|ui| {
                                crate::ui::toolbar::menu::desktop_menu_style(ui);
                                ui.set_min_width(276.);
                                let row = crate::ui::toolbar::popovers::row;
                                if draft.slots.is_empty() {
                                    row(ui, &draft.name, "", true, true);
                                }
                                for slot in &draft.slots {
                                    let name = if slot.active { &draft.name } else { &slot.name };
                                    if row(ui, name, "", slot.active, true).clicked() {
                                        if !slot.active {
                                            actions.switch_to = Some(slot.id.clone());
                                        }
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui
                                    .button(tr(
                                        "Manage Workspaces…",
                                        "Управление рабочими пространствами…",
                                    ))
                                    .clicked()
                                {
                                    actions.manager = true;
                                    ui.close();
                                }
                            });
                    },
                );
                muted(
                    ui,
                    tr(
                        "Choose the workspace and supporting files used on this computer.",
                        "Измените рабочее пространство или вспомогательные файлы, используемые в этой установке Ekkya Studio.",
                    ),
                );
            });
            ui.add_space(26.);
            option(
                ui,
                tr(
                    "Show church integrations",
                    "Показать интеграции с религиозными организациями",
                ),
                tr(
                    "Show Bible, copyright and worship service tools.",
                    "Показывать функции для церкви, включая Библию, авторские права и интеграции.",
                ),
                &mut draft.options.church_tools,
            );
            disabled(
                ui,
                tr("Send crash reports", "Отправлять отчёты о сбоях"),
                tr(
                    "Logs remain on this computer. Upload is unavailable.",
                    "Журнал хранится на компьютере. Отправка отчётов недоступна.",
                ),
            );
            disabled(
                ui,
                tr(
                    "Send Ekkya Studio analytics",
                    "Отправка аналитики Ekkya Studio",
                ),
                tr(
                    "This build does not collect or send analytics.",
                    "Сбор и отправка статистики использования отключены.",
                ),
            );
            ui.add_space(10.);
            section(ui, tr("Language", "Язык"));
            row(ui, 56., |ui| {
                setting(
                    ui,
                    tr("Preferred language", "Предпочитаемый язык"),
                    |ui| {
                        let value = if draft.language == "ru" {
                            "Русский"
                        } else {
                            "English"
                        };
                        egui::ComboBox::from_id_salt("settings-language")
                            .width(144.)
                            .selected_text(value)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut draft.language, "ru".into(), "Русский");
                                ui.selectable_value(&mut draft.language, "en".into(), "English");
                            });
                    },
                );
                muted(
                    ui,
                    tr(
                        "Choose the interface language for this workspace.",
                        "Выберите язык интерфейса для рабочего пространства.",
                    ),
                );
            });
            if draft.options.church_tools {
                section(ui, tr("Copyright", "Авторские права"));
                option(
                    ui,
                    tr("Display copyright", "Включить отображение авторских прав"),
                    "",
                    &mut draft.options.copyright,
                );
                if draft.options.copyright {
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.options.copyright_text)
                            .hint_text(tr("Copyright notice", "Строка авторских прав"))
                            .char_limit(420)
                            .desired_width(f32::INFINITY),
                    );
                }
                ui.add_space(14.);
                if link_row(
                    ui,
                    Icon::Globe,
                    tr("Copyright reporting", "Отчётность об авторских правах"),
                    tr(
                        "SongSelect and CCLI reporting",
                        "Управление интеграцией с CCLI",
                    ),
                ) {
                    actions.legacy = false;
                    draft.detail =
                        Some(tr("Copyright Reporting", "Отчетность об авторских правах").into());
                }
            }
        }
        SettingsPage::Screens => {
            option(
                ui,
                tr(
                    "Automatically enable screens at startup",
                    "Автоматически включать экраны при запуске",
                ),
                tr(
                    "Enable assigned Audience and Stage outputs when opening a new show.",
                    "Экраны сцены и зрительного зала будут включаться автоматически при запуске приложения. Этот параметр влияет только на вывод изображения.",
                ),
                &mut draft.options.auto_screens,
            );
            option(
                ui,
                tr(
                    "Show performance statistics",
                    "Показывать на экране статистику производительности",
                ),
                tr(
                    "Show the frame rate and screen resolution on each output.",
                    "Если включено, на экранах будет отображаться количество отрисованных кадров в секунду и разрешение экрана.",
                ),
                &mut draft.options.stats,
            );
            option(
                ui,
                tr("Ignore background colors", "Игнорировать цвета фона"),
                tr(
                    "Ignore the background colors of the presentation slides.",
                    "Игнорировать цвета фона презентации и слайдов для всего подлежащего отрисовке контента.",
                ),
                &mut draft.options.ignore_background,
            );
            ui.add_space(25.);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr("Rendering", "Отрисовка")).font(brand::font(12., true)),
                );
                ui.add_sized([22., 22.], egui::Button::new("?").corner_radius(11.))
                    .on_hover_text(tr(
                        "Rendering controls affect every output.",
                        "Настройки отрисовки используются для всех экранов.",
                    ));
            });
            ui.add_space(7.);
            row(ui, 40., |ui| {
                setting(
                    ui,
                    tr("Time source", "Источник сигнала времени"),
                    |ui| {
                        let automatic = tr("Automatic", "Автоматически");
                        egui::ComboBox::from_id_salt("clock-source")
                            .width(151.)
                            .selected_text(automatic)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(true, automatic).clicked() {
                                    ui.close();
                                }
                            })
                    },
                );
            });
            row(ui, 79., |ui| {
                setting(ui, tr("Bit depth", "Глубина бита"), |ui| {
                    egui::ComboBox::from_id_salt("bit-depth")
                        .selected_text(tr("Normal (8-bit)", "Нормальный (8 бит)"))
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(true, tr("Normal (8-bit)", "Нормальный (8 бит)"))
                                .clicked()
                            {
                                ui.close();
                            }
                            ui.add_enabled(
                                false,
                                egui::Button::new(tr("Extended (10-bit)", "Расширенный (10 бит)")),
                            )
                            .on_disabled_hover_text("SDR · 8 bit");
                        });
                });
                muted(
                    ui,
                    tr(
                        "The current graphics backend uses an 8-bit SDR surface.",
                        "Увеличение битовой глубины улучшает качество рендеринга, но требует больше ресурсов. В этой сборке доступен вывод SDR с глубиной 8 бит на канал.",
                    ),
                );
            });
            disabled(
                ui,
                tr(
                    "Disable GPU slide rendering",
                    "Отключить рендеринг слайдов на GPU",
                ),
                tr(
                    "Hardware or software rendering is selected by the system graphics driver.",
                    "Рендеринг слайдов использует графический адаптер, который система выбрала при запуске. Если драйвер не предоставляет аппаратный вывод, программа может задействовать программный адаптер. Ручной выбор на этой странице недоступен.",
                ),
            );
        }
        SettingsPage::Media => {
            ui.label(RichText::new(tr("Media management", "Управление медиафайлами")).strong());
            option(
                ui,
                tr(
                    "Automatically manage media",
                    "Автоматическое управление медиафайлами",
                ),
                tr(
                    "Copy imported files to a managed folder so the show continues if the originals move.",
                    "Копировать добавляемые медиафайлы в каталог рабочего пространства для защиты от перемещения оригиналов.",
                ),
                &mut draft.options.manage_assets,
            );
            ui.add_space(11.);
            row(ui, 85., |ui| {
                setting(
                    ui,
                    tr("Unused media", "Удалить непривязанные медиафайлы"),
                    |ui| {
                        actions.cleanup = ui
                            .add_sized(
                                [147., 22.],
                                egui::Button::new(tr("Review unused media", "Очистить медиафайлы")),
                            )
                            .clicked();
                    },
                );
                muted(
                    ui,
                    tr(
                        "Review unreferenced managed files. Referenced originals and files outside the library are retained.",
                        "Проверьте файлы, которые не используются в показе, презентациях, плейлистах и автоматизации. Внешние оригиналы сохраняются.",
                    ),
                );
            });
            section(ui, tr("Video playback", "Воспроизведение видео"));
            option(
                ui,
                tr(
                    "Alt-click to load video paused",
                    "Alt + щелчок для загрузки видео на паузе",
                ),
                tr(
                    "Press Space to start or pause the selected video.",
                    "Используйте пробел для запуска или паузы выбранного видео.",
                ),
                &mut draft.options.alt_pause,
            );
            section(
                ui,
                tr(
                    "Foreground media and audio",
                    "Поведение медиафайла на переднем плане — аудио",
                ),
            );
            for (i, title) in [
                tr("Presentation", "Презентация"),
                tr("Announcements", "Оповещения"),
            ]
            .into_iter()
            .enumerate()
            {
                row(ui, 41., |ui| {
                    let choices = [
                        (
                            AudioPolicy::Keep,
                            tr("Keep the audio layer", "Не изменять звуковой слой"),
                        ),
                        (
                            AudioPolicy::Clear,
                            tr(
                                "Clear for any foreground media",
                                "Убирать при любом медиафайле",
                            ),
                        ),
                        (
                            AudioPolicy::ClearIfAudible,
                            tr("Clear when media has audio", "Убирать при наличии звука"),
                        ),
                        (
                            AudioPolicy::Pause,
                            tr("Pause and resume", "Пауза и возобновление"),
                        ),
                        (
                            AudioPolicy::PauseIfAudible,
                            tr("Pause for media with audio", "Пауза при наличии звука"),
                        ),
                    ];
                    setting(ui, title, |ui| {
                        let active = &mut draft.options.foreground[i];
                        egui::ComboBox::from_id_salt(("policy", i))
                            .width(245.)
                            .selected_text(choices.iter().find(|a| a.0 == *active).unwrap().1)
                            .show_ui(ui, |ui| {
                                for (mode, text) in choices {
                                    ui.selectable_value(active, mode, text);
                                }
                            });
                    });
                });
            }
        }
        SettingsPage::Audio => controls::audio(ui, draft, ru, &mut actions),
        SettingsPage::Inputs => controls::inputs(ui, draft, ru, &mut actions),
        SettingsPage::Devices => controls::midi(ui, draft, ru, &mut actions),
        SettingsPage::Network => {
            controls::network(ui, draft, ru, port, connected);
        }
        SettingsPage::Import => {
            controls::import_options(ui, &mut draft.options, ru);
        }
        SettingsPage::Groups | SettingsPage::Labels => {
            controls::palette(ui, draft, page == SettingsPage::Groups, ru, &mut actions);
        }
        SettingsPage::Account => {
            ui.add_space(12.);
            let (area, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.), egui::Sense::hover());
            brand::lockup(ui, area.center(), 45.);
            ui.vertical_centered(|ui| {
                ui.label(tr(
                    "Connect Studio to your Ekkya workspace.",
                    "Подключите Studio к своему пространству Ekkya.",
                ));
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} · {}",
                            tr("Local workspace", "На компьютере"),
                            workspace.name
                        ))
                        .color(MUTED),
                    )
                    .truncate(),
                );
                ui.small(tr(
                    "Only your name and organization are used.",
                    "Для входа используются только имя и организация.",
                ));
            });
            ui.add_space(12.);
            egui::Frame::new()
                .fill(Color32::from_gray(35))
                .inner_margin(16)
                .corner_radius(5.)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    account.panel(ui, ru);
                });
            ui.add_space(14.);
            ui.vertical_centered(|ui| {
                ui.label(tr(
                    "Presentations and Bibles stay on this computer.",
                    "Презентации и Библии хранятся на этом компьютере.",
                ));
                ui.label(tr(
                    "You can present offline without signing in.",
                    "Показывать слайды можно без входа и интернета.",
                ));
                if ui
                    .button(tr("Studio features ↗", "Возможности Studio ↗"))
                    .clicked()
                {
                    actions.website = Some(crate::online::FEATURES);
                }
            });
        }
        SettingsPage::Integrations => {
            for (label, icon) in [
                ("Planning Center", Icon::Playlist),
                ("MultiTracks", Icon::Audio),
                (tr("SongSelect by CCLI", "SongSelect от CCLI"), Icon::Globe),
                ("Resi", Icon::Live),
                (tr("Amazing", "Потрясающе"), Icon::Target),
            ] {
                if !draft.options.church_tools && label != "Resi" {
                    continue;
                }
                let status = if label == "Resi" {
                    tr("Not registered", "Не зарегистрирован")
                } else {
                    tr("Signed out", "Выполнен выход")
                };
                if link_row(ui, icon, label, status) {
                    draft.detail = Some(label.into());
                }
            }
        }
        SettingsPage::Updates => {
            row(ui, 54., |ui| {
                setting(
                    ui,
                    tr("Installed version", "Установленная версия"),
                    |ui| ui.weak(env!("CARGO_PKG_VERSION")),
                );
                actions.notes = ui
                    .link(tr(
                        "View release notes…",
                        "Просмотреть примечания к версии…",
                    ))
                    .clicked();
            });
            row(ui, 36., |ui| {
                let date = std::env::current_exe()
                    .ok()
                    .and_then(|p| std::fs::metadata(p).ok()?.modified().ok())
                    .map(|t| {
                        chrono::DateTime::<chrono::Local>::from(t)
                            .format("%d.%m.%Y  %H:%M")
                            .to_string()
                    })
                    .unwrap_or_default();
                setting(
                    ui,
                    tr("Last updated", "Дата последнего обновления"),
                    |ui| ui.weak(date),
                );
            });
            ui.add_space(10.);
            row(ui, 38., |ui| {
                setting(
                    ui,
                    tr("Check for updates", "Проверить обновления"),
                    |ui| {
                        actions.updates = ui.button(tr("Check", "Проверить")).clicked();
                    },
                );
            });
            section(ui, tr("Update channel", "Канал обновлений"));
            option(
                ui,
                tr("Beta updates", "Бета-обновления"),
                tr(
                    "Check the Studio beta channel. Test before live use.",
                    "Проверять бета-канал Studio. Такие сборки могут содержать новые функции и улучшения. Перед использованием в живом вещании протестируйте обновление на копии рабочего пространства.",
                ),
                &mut draft.options.beta_updates,
            );
            option(
                ui,
                tr(
                    "Notify about available updates",
                    "Уведомлять о доступности обновлений",
                ),
                "",
                &mut draft.options.notify_updates,
            );
            section(ui, tr("Available updates", "Доступные обновления"));
            row(ui, 35., |ui| {
                setting(
                    ui,
                    tr("Update server", "Сервер обновлений"),
                    |ui| ui.label("studio.ekkya.ru"),
                );
            });
        }
    }
    actions
}

impl App {
    pub(crate) fn open_settings_page(&mut self, page: SettingsPage) {
        if let Some(draft) = self.ui_state.settings.general.as_mut() {
            draft.detail = None;
        }
        self.ui_state.settings.local = false;
        self.ui_state.settings.page = page;
        self.open_preferences_window();
    }

    pub(crate) fn open_local_preferences(&mut self) {
        self.open_settings_page(SettingsPage::General);
        self.ui_state.settings.local = true;
    }
    pub(crate) fn inspect_display_tab(&mut self, view: &str) {
        use screen::ScreenTab;
        let mut draft = ScreensDraft::new(&self.workspace);
        draft.tab = match view {
            "color" => ScreenTab::Color,
            "corners" => ScreenTab::Corners,
            "alpha" => ScreenTab::Alpha,
            _ => ScreenTab::Hardware,
        };
        if let Some(output) = draft.outputs.first_mut() {
            if view == "corners" {
                output.calibration.pin = true;
                output.calibration.offsets = [[90, 0], [90, 90], [0, 0], [90, 0]];
            }
            if view == "alpha" {
                output.calibration.alpha = AlphaMode::Premultiplied;
            }
        }
        self.ui_state.settings.screens = Some(draft);
        self.show_screens = true;
    }
    pub(crate) fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            self.ui_state.settings.midi = false;
            if self.ui_state.settings.manager {
                let mut draft = GeneralDraft::new(&self.workspace, &self.ui_state);
                self.workspace_manager(ctx, &mut draft, self.workspace.language == "ru");
            }
            self.ui_state.settings.general = None;
            self.ui_state.settings.settings_dirty = false;
            self.ui_state.settings.local = false;
            self.ui_state.settings.search.clear();
            self.ui_state.settings.back.clear();
            self.ui_state.settings.forward.clear();
            self.ui_state.settings.probed = false;
            self.ui_state.settings.discovery = None;
            self.ui_state.settings.bounds = None;
            return;
        }
        if self.use_tool_viewports(ctx) {
            let height = (ctx.content_rect().height() - 52.).clamp(540., 976.);
            if !self.tool_window(
                ctx,
                "settings",
                self.tr("Settings", "Настройки"),
                [726., height],
                Self::settings_dialog,
            ) {
                self.show_settings = false;
            }
            self.midi_map(ctx);
            return;
        }
        let desktop = self.ui_state.desktop_layout;
        let native = ctx.viewport_id() != egui::ViewportId::ROOT;
        let mut draft = self
            .ui_state
            .settings
            .general
            .take()
            .unwrap_or_else(|| GeneralDraft::new(&self.workspace, &self.ui_state));
        if !self.ui_state.settings.settings_dirty {
            draft.options = self.workspace.settings.clone();
            draft.name = self.workspace.name.clone();
            draft.language = self.workspace.language.clone();
            if !self.ui_state.settings.local {
                draft.library_width = self.ui_state.library_width;
                draft.right_width = self.ui_state.right_width;
                draft.media_height = self.ui_state.media_height;
                draft.thumbnail_width = self.ui_state.thumbnail_width;
                draft.media_visible = self.ui_state.media_visible;
                draft.library_outline_open = self.ui_state.library_outline_open;
            }
        }
        draft.active_midi = (0..draft.options.midi.len())
            .filter(|&i| self.midi.active(i))
            .collect();
        if draft.slots.is_empty()
            && let Some(store) = &self.store
        {
            draft.slots = store.workspaces().unwrap_or_default();
        }
        let mut page = self.ui_state.settings.page;
        if matches!(
            page,
            SettingsPage::Audio | SettingsPage::Inputs | SettingsPage::Devices
        ) && !self.ui_state.settings.probed
        {
            self.ui_state.settings.probed = true;
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let context = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(controls::discover());
                context.request_repaint();
            });
            self.ui_state.settings.discovery = Some(rx);
        }
        if let Some(devices) = self
            .ui_state
            .settings
            .discovery
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            draft.devices = devices;
            self.ui_state.settings.discovery = None;
        }
        let mut search = self.ui_state.settings.search.clone();
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let mut open = true;
        let mut actions = SettingsActions::default();
        let connected = self.client.snapshot().connected;
        let bounds = ctx.content_rect().shrink(if native { 0. } else { 6. });
        let mut minimized = self.ui_state.settings.minimized;
        let old = page;
        let mut history = false;
        let width = if native { bounds.width() - 2. } else { 724. };
        let height = if native {
            bounds.height() - 2.
        } else if minimized {
            46.
        } else {
            (bounds.height() - 8.).clamp(470., 974.)
        };
        let mut local = self.ui_state.settings.local;
        let mut changed = false;
        self.ui_state.settings.configure_button = None;
        let previous_enabled =
            local || !self.ui_state.settings.back.is_empty() || draft.detail.is_some();
        let forward_enabled = !self.ui_state.settings.forward.is_empty();
        let mut show_help = self.ui_state.settings.show_help;
        let had_popup = egui::Popup::is_any_open(ctx);
        let had_child = self.ui_state.settings.manager
            || self.ui_state.settings.aircast
            || self.ui_state.settings.midi
            || self.ui_state.settings.cleanup
            || self.ui_state.settings.notes
            || show_help;
        let response=egui::Window::new(tr("Settings", "Настройки"))
            .id(egui::Id::new("application-settings"))
            .title_bar(false).collapsible(false).resizable(false)
            .default_pos(bounds.center()-Vec2::new(width,height)*0.5)
            .fixed_size([width,height]).constrain_to(bounds).movable(!native)
            .frame(egui::Frame::new().fill(Color32::from_gray(28)).corner_radius(8.).stroke(egui::Stroke::new(1.,Color32::from_gray(66))).shadow(egui::epaint::Shadow{offset:[0,9],blur:27,spread:2,color:Color32::from_black_alpha(125)}))
            .show(ctx, |ui| {
                use egui::{Align,Align2,Sense,vec2,Rect as Area};
                let (outer,_)=ui.allocate_exact_size(vec2(width,height),Sense::hover());
                let sidebar=Area::from_min_size(outer.min,vec2(200.,height));
                if !minimized{
                    let mut pane=ui.new_child(egui::UiBuilder::new().max_rect(sidebar));
                    pane.set_clip_rect(sidebar.intersect(ui.clip_rect()));
                    if controls::sidebar(&mut pane,&mut page,&mut search,ru,self.studio_account.sidebar(ru)) {local=false;draft.detail=None;draft.selected_device=None;}
                }else{
                    ui.painter().text(outer.left_top()+vec2(16.,23.),Align2::LEFT_CENTER,"Ekkya Studio",brand::font(14.,true),Color32::WHITE);
                }
                let header=Area::from_min_size(sidebar.right_top(),vec2(width-200.,48.));
                let at=|x,y|header.left_top()+vec2(x,y);
                let width=header.width();
                for (idx,enabled,icon,tip) in [
                    (0,previous_enabled,Icon::ChevronRight,tr("Back","Назад")),
                    (1,forward_enabled,Icon::ChevronRight,tr("Forward","Вперёд")),
                    (2,true,Icon::Clear,tr("Close","Закрыть")),
                    (3,true,Icon::Table,tr("Minimize or restore","Свернуть или развернуть"))]{
                    let center=match idx{0=>at(34.,27.),1=>at(54.,27.),2=>at(width-25.,18.),_=>at(width-82.,18.)};
                    let r=Area::from_center_size(center,Vec2::splat(if idx<2{19.}else{27.}));
                    let button=ui.interact(r,ui.id().with(("preferences-control",idx)),if enabled{Sense::click()}else{Sense::hover()}).on_hover_text(tip);
                    let color=Color32::from_gray(if enabled{if button.hovered(){255}else{194}}else{87});
                    if button.hovered()&&enabled{ui.painter().rect_filled(r,3.,Color32::from_white_alpha(16));}
                    if idx==0{
                        ui.painter().line(vec![center+vec2(3.,-6.),center-vec2(3.,0.),center+vec2(3.,6.)],egui::Stroke::new(1.4,color));
                    }else if idx==3{
                        ui.painter().hline(center.x-5.0..=center.x+5.0,center.y,egui::Stroke::new(1.,color));
                    }else{icon.paint(ui,center,15.,color);}
                    if button.clicked(){
                        match idx{
                            0 if local=>local=false,
                            0 if draft.detail.is_some()=>{draft.detail=None;draft.selected_device=None;},
                            0=>if let Some(previous)=self.ui_state.settings.back.pop(){self.ui_state.settings.forward.push(page);page=previous;history=true;},
                            1=>if let Some(next)=self.ui_state.settings.forward.pop(){self.ui_state.settings.back.push(page);page=next;history=true;},
                            2=>open=false,
                            _ if native=>ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                            _=>minimized= !minimized,
                        }
                    }
                }
                if old!=page {
                    local=false;
                    draft.detail=None;
                    draft.selected_device=None;
                    if !history{self.ui_state.settings.back.push(old);self.ui_state.settings.forward.clear();}
                }
                draft.page=page;
                let title=if local {tr("Local preferences","Локальные настройки")} else {draft.detail.as_deref().unwrap_or(page.label(ru))};
                ui.painter().text(at(68.,28.),Align2::LEFT_CENTER,title,brand::font(17.,true),Color32::from_gray(233));
                if height<100.{return;}
                let footer_height=if !desktop||local||matches!(page,SettingsPage::Screens|SettingsPage::Audio|SettingsPage::Network|SettingsPage::Inputs|SettingsPage::Devices|SettingsPage::Groups)||draft.detail.is_some(){53.}else{18.};
                let body=Area::from_min_max(at(30.,61.),outer.max-vec2(30.,footer_height));
                let mut pane=ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(Align::Min)));
                pane.set_clip_rect(body.intersect(ui.clip_rect()));
                egui::ScrollArea::vertical().id_salt(("settings-page",page as u8,draft.detail.clone()))
                    .max_height(body.height()).auto_shrink([false,false]).show(&mut pane,|ui|{
                        ui.set_max_width(body.width());
                        if local {
                            actions=local_preferences(ui,&mut draft,&self.workspace,&self.data_dir,ru);
                        }else if let Some(detail)=draft.detail.clone(){
                            if page==SettingsPage::Inputs{controls::ndi_settings(ui,&mut draft.options,ru);}
                            else if page==SettingsPage::Network && detail==tr("Local API","Локальный API"){
                                ui.heading(tr("Local show process", "Локальный процесс показа"));
                                ui.label(tr("Only available on this computer. These addresses describe the current show.","Доступ только с этого компьютера. Эти адреса показывают состояние текущего показа."));
                                for (path,caption) in [
                                    ("/health",tr("Runtime and version","Процесс и версия")),
                                    ("/state",tr("Slide, timers and active media","Слайд, таймеры и активные медиа")),
                                    ("/displays",tr("Screens and windows","Экраны и окна")),
                                    ("/media/transport",tr("Video playback","Воспроизведение видео")),
                                    ("/audio/transport",tr("Audio playback","Воспроизведение звука")),
                                    ("/capture",tr("Capture status","Состояние записи"))
                                ]{
                                    ui.add_space(12.);
                                    ui.label(caption);
                                    let url=format!("http://127.0.0.1:{}{path}",self.port);
                                    ui.horizontal(|ui|{ui.monospace(format!("GET {url}"));if ui.small_button(tr("Copy","Копировать")).clicked(){ui.ctx().copy_text(url);}});
                                }
                                ui.add_space(15.);
                                if ui.button(tr("Back","Назад")).clicked(){draft.detail=None;}
                            }
                            else if page==SettingsPage::Devices{controls::midi_editor(ui,&mut draft,ru);}
                            else if page==SettingsPage::General{controls::copyright_report(ui,ru);}
                            else if page==SettingsPage::Integrations{
                                actions.website=controls::provider_detail(ui,&detail,ru);
                            }
                            else{
                                ui.add_space(18.);
                                ui.heading(detail);
                                muted(ui,tr("No account or service is connected. Your local library remains available offline.","Этот сервис не подключён. Локальная библиотека доступна без интернета."));
                                ui.add_space(12.);
                                if ui.button(tr("Back","Назад")).clicked(){draft.detail=None;}
                            }
                        }else{
                            actions=settings_page(ui,page,&mut draft,&self.workspace,self.port,&self.data_dir,&mut self.studio_account,connected,ru);
                        }
                    });
                let footer=Area::from_min_max(at(22.,height-48.),outer.max-vec2(24.,10.));
                let mut bottom=ui.new_child(egui::UiBuilder::new().max_rect(footer).layout(egui::Layout::right_to_left(Align::Center)));
                bottom.set_clip_rect(footer.intersect(ui.clip_rect()));
                controls::set_widths(&mut bottom);
                if !local && draft.detail.is_none() && page==SettingsPage::Screens {
                    // Pinned to the window, outside of the scrollable settings body.
                    let rect=Area::from_min_size(outer.max-vec2(194.,42.),vec2(150.,22.));
                    self.ui_state.settings.configure_button=Some(rect);
                    let mut slot=ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    controls::set_widths(&mut slot);
                    slot.visuals_mut().widgets.inactive.weak_bg_fill=Color32::from_gray(109);
                    slot.visuals_mut().widgets.inactive.corner_radius=egui::CornerRadius::same(5);
                    let btn=slot.put(rect,egui::Button::new(egui::RichText::new(tr("Configure Screens…", "Настроить экраны…")).size(12.)));
                    actions.screens=btn.clicked();
                } else if page==SettingsPage::Network && !local && draft.detail.is_none() {
                    if bottom.add_sized([147.,22.],egui::Button::new(tr("API Documentation…","Документация по API…"))).clicked(){
                        draft.detail=Some(tr("Local API","Локальный API").into());
                    }
                } else if !desktop||local || draft.detail.is_some() || matches!(page,SettingsPage::Audio|SettingsPage::Inputs|SettingsPage::Devices|SettingsPage::Groups) {
                    if bottom.add_sized([22.,22.],egui::Button::new("?").corner_radius(11.)).on_hover_text(tr("Help","Справка")).clicked(){show_help=true;}
                    if page==SettingsPage::Devices && draft.detail.is_none() && !local {
                        actions.midi=bottom.add_sized([86.,22.],egui::Button::new(tr("MIDI Map","MIDI-карта"))).clicked();
                    }
                    if page==SettingsPage::Groups && draft.detail.is_none() && !local {
                        actions.group_keys=bottom.add_sized([178.,22.],egui::Button::new(tr("Set Key Mappings…","Задать назначение клавиш…"))).clicked();
                    }
                }
                changed=draft.name!=self.workspace.name||draft.language!=self.workspace.language||draft.options!=self.workspace.settings||
                    draft.library_width!=self.ui_state.library_width||draft.right_width!=self.ui_state.right_width||draft.media_height!=self.ui_state.media_height||
                    draft.media_visible!=self.ui_state.media_visible||draft.thumbnail_width!=self.ui_state.thumbnail_width||
                    draft.autosave_seconds!=self.ui_state.autosave_seconds||draft.library_outline_open!=self.ui_state.library_outline_open||
                    draft.go_to_end_seconds!=self.ui_state.go_to_end_seconds||draft.clear_audio!=self.ui_state.clear_group_audio||
                    draft.clear_group_layers!=self.ui_state.clear_group_layers;
                if !desktop && (changed||cfg!(test)){
                    let buttons=dialog_buttons(&mut bottom,ru,true);
                    actions.cancel=buttons.cancel.clicked();
                    actions.apply=buttons.apply.clicked();
                }
                if let Some(error)=&self.ui_state.settings.error{
                    bottom.add(egui::Label::new(RichText::new(error).color(Color32::LIGHT_RED)).truncate()).on_hover_text(error);
                }
            });
        if let Some(window) = response {
            self.ui_state.settings.bounds = Some(window.response.rect);
        }
        self.ui_state.settings.show_help = show_help;
        self.ui_state.settings.minimized = minimized;
        self.ui_state.settings.local = local;
        self.ui_state.settings.settings_dirty = changed;
        if desktop
            && changed
            && (!open
                || page != old
                || actions.manager
                || actions.group_keys
                || actions.screens
                || !ctx.egui_wants_keyboard_input() && !ctx.input(|i| i.pointer.any_down()))
        {
            match self.apply_general_settings(&draft, ru) {
                Ok(()) => {
                    self.ui_state.settings.settings_dirty = false;
                    self.ui_state.settings.error = None;
                }
                Err(error) => {
                    open = true;
                    self.ui_state.settings.error = Some(error);
                    actions.screens = false;
                    actions.manager = false;
                }
            }
        }
        if let Some(url) = actions.website {
            self.open_studio_link(url);
        }
        if actions.group_keys {
            self.open_group_keyboard_mapping_editor(ctx);
        }
        if actions.manager {
            self.ui_state.settings.manager = true;
        }
        if let Some(id) = actions.switch_to
            && !self.ui_state.settings.settings_dirty
            && self.stage_editor_can_leave(ctx)
        {
            match self.switch_workspace(&id) {
                Ok(()) => {
                    draft = GeneralDraft::new(&self.workspace, &self.ui_state);
                    self.ui_state.reset_panels = true;
                }
                Err(error) => self.ui_state.settings.error = Some(error),
            }
        }
        if actions.updates {
            self.open_update_window();
        }
        if actions.notes {
            self.ui_state.settings.notes = true;
        }
        if actions.cleanup {
            self.ui_state.settings.cleanup = true;
        }
        if actions.aircast {
            self.ui_state.settings.aircast = true;
        }
        if let Some(i) = actions.midi_toggle
            && let Some(d) = draft.options.midi.get(i)
        {
            if d.source.is_none() && d.target.is_none() {
                draft.detail = Some(tr("Device Settings", "Настройки устройства").into());
                draft.selected_device = Some(i);
            } else if let Err(error) = self.midi.toggle(ctx, i, d) {
                self.ui_state.settings.error = Some(error);
            } else {
                self.ui_state.settings.error = None;
            }
        }
        if actions.midi {
            self.ui_state.settings.midi = true;
            self.ui_state.activate_tool = Some("midi-map");
        }
        if !native && self.ui_state.settings.midi {
            self.midi_map(ctx);
        }
        if actions.video_inputs {
            self.ui_state.settings.page = SettingsPage::Inputs;
            page = SettingsPage::Inputs;
        }
        if actions.legacy {
            self.import_workspace();
        }
        let managing = self.ui_state.settings.manager;
        self.settings_auxiliary(ctx, &mut draft, ru);
        if managing && !self.ui_state.settings.manager {
            draft.slots.clear();
        }
        self.ui_state.settings.page = page;
        self.ui_state.settings.search = search;
        if !open
            || actions.cancel
            || (!self.show_screens
                && !had_popup
                && !had_child
                && !self.ui_state.escape_from_field
                && !egui::Popup::is_any_open(ctx)
                && !self.operator_menu_dialog_open(ctx)
                && !self.ui_state.settings.manager
                && !self.ui_state.settings.aircast
                && !self.ui_state.settings.midi
                && !self.ui_state.settings.cleanup
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
        {
            self.show_settings = false;
            self.ui_state.settings.minimized = false;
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
            self.open_screen_configuration();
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
            self.retry_show();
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
        candidate.settings = draft.options.clone();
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
        if candidate.name != self.workspace.name
            || candidate.language != self.workspace.language
            || candidate.settings != self.workspace.settings
        {
            self.checkpoint();
        }
        self.workspace = candidate;
        self.dirty = false;
        self.last_save = Instant::now();
        let reset = draft.library_width != self.ui_state.library_width
            || draft.right_width != self.ui_state.right_width
            || draft.media_height != self.ui_state.media_height
            || draft.library_outline_open != self.ui_state.library_outline_open
            || draft.media_visible != self.ui_state.media_visible;
        draft.apply_layout(&mut self.ui_state);
        self.ui_state.reset_panels |= reset;
        self.save_ui_preferences();
        self.client.workspace(&self.workspace);
        self.status = self.tr("Settings applied", "Настройки применены").into();
        Ok(())
    }

    pub(super) fn stage_add_menu(&mut self, ui: &mut egui::Ui, displays: &DisplayStatus) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        crate::ui::toolbar::menu::desktop_menu_style(ui);
        let mut draft = self
            .ui_state
            .settings
            .screens
            .clone()
            .unwrap_or_else(|| ScreensDraft::new(&self.workspace));
        let mut picked = false;
        let mut configure = false;
        ui.set_width(253.);
        ui.menu_button(
            tr("Add stage screen", "Добавить экран сцены"),
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height(434.)
                    .show(ui, |ui| {
                        picked = screen::add_stage(ui, displays, ru, &mut draft);
                        ui.separator();
                        if ui
                            .button(tr("Configure Screens…", "Настроить экраны…"))
                            .clicked()
                        {
                            configure = true;
                            ui.close();
                        }
                    });
            },
        );
        if ui
            .button(tr(
                "Configure Screens…          Ctrl+Alt+1",
                "Настроить экраны…          Ctrl+Alt+1",
            ))
            .clicked()
        {
            configure = true;
            ui.close();
        }
        if picked {
            if let Some(id) = draft.selected.as_ref()
                && let Some(layout) = self.workspace.stage_layouts.first()
            {
                draft.assignments.insert(id.clone(), layout.id.clone());
            }
            if !self.show_screens
                && let Err(error) = self.apply_screen_draft(&draft, ru)
            {
                draft.error = Some(error);
                self.show_screens = true;
            }
            self.ui_state.settings.screens = Some(draft);
            egui::Popup::close_all(ui.ctx());
        } else if draft.custom.is_some() {
            self.ui_state.settings.screens = Some(draft);
            self.open_screen_configuration();
            egui::Popup::close_all(ui.ctx());
        } else if configure {
            self.open_screen_configuration();
            egui::Popup::close_all(ui.ctx());
        }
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
            self.ui_state.settings.failed_screens = None;
            return;
        }
        if self.use_tool_viewports(ctx) {
            let height = (ctx.content_rect().height() - 8.).clamp(525., 683.);
            if !self.tool_window(
                ctx,
                "screens",
                self.tr("Screen Configuration", "Конфигурация экрана"),
                [842., height],
                Self::screens_dialog,
            ) {
                self.show_screens = false;
            }
            return;
        }
        let native = ctx.viewport_id() != egui::ViewportId::ROOT;
        let mut draft = self.ui_state.settings.screens.take().unwrap_or_else(|| {
            let mut d = ScreensDraft::new(&self.workspace);
            if let Some((id, tab, slot, seam)) = &self.ui_state.settings.screen_focus
                && let Some(o) = d.outputs.iter().find(|o| o.id == *id)
            {
                d.selected = Some(id.clone());
                d.tab = tab.clone();
                d.choice.slot = (*slot).min(o.device_count() - 1);
                d.choice.seam = seam.filter(|i| *i < o.routing.edges.len());
            }
            d
        });
        let desktop = self.ui_state.desktop_layout;
        let ru = self.workspace.language == "ru";
        let tr = |en, rus| if ru { rus } else { en };
        let connected = self.client.snapshot().connected;
        let busy = self.ui_state.settings.pending.is_some();
        let mut open = true;
        let mut cancel = false;
        let mut apply = false;
        let bounds = ctx.content_rect().shrink(if native { 0. } else { 4. });
        let height = if native {
            bounds.height() - 2.
        } else {
            (bounds.height() - 4.).clamp(445., 681.)
        };
        let width = if native { bounds.width() - 2. } else { 840. };
        let had_popup = egui::Popup::is_any_open(ctx)
            || draft.choice.rename.is_some()
            || draft.custom.is_some();
        let was_identified = draft.identify;
        if desktop && draft.outputs == self.workspace.outputs {
            let state = &self.client.snapshot().state;
            if state
                .outputs
                .iter()
                .map(|o| &o.id)
                .eq(draft.outputs.iter().map(|o| &o.id))
            {
                self.reconcile_output_switches(state);
                draft.outputs.clone_from(&self.workspace.outputs);
            }
        }
        let live = self.client.snapshot();
        egui::Window::new(tr("Screen Configuration", "Конфигурация экрана"))
            .id(egui::Id::new("configure-screens"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_pos(bounds.center() - Vec2::new(width, height) * 0.5)
            .fixed_size([width, height])
            .movable(!native)
            .constrain_to(bounds)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_gray(46))
                    .corner_radius(7.)
                    .stroke(egui::Stroke::new(1., Color32::from_gray(68)))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 25,
                        spread: 1,
                        color: Color32::from_black_alpha(145),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.;
                let (header, _) =
                    ui.allocate_exact_size(Vec2::new(width, 31.), egui::Sense::hover());
                ui.painter().rect_filled(header, 0., Color32::from_gray(66));
                ui.painter().text(
                    header.center(),
                    egui::Align2::CENTER_CENTER,
                    tr("Screen Configuration", "Конфигурация экрана"),
                    egui::FontId::proportional(13.),
                    Color32::from_gray(230),
                );
                let close = ui.interact(
                    egui::Rect::from_center_size(
                        header.right_center() - Vec2::new(22., 0.),
                        Vec2::splat(24.),
                    ),
                    ui.id().with("screens-close"),
                    egui::Sense::click(),
                );
                Icon::Clear.paint(ui, close.rect.center(), 15., MUTED);
                if close.clicked() {
                    open = false;
                }
                screens_body(
                    ui,
                    &mut draft,
                    &self.workspace.stage_layouts,
                    &live.displays,
                    ru,
                    height - if desktop { 31. } else { 74. },
                );
                if desktop {
                    if let Some(error) = draft.error.as_ref().or(self
                        .ui_state
                        .settings
                        .error
                        .as_ref())
                    {
                        let area = egui::Rect::from_min_size(
                            header.left_top() + Vec2::new(254., height - 34.),
                            Vec2::new(529., 26.),
                        );
                        ui.put(
                            area,
                            egui::Label::new(
                                RichText::new(error).size(12.).color(Color32::LIGHT_RED),
                            )
                            .truncate(),
                        )
                        .on_hover_text(error);
                    }
                    return;
                }
                ui.add_space(4.);
                let error = draft
                    .error
                    .as_deref()
                    .or(self.ui_state.settings.error.as_deref())
                    .unwrap_or_else(|| {
                        if !connected {
                            tr("Show disconnected", "Нет связи с показом")
                        } else if busy {
                            tr("Waiting for the show…", "Применение…")
                        } else {
                            ""
                        }
                    });
                ui.horizontal(|ui| {
                    ui.add_space(7.);
                    ui.add_sized(
                        [ui.available_width() - 242., 24.],
                        egui::Label::new(
                            RichText::new(error).color(Color32::from_rgb(244, 175, 114)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(error);
                    let buttons = dialog_buttons(ui, ru, connected && !busy);
                    cancel = buttons.cancel.clicked();
                    apply = buttons.apply.clicked();
                });
            });
        if draft.patterns {
            self.open_test_patterns();
            draft.patterns = false;
        }
        screen::custom_dialog(ctx, &mut draft, ru);
        let closing = !open
            || cancel
            || (draft.custom.is_none()
                && !had_popup
                && !egui::Popup::is_any_open(ctx)
                && !self.ui_state.test_patterns_open
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
        if closing {
            draft.identify = false;
        }
        if was_identified != draft.identify && connected {
            let mut test = live.state.test;
            test.identify = draft.identify;
            self.client.command(Command::ScreenTest { test });
        }
        self.ui_state.settings.screen_focus = draft
            .selected
            .clone()
            .map(|id| (id, draft.tab.clone(), draft.choice.slot, draft.choice.seam));
        if desktop
            && draft.custom.is_none()
            && (closing || !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input())
        {
            apply = draft.outputs != self.workspace.outputs
                || draft.assignments != self.workspace.stage_assignments;
            if apply
                && draft.error.is_some()
                && self.ui_state.settings.failed_screens.as_ref() == Some(&draft.outputs)
            {
                apply = false;
            }
        }
        if closing && !apply {
            self.show_screens = false;
            return;
        }
        if apply {
            match self.apply_screen_draft(&draft, ru) {
                Ok(()) => {
                    draft.error = None;
                    self.ui_state.settings.failed_screens = None;
                    self.ui_state.settings.error = None;
                }
                Err(error) => {
                    self.ui_state.settings.failed_screens = Some(draft.outputs.clone());
                    draft.error = Some(error);
                }
            }
        }
        if closing && draft.error.is_none() {
            self.show_screens = false;
            return;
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
        let displays = self.client.snapshot().displays;
        let mut assigned = std::collections::HashSet::new();
        for output in candidate
            .outputs
            .iter()
            .flat_map(OutputConfig::projected_devices)
        {
            if let OutputTarget::System {
                monitor: Some(id), ..
            } = &output.target
            {
                if !displays.monitors.iter().any(|d| &d.id == id) {
                    return Err(self.tr("Selected monitor is disconnected. Choose another or disable this output.","Монитор отключён. Выберите другой дисплей или выключите этот экран.").into());
                }
                if !assigned.insert(id.clone()) {
                    return Err(self
                        .tr(
                            "Two fullscreen outputs use the same monitor.",
                            "Два полноэкранных выхода назначены одному монитору.",
                        )
                        .into());
                }
            }
        }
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
            && pending
                .outputs
                .iter()
                .flat_map(OutputConfig::projected_devices)
                .filter(|o| matches!(o.target, OutputTarget::System { .. }))
                .all(|o| {
                    snapshot.displays.windows.get(&o.id).is_some_and(|w| {
                        w.frames > 0
                            && w.error.is_none()
                            && match &o.target {
                                OutputTarget::System {
                                    monitor: Some(m), ..
                                } => w.monitor.as_ref() == Some(m),
                                _ => true,
                            }
                    })
                })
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
    fn narrow_preview_does_not_block_independent_preference_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, tmp.path().into(), 0, true, None, false, false);
        app.ui_state.right_width = 280.;
        let mut draft = GeneralDraft::new(&app.workspace, &app.ui_state);
        draft.options.stats = true;
        app.apply_general_settings(&draft, true).unwrap();
        assert!(app.workspace.settings.stats);
        app.load_ui_preferences();
        assert_eq!(app.ui_state.right_width, 280.);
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
                                    std::path::Path::new("/home/user/Ekkya Studio"),
                                    &mut Default::default(),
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
                    screens_body(ui, &mut screens, &[], &DisplayStatus::default(), ru, 420.);
                    assert!(ui.min_rect().width() <= 800.1);
                },
            );
            output.textures_delta.clear();
        }
    }
}
