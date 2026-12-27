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
    filter: usize,
    group_capture: Option<usize>,
    group_draft: Vec<Swatch>,
    group_base: Vec<Swatch>,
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
            let matches = match event {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } => Binding::new(*key, *modifiers) == *binding,
                egui::Event::Copy if !input.modifiers.shift && !input.modifiers.alt => {
                    Binding::new(egui::Key::C, egui::Modifiers::COMMAND) == *binding
                }
                egui::Event::Cut if !input.modifiers.shift && !input.modifiers.alt => {
                    Binding::new(egui::Key::X, egui::Modifiers::COMMAND) == *binding
                }
                egui::Event::Paste(_) if !input.modifiers.shift && !input.modifiers.alt => {
                    Binding::new(egui::Key::V, egui::Modifiers::COMMAND) == *binding
                }
                _ => false,
            };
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
        Action::Print => (K::P, M::COMMAND),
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
fn desktop_binding(action: Action) -> Option<Binding> {
    use egui::{Key as K, Modifiers as M};
    let c = M::COMMAND;
    let cs = c | M::SHIFT;
    let ca = c | M::ALT;
    let alt = M::ALT;
    let (key, mods) = match action {
        Action::Save => (K::S, cs),
        Action::ImportFile => (K::I, cs),
        Action::Redo => (K::Y, c),
        Action::CopyStyle => (K::C, alt | M::SHIFT),
        Action::PasteStyle => (K::V, alt | M::SHIFT),
        Action::MatchStyle => (K::V, alt),
        Action::Deselect => (K::D, cs),
        Action::KeyboardMappings => (K::K, alt),
        Action::NextBackground => (K::ArrowRight, alt),
        Action::PreviousBackground => (K::ArrowLeft, alt),
        Action::ClearGroup => (K::F1, M::NONE),
        Action::Clear(Layer::Slide) => (K::F2, M::NONE),
        Action::Clear(Layer::Media) => (K::F3, M::NONE),
        Action::Clear(Layer::Props) => (K::F4, M::NONE),
        Action::ClearAudio => (K::F5, M::NONE),
        Action::Clear(Layer::Messages) => (K::F6, M::NONE),
        Action::Clear(Layer::Announcements) => (K::F7, M::NONE),
        Action::ShowLive => (K::L, c),
        Action::ShowAnnouncement => (K::L, cs),
        Action::Reveal => (K::L, ca),
        Action::StageOnly => (K::Num0, c),
        Action::Audience => (K::Num1, c),
        Action::Stage => (K::Num2, c),
        Action::Looks => (K::Num1, cs),
        Action::StageEditor => (K::Num4, c),
        Action::Screens => (K::Num1, ca),
        Action::Show => (K::S, c),
        Action::Edit => (K::E, c),
        Action::Reflow => (K::R, c),
        Action::Bible => (K::B, ca | M::SHIFT),
        Action::AudioPanel => (K::A, cs),
        Action::StagePanel => (K::S, alt),
        Action::TimerPanel => (K::C, cs),
        Action::MessagePanel => (K::M, c),
        Action::PropPanel => (K::P, cs),
        Action::MacroPanel => (K::M, cs),
        Action::Timecode => (K::T, cs),
        Action::Planning => (K::P, ca),
        Action::MediaBin => (K::V, cs),
        Action::Calendar => (K::C, ca),
        Action::CuePalette => (K::A, alt),
        Action::ContentBrowser => (K::R, cs),
        Action::FindPointer => (K::M, alt),
        Action::Shortcuts => (K::F1, M::SHIFT),
        _ => return default_binding(action),
    };
    Some(Binding::new(key, mods))
}

fn binding_for(doc: &Document, action: Action, desktop: bool) -> Option<Binding> {
    if desktop {
        doc.bindings
            .get(&action_id(action))
            .cloned()
            .unwrap_or_else(|| desktop_binding(action))
    } else {
        effective(doc, action)
    }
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
#[cfg(test)]
fn validate(document: &Document) -> Result<(), String> {
    validate_mode(document, false)
}
fn validate_mode(document: &Document, desktop: bool) -> Result<(), String> {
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
            let conflict = if desktop {
                let k = egui::Key::from_name(&binding.key);
                k == Some(egui::Key::F10)
                    || binding.command && binding.shift && !binding.alt && k == Some(egui::Key::K)
                    || binding.alt
                        && !binding.command
                        && !binding.shift
                        && matches!(
                            k,
                            Some(
                                egui::Key::F
                                    | egui::Key::E
                                    | egui::Key::P
                                    | egui::Key::W
                                    | egui::Key::H
                            )
                        )
            } else {
                reserved(binding)
            };
            if conflict {
                return Err(format!("Reserved menu shortcut: {}", binding.label()));
            }
        }
    }
    for (_, action) in actions() {
        if let Some(binding) = binding_for(document, action, desktop)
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
    #[cfg(test)]
    fn load(path: PathBuf) -> Self {
        Self::load_mode(path, false)
    }
    fn load_mode(path: PathBuf, desktop: bool) -> Self {
        let mut state = Self {
            path,
            committed: Document::default(),
            draft: Document::default(),
            open: false,
            query: String::new(),
            filter: 2,
            group_capture: None,
            group_draft: vec![],
            group_base: vec![],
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
                            validate_mode(&document, desktop)?;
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
        self.save_mode(false)
    }
    fn save_mode(&mut self, desktop: bool) -> Result<(), String> {
        validate_mode(&self.draft, desktop)?;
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
        let state = State::load_mode(path, self.ui_state.desktop_layout);
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state.clone());
        });
        state
    }
    pub(crate) fn open_keyboard_mapping_editor(&mut self, ctx: &egui::Context) {
        self.ui_state.activate_tool = Some("keyboard");
        let mut state = self.keymap_state(ctx);
        if state.open {
            // Reopening an existing window must not replace its unsaved bindings.
            return;
        }
        state.open = true;
        state.group_draft = self.workspace.settings.groups.clone();
        state.group_base = state.group_draft.clone();
        state.group_capture = None;
        state.query.clear();
        state.draft = state.committed.clone();
        state.capture = None;
        state.error = None;
        state.saved_notice = false;
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new(STATE), state);
        });
    }
    pub(crate) fn open_group_keyboard_mapping_editor(&mut self, ctx: &egui::Context) {
        self.open_keyboard_mapping_editor(ctx);
        let mut state = self.keymap_state(ctx);
        state.filter = 2;
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(STATE), state));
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
        if let Some(index) = state.group_capture {
            if let Some((key, mods)) = ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    if let egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } = e
                    {
                        Some((*key, *modifiers))
                    } else {
                        None
                    }
                })
            }) {
                ctx.input_mut(|i| i.consume_key(mods, key));
                if key == egui::Key::Escape {
                    state.group_capture = None;
                } else if mods.is_none() && key.name().len() == 1 {
                    if let Some(g) = state.group_draft.get_mut(index) {
                        g.key = key.name().to_owned();
                    }
                    state.error = None;
                    state.group_capture = None;
                } else {
                    state.error = Some(
                        self.tr(
                            "Use a single letter or digit",
                            "Нажмите одну букву или цифру",
                        )
                        .into(),
                    );
                }
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(STATE), state));
            }
            return true;
        }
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
                match validate_mode(&candidate, self.ui_state.desktop_layout) {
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
        if crate::editor::shapes::active(ctx) {
            if self.show_stage_editor || self.mode == Mode::Edit {
                // Escape, Enter, Delete and undo belong to the draft path.
                return;
            }
            crate::editor::shapes::cancel(ctx);
        }
        if !ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                )
            })
        }) {
            return;
        }
        let state = self.keymap_state(ctx);
        if state.open
            || self.ui_state.application_menu_open
            || egui::Popup::is_any_open(ctx)
            || self.ui_state.show_control == ShowControl::Macros
                && self.ui_state.macro_bin.menu_open()
            || self.ui_state.show_control == ShowControl::Props
                && self.ui_state.props_bin.menu_open()
        {
            return;
        }
        if self.ui_state.desktop_layout
            && (self.ui_state.search_open
                || self.show_theme_picker
                || self.ui_state.text_tools_open)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.ui_state.search_open = false;
            self.ui_state.search_query.clear();
            self.ui_state.search_index = 0;
            self.show_theme_picker = false;
            self.ui_state.text_tools_open = false;
            ctx.memory_mut(|m| m.stop_text_input());
            return;
        }
        if self.ui_state.escape_from_field
            || self.ui_state.views.print.open
            || self.ui_state.views.help.is_some()
        {
            let escape =
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if escape {
                if !self.ui_state.escape_from_field {
                    if self.ui_state.views.print.open {
                        self.ui_state.views.print.open = false;
                    } else {
                        self.ui_state.views.help = None;
                    }
                }
                return;
            }
        }
        let wants_text = ctx.egui_wants_keyboard_input();
        let other_dialog = self.other_operator_dialog_open() || self.operator_menu_dialog_open(ctx);
        let dialog = self.show_stage_editor || other_dialog;
        if self.show_stage_editor && !other_dialog && !self.features.profile_pending {
            for action in [
                Action::Save,
                Action::Undo,
                Action::Redo,
                Action::Duplicate,
                Action::Delete,
                Action::Copy,
                Action::Cut,
                Action::Paste,
                Action::Deselect,
            ] {
                if (!wants_text || action == Action::Save)
                    && binding_for(&state.committed, action, self.ui_state.desktop_layout)
                        .is_some_and(|binding| consume_binding(ctx, &binding))
                {
                    self.execute_menu_action(ctx, action);
                    return;
                }
            }
            if !wants_text && self.stage_nudge(ctx) {
                return;
            }
        }
        if self.ui_state.desktop_layout && !wants_text && !dialog && self.control_shortcut(ctx) {
            return;
        }
        if self.ui_state.desktop_layout
            && !dialog
            && (self.show_bible || self.mode == Mode::Reflow)
            && binding_for(&state.committed, Action::Show, true)
                .is_some_and(|binding| consume_binding(ctx, &binding))
        {
            self.switch_main_mode(ctx, Mode::Show);
            return;
        }
        if self.ui_state.desktop_layout && !wants_text && !dialog {
            for (binding, action) in [
                (
                    Binding::new(egui::Key::O, egui::Modifiers::COMMAND),
                    Action::ImportFile,
                ),
                (
                    Binding::new(
                        egui::Key::Z,
                        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    ),
                    Action::Redo,
                ),
                (
                    Binding::new(egui::Key::Escape, egui::Modifiers::NONE),
                    Action::Clear(Layer::Slide),
                ),
            ] {
                if (action != Action::Clear(Layer::Slide)
                    || self.mode == Mode::Show && !self.show_bible)
                    && !state.committed.bindings.contains_key(&action_id(action))
                    && !state
                        .committed
                        .bindings
                        .values()
                        .any(|b| b.as_ref() == Some(&binding))
                    && consume_binding(ctx, &binding)
                {
                    self.execute_menu_action(ctx, action);
                    return;
                }
            }
        }
        for (_, action) in actions() {
            let global = matches!(
                action,
                Action::Save
                    | Action::ImportFile
                    | Action::Settings
                    | Action::Quit
                    | Action::Shortcuts
            );
            let binding = binding_for(&state.committed, action, self.ui_state.desktop_layout);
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
            ) && (self.mode != Mode::Show || self.show_bible)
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
        if !wants_text
            && !dialog
            && self.mode == Mode::Show
            && !self.show_bible
            && self.client.connected()
            && let Some(key) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        ..
                    } if modifiers.is_none() => Some(*key),
                    _ => None,
                })
            })
            && let Some(p) = self.selected()
        {
            let order = self.play_order();
            let group_key = key.name();
            if let Some(position) = order.iter().position(|&i| {
                !p.slides[i].behavior.disabled
                    && p.slides[i]
                        .behavior
                        .hot_key
                        .is_some_and(|k| k.to_string().eq_ignore_ascii_case(group_key))
            }) {
                self.take_order_position(position);
                return;
            }
            let candidates: Vec<_> = order
                .iter()
                .enumerate()
                .filter(|(pos, index)| {
                    let name = &p.slides[**index].group;
                    !p.slides[**index].behavior.disabled
                        && (*pos == 0
                            || p.slides[order[*pos - 1]].group != *name
                            || p.slides[order[*pos - 1]].behavior.disabled)
                        && self
                            .workspace
                            .settings
                            .group(name)
                            .is_some_and(|group| group.key.eq_ignore_ascii_case(group_key))
                })
                .map(|(i, _)| i)
                .collect();
            if let Some(first) = candidates.first() {
                let position = self
                    .features
                    .playback_selection
                    .as_ref()
                    .filter(|(id, _)| id == &p.id)
                    .and_then(|(_, pos)| candidates.iter().find(|&&i| i > *pos))
                    .unwrap_or(first);
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
                self.take_order_position(*position);
                return;
            }
        }
        // Keep the standard second Next key while that command retains its default binding.
        if !wants_text
            && !dialog
            && self.mode == Mode::Show
            && !self.show_bible
            && binding_for(&state.committed, Action::Next, self.ui_state.desktop_layout)
                == Some(Binding::new(egui::Key::ArrowRight, egui::Modifiers::NONE))
            && !actions().into_iter().any(|(_, action)| {
                binding_for(&state.committed, action, self.ui_state.desktop_layout)
                    == Some(Binding::new(egui::Key::Space, egui::Modifiers::NONE))
            })
            && consume_binding(ctx, &Binding::new(egui::Key::Space, egui::Modifiers::NONE))
        {
            if self.workspace.settings.alt_pause
                && let Some(id) = self.ui_state.transport_focus.as_deref()
            {
                use presenter_media::transport::{Channel, TransportAction};
                let connection = self.client.snapshot();
                if self.ui_state.transport == Channel::Background
                    && connection.state.cue_paused
                    && connection
                        .asset(Channel::Background)
                        .is_some_and(|m| m.id == id)
                {
                    if !ctx.input(|i| {
                        i.raw.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Key {
                                    key: egui::Key::Space,
                                    repeat: true,
                                    ..
                                }
                            )
                        })
                    }) {
                        self.media_transport_action(
                            Some(id),
                            if connection.media_transport.playing {
                                TransportAction::Pause
                            } else {
                                TransportAction::Play
                            },
                        );
                    }
                    return;
                }
                self.ui_state.transport_focus = None;
            }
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
        if let Some(binding) = binding_for(&state.committed, action, self.ui_state.desktop_layout) {
            if self.ui_state.desktop_layout
                && !state.committed.bindings.contains_key(&action_id(action))
                && !fallback.is_empty()
                && matches!(
                    action,
                    Action::Looks
                        | Action::Next
                        | Action::Previous
                        | Action::NextBackground
                        | Action::PreviousBackground
                )
            {
                return platform_shortcut(fallback);
            }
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
        let desktop = self.ui_state.desktop_layout;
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
                            let Some(binding) = binding_for(&state.committed, action, desktop)
                            else {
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
                        if binding_for(&state.committed, Action::Next, desktop)
                            == Some(Binding::new(egui::Key::ArrowRight, egui::Modifiers::NONE))
                            && !actions().into_iter().any(|(_, action)| {
                                binding_for(&state.committed, action, desktop)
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
                if desktop {
                    "Alt+F/E/P/W/H"
                } else {
                    "Alt+F/E/P/S/V/W/H"
                },
                if desktop {
                    "Open File / Edit / Presentation / Window / Help"
                } else {
                    "Open File / Edit / Presentation / Screens / View / Window / Help"
                },
                if desktop {
                    "Открыть Файл / Правка / Презентация / Окно / Справка"
                } else {
                    "Открыть Файл / Правка / Презентация / Экраны / Вид / Окно / Справка"
                },
            ),
            (
                if desktop {
                    "Ctrl+Shift+K"
                } else {
                    "Ctrl+Shift+P"
                },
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
        if self.ui_state.desktop_layout {
            if self.use_tool_viewports(ctx) {
                if !self.tool_window(
                    ctx,
                    "keyboard",
                    self.tr("Key Mappings", "Назначения клавиш"),
                    [877., 538.],
                    Self::keyboard_mapping_dialog,
                ) {
                    state.open = false;
                    state.capture = None;
                    state.group_capture = None;
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(STATE), state));
                }
                return;
            }
            if ctx.viewport_id() != egui::ViewportId::ROOT {
                self.capture_keymap_shortcut(ctx);
                state = self.keymap_state(ctx);
            }
            self.desktop_keymap(ctx, state);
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

impl App {
    fn desktop_keymap(&mut self, ctx: &egui::Context, mut state: State) {
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let mut open = true;
        let mut cancel = false;
        let mut apply = false;
        let width = (ctx.content_rect().width() - 38.).clamp(550., 835.);
        let height = (ctx.content_rect().height() - 131.).clamp(228., 412.);
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            && !egui::Popup::is_any_open(ctx)
        {
            open = false;
        }
        let pending = state.draft.bindings != state.committed.bindings
            || state.group_draft != state.group_base;
        let mut counts = BTreeMap::new();
        for group in &state.group_draft {
            if !group.key.is_empty() {
                *counts.entry(group.key.to_uppercase()).or_insert(0usize) += 1;
            }
        }
        let mut menu = Vec::new();
        let mut seen = BTreeSet::new();
        for (path, entry) in command_matches("", ru) {
            if let Content::Action(action) = entry.content
                && seen.insert(action_id(action))
            {
                let key = binding_for(&state.draft, action, true)
                    .map(|b| b.label())
                    .unwrap_or_default();
                if !key.is_empty() {
                    *counts.entry(key.to_uppercase()).or_insert(0usize) += 1;
                }
                menu.push((action, path, key));
            }
        }
        let active = state.capture.is_some() || state.group_capture.is_some();
        egui::Window::new(tr("Key Mappings", "Назначения клавиш"))
            .id("keyboard-mappings-editor".into())
            .open(&mut open)
            .default_pos(
                ctx.content_rect().center() - Vec2::new((width + 40.) / 2., (height + 125.) / 2.),
            )
            .resizable(false)
            .collapsible(false)
            .frame(
                egui::Frame::window(&ctx.global_style())
                    .inner_margin(18)
                    .fill(Color32::from_gray(68)),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = Vec2::new(3., 7.);
                ui.horizontal(|ui| {
                    ui.menu_button(Icon::Settings.text(16.), |ui| {
                        if ui
                            .button(tr("Reset Menu Shortcuts", "Восстановить назначения меню"))
                            .clicked()
                        {
                            state.draft.bindings.clear();
                            ui.close();
                        }
                        if ui
                            .button(tr("Reset Group Shortcuts", "Восстановить назначения групп"))
                            .clicked()
                        {
                            let defaults = StudioSettings::default();
                            for g in &mut state.group_draft {
                                g.key = defaults
                                    .group(&g.name)
                                    .map(|g| g.key.clone())
                                    .unwrap_or_default();
                            }
                            ui.close();
                        }
                    });
                    for (i, label) in [
                        tr("All", "Все"),
                        tr("Menu", "Меню"),
                        tr("Show", "Показать"),
                        tr("Unassigned", "Не задано"),
                        tr("Custom", "Пользовательская"),
                        tr("Conflicts", "Конфликты"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if ui
                            .add(
                                egui::Button::new(label)
                                    .selected(state.filter == i)
                                    .corner_radius(1.)
                                    .min_size(Vec2::new(48., 22.)),
                            )
                            .clicked()
                        {
                            state.filter = i;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.query)
                                .hint_text(tr("Filter", "Фильтр"))
                                .desired_width(190_f32.min(ui.available_width())),
                        );
                    });
                });
                if let Some(err) = &state.load_error {
                    ui.colored_label(Color32::LIGHT_RED, err);
                }
                if let Some(err) = &state.error {
                    ui.colored_label(Color32::LIGHT_RED, err);
                }
                let query = state.query.trim().to_lowercase();
                let filter = state.filter;
                let accept = |title: &str, key: &str, custom: bool, group: bool| {
                    (query.is_empty()
                        || title.to_lowercase().contains(&query)
                        || key.to_lowercase().contains(&query))
                        && match filter {
                            1 => !group,
                            2 => group,
                            3 => key.is_empty(),
                            4 => custom,
                            5 => counts.get(&key.to_uppercase()).copied().unwrap_or(0) > 1,
                            _ => true,
                        }
                };
                let defaults = StudioSettings::default();
                egui::Frame::new()
                    .inner_margin(2)
                    .fill(Color32::from_gray(35))
                    .stroke(Stroke::new(1., MUTED))
                    .show(ui, |ui| {
                        ui.set_width(width - 6.);
                        ui.spacing_mut().item_spacing.y = 0.;
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [width - 232., 26.],
                                egui::Label::new(tr("Command", "Команда")),
                            );
                            ui.add_sized([182., 26.], egui::Label::new(tr("Key", "Клавиша")));
                        });
                        ui.separator();
                        ui.allocate_ui_with_layout(
                            Vec2::new(width - 6., height - 28.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("map-items")
                                    .auto_shrink([false, false])
                                    .max_height(height - 28.)
                                    .show(ui, |ui| {
                                        ui.set_min_height(height - 28.);
                                        let mut groups = false;
                                        for (i, g) in state.group_draft.iter_mut().enumerate() {
                                            let stdkey = defaults
                                                .group(&g.name)
                                                .map_or("", |v| v.key.as_str());
                                            if !accept(&g.name, &g.key, g.key != stdkey, true) {
                                                continue;
                                            }
                                            if !groups {
                                                ui.strong(tr("⌄ Groups", "⌄ Группы"));
                                                groups = true;
                                            }
                                            let label = if state.group_capture == Some(i) {
                                                tr("Press key…", "Нажмите клавишу…")
                                            } else {
                                                g.key.as_str()
                                            };
                                            let (assign, remove) = map_row(ui, &g.name, label);
                                            if assign {
                                                state.capture = None;
                                                state.group_capture = Some(i);
                                                state.error = None;
                                            }
                                            if remove {
                                                g.key.clear();
                                            }
                                        }
                                        let mut first = true;
                                        for (action, title, key) in &menu {
                                            if !accept(
                                                title,
                                                key,
                                                state
                                                    .draft
                                                    .bindings
                                                    .contains_key(&action_id(*action)),
                                                false,
                                            ) {
                                                continue;
                                            }
                                            if first {
                                                ui.strong(tr("⌄ Menu", "⌄ Меню"));
                                                first = false;
                                            }
                                            let label = if state.capture == Some(*action) {
                                                tr("Press keys…", "Нажмите клавиши…")
                                            } else {
                                                key.as_str()
                                            };
                                            let (assign, remove) = map_row(ui, title, label);
                                            if assign {
                                                state.capture = Some(*action);
                                                state.group_capture = None;
                                                state.error = None;
                                            }
                                            if remove {
                                                state
                                                    .draft
                                                    .bindings
                                                    .insert(action_id(*action), None);
                                                state.error = None;
                                            }
                                        }
                                        if first && !groups {
                                            ui.weak(tr(
                                                "No matching commands",
                                                "Нет подходящих команд",
                                            ));
                                        }
                                    });
                            },
                        );
                    });
                if state.protected_original.is_some() {
                    ui.horizontal(|ui| {
                        if active {
                            ui.label(tr("Esc cancels assignment", "Esc отменяет назначение"));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            apply = ui
                                .add_enabled(
                                    !active,
                                    egui::Button::new(if state.protected_original.is_some() {
                                        tr("Apply and back up", "Применить и сохранить копию")
                                    } else {
                                        tr("Apply", "Применить")
                                    }),
                                )
                                .clicked();
                            cancel = ui.button(tr("Cancel", "Отмена")).clicked();
                        });
                    });
                }
            });
        if apply
            || (pending
                && !active
                && state.protected_original.is_none()
                && state.load_error.is_none()
                && state.error.is_none())
        {
            let mut candidate = self.workspace.clone();
            candidate.settings.groups = state.group_draft.clone();
            let result = if self.workspace.settings.groups != state.group_base {
                Err(tr(
                    "Group list changed. Reopen key mappings.",
                    "Список групп изменился. Откройте назначения заново.",
                )
                .into())
            } else {
                candidate.validate().and_then(|_| state.save_mode(true))
            };
            match result {
                Ok(()) => {
                    if self.workspace.settings.groups != state.group_draft {
                        self.checkpoint();
                        self.workspace = candidate;
                    }
                    state.group_base = state.group_draft.clone();
                    state.error = None;
                    self.notify(
                        tr("Key mappings saved", "Назначения сохранены").into(),
                        false,
                    );
                }
                Err(e) => state.error = Some(e),
            }
        }
        state.open = open && !cancel;
        if !state.open {
            state.capture = None;
            state.group_capture = None;
            state.group_base.clear();
            state.group_draft.clear();
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(STATE), state));
    }
}
fn map_row(ui: &mut egui::Ui, title: &str, key: &str) -> (bool, bool) {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 0., Color32::from_gray(65));
    }
    let x = rect.right() - 118.;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(x - 86., rect.max.y));
    let font = egui::FontId::proportional(12.);
    ui.painter()
        .with_clip_rect(left.intersect(ui.clip_rect()))
        .text(
            left.left_center() + Vec2::new(28., 0.),
            egui::Align2::LEFT_CENTER,
            title,
            font.clone(),
            Color32::WHITE,
        );
    ui.painter().text(
        egui::pos2(x, rect.center().y),
        egui::Align2::CENTER_CENTER,
        if key.is_empty() { "—" } else { key },
        font,
        Color32::WHITE,
    );
    let delete = r.hovered()
        && !key.is_empty()
        && ui
            .interact(
                egui::Rect::from_center_size(
                    rect.right_center() - Vec2::new(14., 0.),
                    Vec2::splat(21.),
                ),
                r.id.with("delete"),
                Sense::click(),
            )
            .clicked();
    if r.hovered() && !key.is_empty() {
        Icon::Clear.paint(ui, rect.right_center() - Vec2::new(14., 0.), 14., MUTED);
    }
    (r.clicked() && !delete, delete)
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
    fn desktop_shortcuts_respect_panels_fields_and_the_clipboard() {
        use egui::{Key as K, Modifiers as M};
        validate_mode(&Document::default(), true).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        app.ui_state.desktop_layout = true;
        let old = app.workspace.presentations.clone();
        for (k, m, panel) in [
            (K::S, M::ALT, ShowControl::Stage),
            (K::C, M::COMMAND | M::SHIFT, ShowControl::Timers),
            (K::M, M::COMMAND, ShowControl::Messages),
            (K::P, M::COMMAND | M::SHIFT, ShowControl::Props),
            (K::M, M::COMMAND | M::SHIFT, ShowControl::Macros),
            (K::A, M::COMMAND | M::SHIFT, ShowControl::Audio),
        ] {
            frame(&mut app, &ctx, vec![key_event(k, m)], false);
            assert!(app.ui_state.show_control == panel, "shortcut {k:?}");
            assert!(!app.ui_state.application_menu_open);
        }
        let initial = app.ui_state.media_visible;
        frame(
            &mut app,
            &ctx,
            vec![key_event(K::V, M::COMMAND | M::SHIFT)],
            false,
        );
        assert_ne!(app.ui_state.media_visible, initial);
        frame(&mut app, &ctx, vec![key_event(K::M, M::ALT)], false);
        assert!(app.ui_state.views.pointer.is_some());
        frame(&mut app, &ctx, vec![key_event(K::A, M::ALT)], false);
        assert!(app.ui_state.views.actions);
        frame(
            &mut app,
            &ctx,
            vec![key_event(K::T, M::COMMAND | M::SHIFT)],
            false,
        );
        assert!(app.ui_state.views.timecode);
        app.ui_state.views.timecode = false;
        frame(&mut app, &ctx, vec![], true);
        frame(
            &mut app,
            &ctx,
            vec![key_event(K::M, M::COMMAND), key_event(K::N, M::COMMAND)],
            true,
        );
        assert!(app.ui_state.show_control == ShowControl::Audio);
        assert!(app.ui_state.new_document.is_none());
        assert_eq!(app.workspace.presentations, old);
    }
    #[test]
    fn native_clipboard_events_apply_only_once_and_do_not_leak_from_text_fields() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        let count = app.selected().unwrap().slides.len();
        frame(&mut app, &ctx, vec![egui::Event::Copy], false);
        frame(
            &mut app,
            &ctx,
            vec![
                key_event(egui::Key::V, egui::Modifiers::COMMAND),
                egui::Event::Paste("test".into()),
            ],
            false,
        );
        assert_eq!(app.selected().unwrap().slides.len(), count + 1);
        frame(&mut app, &ctx, vec![], true);
        frame(&mut app, &ctx, vec![egui::Event::Cut], true);
        assert_eq!(app.selected().unwrap().slides.len(), count + 1);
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
        app.ui_state.activate_tool = None;
        app.open_keyboard_mapping_editor(&context);
        assert_eq!(app.ui_state.activate_tool, Some("keyboard"));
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
