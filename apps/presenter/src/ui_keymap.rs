//! Versioned local keyboard mappings. Damaged/future files are preserved until explicit replacement.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const STATE: &str = "application-keyboard-mappings";
const FORMAT_VERSION: u32 = 1;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Binding {
    key: String,
    #[serde(default)]
    command: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    alt: bool,
    #[serde(default)]
    control: bool,
}
impl Binding {
    fn new(key: egui::Key, modifiers: egui::Modifiers) -> Self {
        Self {
            key: key.name().into(),
            command: modifiers.command || (!cfg!(target_os = "macos") && modifiers.ctrl),
            shift: modifiers.shift,
            alt: modifiers.alt,
            control: cfg!(target_os = "macos") && modifiers.ctrl,
        }
    }
    fn label(&self) -> String {
        let mut parts = vec![];
        if self.command {
            parts.push(
                if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl"
                }
                .to_owned(),
            );
        }
        if self.control {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push(
                if cfg!(target_os = "macos") {
                    "⌥"
                } else {
                    "Alt"
                }
                .to_owned(),
            );
        }
        if self.shift {
            parts.push("Shift".into());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default)]
    bindings: BTreeMap<String, Option<Binding>>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            bindings: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}
#[derive(Clone)]
struct State {
    path: PathBuf,
    committed: Document,
    draft: Document,
    open: bool,
    query: String,
    capture: Option<Action>,
    error: Option<String>,
    protected_original: Option<Vec<u8>>,
    load_error: Option<String>,
    saved_notice: bool,
}
fn consume_binding(ctx: &egui::Context, binding: &Binding) -> bool {
    ctx.input_mut(|input| {
        let mut consumed = false;
        input.events.retain(|event| {
            let matches = matches!(event, egui::Event::Key { key, modifiers, pressed: true, .. } if Binding::new(*key, *modifiers) == *binding);
            consumed |= matches;
            !matches
        });
        consumed
    })
}
fn action_id(action: Action) -> String {
    format!("{action:?}")
}
fn default_binding(action: Action) -> Option<Binding> {
    use egui::{Key as K, Modifiers as M};
    let (key, modifiers) = match action {
        Action::Save => (K::S, M::COMMAND),
        Action::ImportFile => (K::O, M::COMMAND),
        Action::Undo => (K::Z, M::COMMAND),
        Action::Redo => (K::Z, M::COMMAND | M::SHIFT),
        Action::NewPresentation => (K::N, M::COMMAND),
        Action::NewSlide => (K::N, M::COMMAND | M::SHIFT),
        Action::NewPlaylist => (K::N, M::COMMAND | M::ALT),
        Action::Duplicate => (K::D, M::COMMAND),
        Action::Copy => (K::C, M::COMMAND),
        Action::Cut => (K::X, M::COMMAND),
        Action::Paste => (K::V, M::COMMAND),
        Action::Find => (K::F, M::COMMAND),
        Action::SelectAll => (K::A, M::COMMAND),
        Action::Show => (K::Num1, M::COMMAND),
        Action::Edit => (K::Num2, M::COMMAND),
        Action::Reflow => (K::Num3, M::COMMAND),
        Action::Settings => (K::Comma, M::COMMAND),
        Action::Quit => (K::Q, M::COMMAND),
        Action::Shortcuts => (K::F1, M::NONE),
        Action::Delete => (K::Delete, M::NONE),
        Action::Next => (K::ArrowRight, M::NONE),
        Action::Previous => (K::ArrowLeft, M::NONE),
        Action::Clear(Layer::Slide) => (K::Escape, M::NONE),
        _ => return None,
    };
    Some(Binding::new(key, modifiers))
}
fn actions() -> Vec<(String, Action)> {
    let mut seen = BTreeSet::new();
    command_matches("", false)
        .into_iter()
        .filter_map(|(path, entry)| {
            let Content::Action(action) = entry.content else {
                return None;
            };
            seen.insert(action_id(action)).then_some((path, action))
        })
        .collect()
}
fn effective(document: &Document, action: Action) -> Option<Binding> {
    document
        .bindings
        .get(&action_id(action))
        .cloned()
        .unwrap_or_else(|| default_binding(action))
}
fn reserved(binding: &Binding) -> bool {
    let key = egui::Key::from_name(&binding.key);
    key == Some(egui::Key::F10)
        || binding.command
            && binding.shift
            && !binding.alt
            && !binding.control
            && key == Some(egui::Key::P)
        || binding.alt
            && !binding.command
            && !binding.shift
            && !binding.control
            && matches!(
                key,
                Some(
                    egui::Key::F
                        | egui::Key::E
                        | egui::Key::P
                        | egui::Key::S
                        | egui::Key::V
                        | egui::Key::W
                        | egui::Key::H
                )
            )
}
fn validate(document: &Document) -> Result<(), String> {
    if document.version != FORMAT_VERSION {
        return Err("Unsupported keyboard mapping version".into());
    }
    if document.bindings.len() > 512 {
        return Err("Too many keyboard mappings".into());
    }
    let mut assignments = BTreeMap::new();
    for (id, binding) in &document.bindings {
        if id.len() > 128 {
            return Err("Keyboard command identifier exceeds limit".into());
        }
        if let Some(binding) = binding {
            if egui::Key::from_name(&binding.key).is_none() {
                return Err(format!("Unknown key: {}", binding.key));
            }
            if reserved(binding) {
                return Err(format!("Reserved menu shortcut: {}", binding.label()));
            }
        }
    }
    for (_, action) in actions() {
        if let Some(binding) = effective(document, action)
            && let Some(other) = assignments.insert(binding.label(), action_id(action))
        {
            return Err(format!(
                "{}: {other} / {}",
                binding.label(),
                action_id(action)
            ));
        }
    }
    Ok(())
}
impl State {
    fn load(path: PathBuf) -> Self {
        let mut state = Self {
            path,
            committed: Document::default(),
            draft: Document::default(),
            open: false,
            query: String::new(),
            capture: None,
            error: None,
            protected_original: None,
            load_error: None,
            saved_notice: false,
        };
        if std::fs::metadata(&state.path).is_ok_and(|metadata| metadata.len() > 1024 * 1024) {
            state.load_error =
                Some("Keyboard mapping file exceeds 1 MiB; the original was preserved".into());
            return state;
        }
        match std::fs::read(&state.path) {
            Ok(bytes) => {
                let parsed = if bytes.len() > 1024 * 1024 {
                    Err("Keyboard mapping file exceeds 1 MiB".into())
                } else {
                    serde_json::from_slice::<Document>(&bytes)
                        .map_err(|error| error.to_string())
                        .and_then(|document| {
                            validate(&document)?;
                            Ok(document)
                        })
                };
                match parsed {
                    Ok(document) => {
                        state.committed = document.clone();
                        state.draft = document;
                    }
                    Err(error) => {
                        state.load_error = Some(error);
                        state.protected_original = Some(bytes);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => state.load_error = Some(error.to_string()),
        }
        state
    }
    fn save(&mut self) -> Result<(), String> {
        validate(&self.draft)?;
        if let Some(original) = &self.protected_original {
            let backup = self
                .path
                .with_file_name(format!("operator-keymap.preserved-{}.json", new_id()));
            presenter_store::atomic_write(&backup, original).map_err(|error| error.to_string())?;
        } else if self.load_error.is_some() && self.path.exists() {
            return Err(
                "The original keyboard mapping file could not be read; it was not replaced".into(),
            );
        }
        let bytes = serde_json::to_vec_pretty(&self.draft).map_err(|error| error.to_string())?;
        presenter_store::atomic_write(&self.path, &bytes).map_err(|error| error.to_string())?;
        self.committed = self.draft.clone();
        self.protected_original = None;
        self.load_error = None;
        self.saved_notice = true;
        Ok(())
    }
}
impl App {
    fn keymap_state(&self, ctx: &egui::Context) -> State {
        let path = self.data_dir.join("operator-keymap.json");
        if let Some(state) = ctx.data(|data| data.get_temp::<State>(egui::Id::new(STATE)))
            && state.path == path
        {
            return state;
        }
        let state = State::load(path);
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state.clone());
        });
        state
    }
    pub(crate) fn open_keyboard_mapping_editor(&mut self, ctx: &egui::Context) {
        let mut state = self.keymap_state(ctx);
        state.open = true;
        state.draft = state.committed.clone();
        state.capture = None;
        state.error = None;
        state.saved_notice = false;
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state);
        });
    }
    pub(crate) fn operator_menu_dialog_open(&self, ctx: &egui::Context) -> bool {
        self.keymap_state(ctx).open
            || ctx.data(|data| {
                data.get_temp::<bool>(egui::Id::new("clear-group-menu-settings"))
                    .unwrap_or(false)
                    || data
                        .get_temp::<bool>(egui::Id::new("application-preview-selector"))
                        .unwrap_or(false)
            })
    }
    pub(super) fn capture_keymap_shortcut(&mut self, ctx: &egui::Context) -> bool {
        let mut state = self.keymap_state(ctx);
        let Some(action) = state.capture else {
            return false;
        };
        let key = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, modifiers)) = key {
            ctx.input_mut(|input| {
                input.consume_key(modifiers, key);
            });
            if key == egui::Key::Escape && modifiers == egui::Modifiers::NONE {
                state.capture = None;
                state.error = None;
            } else {
                let binding = Binding::new(key, modifiers);
                let mut candidate = state.draft.clone();
                candidate.bindings.insert(action_id(action), Some(binding));
                match validate(&candidate) {
                    Ok(()) => {
                        state.draft = candidate;
                        state.capture = None;
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error),
                }
            }
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::new(STATE), state);
            });
        }
        true
    }
    pub(super) fn handle_mapped_shortcuts(&mut self, ctx: &egui::Context) {
        let state = self.keymap_state(ctx);
        if state.open || self.ui_state.application_menu_open || egui::Popup::is_any_open(ctx) {
            return;
        }
        let wants_text = ctx.egui_wants_keyboard_input();
        let dialog = self.operator_dialog_open() || self.operator_menu_dialog_open(ctx);
        for (_, action) in actions() {
            let global = matches!(
                action,
                Action::Save
                    | Action::ImportFile
                    | Action::Settings
                    | Action::Quit
                    | Action::Shortcuts
            );
            let binding = effective(&state.committed, action);
            let modified_global = global
                && binding.as_ref().is_some_and(|binding| {
                    binding.command
                        || binding.control
                        || binding.alt
                        || binding.key.starts_with('F') && binding.key[1..].parse::<u32>().is_ok()
                });
            if !modified_global && (wants_text || dialog) {
                continue;
            }
            if matches!(
                action,
                Action::Next | Action::Previous | Action::Clear(Layer::Slide)
            ) && self.mode != Mode::Show
            {
                continue;
            }
            let Some(binding) = binding else {
                continue;
            };
            if consume_binding(ctx, &binding) && self.menu_action_enabled(ctx, action) {
                self.execute_menu_action(ctx, action);
                return;
            }
        }
        // Keep the standard second Next key while that command retains its default binding.
        if !wants_text
            && !dialog
            && self.mode == Mode::Show
            && effective(&state.committed, Action::Next)
                == Some(Binding::new(egui::Key::ArrowRight, egui::Modifiers::NONE))
            && !actions().into_iter().any(|(_, action)| {
                effective(&state.committed, action)
                    == Some(Binding::new(egui::Key::Space, egui::Modifiers::NONE))
            })
            && consume_binding(ctx, &Binding::new(egui::Key::Space, egui::Modifiers::NONE))
        {
            self.execute_menu_action(ctx, Action::Next);
        }
    }
    pub(super) fn menu_shortcut_label(
        &self,
        ctx: &egui::Context,
        action: Action,
        fallback: &str,
    ) -> String {
        let state = self.keymap_state(ctx);
        if let Some(binding) = effective(&state.committed, action) {
            binding.label()
        } else if state.committed.bindings.contains_key(&action_id(action)) {
            String::new()
        } else {
            platform_shortcut(fallback)
        }
    }
    pub(crate) fn keyboard_shortcuts_reference(&mut self, ui: &mut egui::Ui) {
        let state = self.keymap_state(ui.ctx());
        let russian = self.workspace.language == "ru";
        let localized = command_matches("", russian)
            .into_iter()
            .filter_map(|(path, item)| {
                if let Content::Action(action) = item.content {
                    Some((action_id(action), path))
                } else {
                    None
                }
            })
            .collect::<BTreeMap<_, _>>();
        egui::ScrollArea::vertical()
            .id_salt("effective-keyboard-shortcuts")
            .max_height(380.)
            .show(ui, |ui| {
                egui::Grid::new("effective-keyboard-shortcut-grid")
                    .spacing([18., 8.])
                    .max_col_width(310.)
                    .show(ui, |ui| {
                        for (_, action) in actions() {
                            let Some(binding) = effective(&state.committed, action) else {
                                continue;
                            };
                            ui.strong(binding.label());
                            ui.add(
                                egui::Label::new(
                                    localized
                                        .get(&action_id(action))
                                        .cloned()
                                        .unwrap_or_else(|| action_id(action)),
                                )
                                .wrap(),
                            );
                            ui.end_row();
                        }
                        if effective(&state.committed, Action::Next)
                            == Some(Binding::new(egui::Key::ArrowRight, egui::Modifiers::NONE))
                            && !actions().into_iter().any(|(_, action)| {
                                effective(&state.committed, action)
                                    == Some(Binding::new(egui::Key::Space, egui::Modifiers::NONE))
                            })
                        {
                            ui.strong(self.tr("Space", "Пробел"));
                            ui.label(self.tr("Next slide", "Следующий слайд"));
                            ui.end_row();
                        }
                    });
            });
        ui.separator();
        ui.label(self.tr("Reserved menu shortcuts", "Зарезервированные клавиши меню"));
        for (key, en, ru) in [
            ("F10", "Application menu", "Меню приложения"),
            (
                "Alt+F/E/P/S/V/W/H",
                "Open File / Edit / Presentation / Screens / View / Window / Help",
                "Открыть Файл / Правка / Презентация / Экраны / Вид / Окно / Справка",
            ),
            (
                "Ctrl+Shift+P",
                "Find and run a command",
                "Найти и выполнить команду",
            ),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.strong(platform_shortcut(key));
                ui.label(self.tr(en, ru));
            });
        }
        ui.separator();
        ui.label(self.tr("Slide controls apply in Show view while a text field or dialog is not focused. Text fields retain their own editing shortcuts.", "Переключение слайдов действует в режиме показа вне текстовых полей и диалогов. В текстовых полях сохраняются их команды редактирования."));
        if ui
            .button(self.tr("Edit key mappings…", "Изменить назначения клавиш…"))
            .clicked()
        {
            self.open_keyboard_mapping_editor(ui.ctx());
        }
    }

    pub(super) fn keyboard_mapping_dialog(&mut self, ctx: &egui::Context) {
        let mut state = self.keymap_state(ctx);
        if !state.open {
            return;
        }
        let mut open = true;
        let mut cancel = false;
        egui::Window::new(self.tr("Key mappings", "Назначения клавиш")).id(egui::Id::new("keyboard-mappings-editor")).open(&mut open).default_width(690.).default_height(490.).min_width(430.).show(ctx, |ui| {
            if state.load_error.is_some() {
                ui.colored_label(Color32::LIGHT_RED, self.tr("The existing mapping file could not be loaded. Defaults are active; the file is preserved.", "Файл назначений не удалось загрузить. Действуют стандартные клавиши; исходный файл сохранён."));
                if let Some(error) = &state.load_error { ui.small(error); }
            }
            ui.add(egui::TextEdit::singleline(&mut state.query).hint_text(self.tr("Find command…", "Найти команду…")).desired_width(f32::INFINITY));
            if let Some(action) = state.capture {
                ui.colored_label(ORANGE, format!("{}: {}", self.tr("Press a shortcut; Esc cancels", "Нажмите сочетание; Esc — отмена"), action_id(action)));
                if ui.button(self.tr("Cancel capture", "Отменить назначение")).clicked() { state.capture = None; }
            }
            if let Some(error) = &state.error { ui.colored_label(Color32::LIGHT_RED, format!("{}: {error}", self.tr("Shortcut conflict / invalid assignment", "Конфликт клавиш / недопустимое назначение"))); }
            if state.saved_notice { ui.colored_label(GREEN, self.tr("Keyboard mappings saved", "Назначения клавиш сохранены")); }
            let query = state.query.to_lowercase();
            let russian_commands = command_matches("", true).into_iter().filter_map(|(path, item)| if let Content::Action(action) = item.content { Some((action_id(action), path)) } else { None }).collect::<BTreeMap<_, _>>();
            egui::ScrollArea::vertical().id_salt("keymap-commands").max_height((ui.available_height() - 76.).max(120.)).show(ui, |ui| {
                for (english, action) in actions() {
                    let russian = russian_commands.get(&action_id(action)).cloned().unwrap_or_else(|| english.clone());
                    let label = if self.workspace.language == "ru" { &russian } else { &english };
                    if !query.is_empty() && !english.to_lowercase().contains(&query) && !russian.to_lowercase().contains(&query) { continue; }
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 206.).max(100.);
                        ui.add_sized([width, 25.], egui::Label::new(label).truncate()).on_hover_text(label);
                        let binding = effective(&state.draft, action).map_or_else(|| self.tr("Unassigned", "Не назначено").into(), |binding| binding.label());
                        if ui.add_sized([135., 25.], egui::Button::new(binding)).clicked() { state.capture = Some(action); state.error = None; state.saved_notice = false; }
                        if ui.small_button("×").on_hover_text(self.tr("Remove shortcut", "Убрать сочетание")).clicked() { state.draft.bindings.insert(action_id(action), None); state.saved_notice = false; }
                    });
                }
            });
            ui.separator();
            ui.small(self.tr("F10, Alt menu accelerators and Ctrl+Shift+P are reserved. Text fields keep their own editing shortcuts.", "F10, Alt для меню и Ctrl+Shift+P зарезервированы. В текстовых полях действуют их команды редактирования."));
            ui.horizontal_wrapped(|ui| {
                if ui.button(self.tr("Restore defaults", "Восстановить стандартные")).clicked() { state.draft = Document::default(); state.capture = None; state.error = None; state.saved_notice = false; }
                let apply = if state.protected_original.is_some() { self.tr("Apply and preserve original…", "Применить с сохранением исходника…") } else { self.tr("Apply", "Применить") };
                if ui.add_enabled(state.capture.is_none(), egui::Button::new(apply)).clicked() { match state.save() { Ok(()) => state.error = None, Err(error) => state.error = Some(error) } }
                if ui.button(self.tr("Cancel", "Отмена")).clicked() { cancel = true; }
            });
        });
        state.open = open && !cancel;
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mappings_detect_default_conflicts_and_preserve_future_corrupt_files_until_apply() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("operator-keymap.json");
        let mut document = Document::default();
        document.bindings.insert(
            action_id(Action::NewPresentation),
            Some(Binding::new(egui::Key::S, egui::Modifiers::COMMAND)),
        );
        assert!(validate(&document).is_err());
        document.bindings.insert(action_id(Action::Save), None);
        assert!(validate(&document).is_ok());
        document.bindings.insert(
            action_id(Action::NewPresentation),
            Some(Binding::new(egui::Key::F10, egui::Modifiers::NONE)),
        );
        assert!(validate(&document).is_err());
        for bytes in [
            br#"{"version":99,"future":true}"#.as_slice(),
            b"not JSON".as_slice(),
        ] {
            std::fs::write(&path, bytes).unwrap();
            let mut state = State::load(path.clone());
            assert!(state.load_error.is_some());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            state.save().unwrap();
            assert!(state.load_error.is_none());
            let backups = std::fs::read_dir(directory.path())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("operator-keymap.preserved-")
                })
                .collect::<Vec<_>>();
            assert!(
                backups
                    .iter()
                    .any(|entry| std::fs::read(entry.path()).unwrap() == bytes)
            );
            let reopened = State::load(path.clone());
            assert!(reopened.load_error.is_none());
        }
    }
    fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn frame(app: &mut App, context: &egui::Context, events: Vec<egui::Event>, text_field: bool) {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280., 720.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                app.top(ui);
                if text_field {
                    let mut text = String::new();
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut text).id(egui::Id::new("keymap-test-text")),
                    );
                    response.request_focus();
                }
            },
        );
        output.textures_delta.clear();
    }
    #[test]
    fn remapped_shortcuts_replace_defaults_and_never_type_trigger_an_unmodified_global_action() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().to_owned(),
            0,
            true,
            None,
            false,
            false,
        );
        let count = app.workspace.presentations.len();
        let mut state = app.keymap_state(&context);
        state.draft.bindings.insert(
            action_id(Action::NewPresentation),
            Some(Binding::new(
                egui::Key::K,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            )),
        );
        state.save().unwrap();
        context.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state);
        });
        frame(
            &mut app,
            &context,
            vec![key_event(egui::Key::N, egui::Modifiers::COMMAND)],
            false,
        );
        assert_eq!(app.workspace.presentations.len(), count);
        frame(
            &mut app,
            &context,
            vec![key_event(
                egui::Key::K,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            )],
            false,
        );
        assert_eq!(app.workspace.presentations.len(), count + 1);
        let mut state = app.keymap_state(&context);
        state.draft.bindings.insert(
            action_id(Action::Settings),
            Some(Binding::new(egui::Key::A, egui::Modifiers::NONE)),
        );
        state.save().unwrap();
        context.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state);
        });
        frame(&mut app, &context, vec![], true);
        frame(
            &mut app,
            &context,
            vec![
                key_event(egui::Key::A, egui::Modifiers::NONE),
                egui::Event::Text("a".into()),
            ],
            true,
        );
        assert!(
            !app.show_settings,
            "typing must not invoke an unmodified global assignment"
        );
    }
    #[test]
    fn modifier_matching_distinguishes_shift_and_alt_from_simpler_bindings() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().to_owned(),
            0,
            true,
            None,
            false,
            false,
        );
        let presentations = app.workspace.presentations.len();
        let slides = app.selected().unwrap().slides.len();
        frame(
            &mut app,
            &context,
            vec![key_event(
                egui::Key::N,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            )],
            false,
        );
        assert_eq!(app.workspace.presentations.len(), presentations);
        assert_eq!(app.selected().unwrap().slides.len(), slides + 1);
        frame(
            &mut app,
            &context,
            vec![key_event(egui::Key::Z, egui::Modifiers::COMMAND)],
            false,
        );
        assert_eq!(app.selected().unwrap().slides.len(), slides);
        frame(
            &mut app,
            &context,
            vec![key_event(
                egui::Key::Z,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            )],
            false,
        );
        assert_eq!(app.selected().unwrap().slides.len(), slides + 1);
        let playlists = app.workspace.playlists.len();
        frame(
            &mut app,
            &context,
            vec![key_event(
                egui::Key::N,
                egui::Modifiers::COMMAND | egui::Modifiers::ALT,
            )],
            false,
        );
        assert_eq!(app.workspace.playlists.len(), playlists + 1);
        assert_eq!(app.workspace.presentations.len(), presentations);
    }

    #[test]
    fn key_capture_detects_a_real_conflict_then_stages_a_valid_binding_without_executing_it() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = App::open(
            &context,
            directory.path().to_owned(),
            0,
            true,
            None,
            false,
            false,
        );
        let count = app.workspace.presentations.len();
        app.open_keyboard_mapping_editor(&context);
        let mut state = app.keymap_state(&context);
        state.capture = Some(Action::NewPresentation);
        context.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state);
        });
        frame(
            &mut app,
            &context,
            vec![key_event(egui::Key::S, egui::Modifiers::COMMAND)],
            false,
        );
        let state = app.keymap_state(&context);
        assert!(state.error.is_some());
        assert!(state.capture.is_some());
        frame(
            &mut app,
            &context,
            vec![key_event(
                egui::Key::K,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            )],
            false,
        );
        let state = app.keymap_state(&context);
        assert!(state.error.is_none());
        assert!(state.capture.is_none());
        assert_eq!(
            effective(&state.draft, Action::NewPresentation)
                .unwrap()
                .key,
            "K"
        );
        assert_eq!(
            effective(&state.committed, Action::NewPresentation)
                .unwrap()
                .key,
            "N"
        );
        assert_eq!(app.workspace.presentations.len(), count);
    }

    #[test]
    fn valid_mappings_roundtrip_unknown_commands_and_custom_assignment() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("operator-keymap.json");
        let mut state = State::load(path.clone());
        state.draft.bindings.insert(
            action_id(Action::NewPresentation),
            Some(Binding::new(
                egui::Key::K,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            )),
        );
        state.draft.bindings.insert("FutureCommand".into(), None);
        state
            .draft
            .extra
            .insert("future_metadata".into(), serde_json::json!({"kept":true}));
        state.save().unwrap();
        let state = State::load(path);
        assert_eq!(
            effective(&state.committed, Action::NewPresentation)
                .unwrap()
                .key,
            "K"
        );
        assert!(state.committed.bindings.contains_key("FutureCommand"));
        assert!(state.committed.extra.contains_key("future_metadata"));
    }
}
