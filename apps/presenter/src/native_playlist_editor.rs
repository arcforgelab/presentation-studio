//! Edits a retained native tree independently of the flat operator projection.
use crate::App;
use presenter_compat::{NativePlaylistEdits, NativePlaylistNode, ProPlaylistDocument};

pub(crate) struct PlaylistEditor {
    pub name: String,
    document: ProPlaylistDocument,
    edits: NativePlaylistEdits,
    history: Vec<NativePlaylistEdits>,
    selected: String,
    report: String,
}
impl PlaylistEditor {
    pub fn new(name: String, bytes: &[u8]) -> Result<Self, String> {
        let document = ProPlaylistDocument::parse(bytes).map_err(|e| e.to_string())?;
        Ok(Self {
            selected: first_with_items(document.root())
                .unwrap_or(document.root())
                .id
                .clone(),
            name,
            document,
            edits: NativePlaylistEdits::default(),
            history: vec![],
            report: String::new(),
        })
    }
    fn export(&self) -> Result<Vec<u8>, String> {
        self.document
            .export_edited(&self.edits)
            .map_err(|e| e.to_string())
    }
}
fn find<'a>(node: &'a NativePlaylistNode, id: &str) -> Option<&'a NativePlaylistNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}
fn first_with_items(node: &NativePlaylistNode) -> Option<&NativePlaylistNode> {
    if !node.items.is_empty() {
        Some(node)
    } else {
        node.children.iter().find_map(first_with_items)
    }
}
fn prune_removed(edits: &mut NativePlaylistEdits, root: &NativePlaylistNode) {
    fn collect(
        node: &NativePlaylistNode,
        edits: &NativePlaylistEdits,
        nodes: &mut std::collections::HashSet<String>,
        items: &mut std::collections::HashSet<String>,
    ) {
        nodes.insert(node.id.clone());
        items.extend(
            edits
                .items_order
                .get(&node.id)
                .cloned()
                .unwrap_or_else(|| node.items.iter().map(|item| item.id.clone()).collect()),
        );
        for child in &node.children {
            if edits
                .children_order
                .get(&node.id)
                .is_none_or(|ids| ids.contains(&child.id))
            {
                collect(child, edits, nodes, items);
            }
        }
    }
    let mut nodes = std::collections::HashSet::new();
    let mut items = std::collections::HashSet::new();
    collect(root, edits, &mut nodes, &mut items);
    edits.node_names.retain(|id, _| nodes.contains(id));
    edits.children_order.retain(|id, _| nodes.contains(id));
    edits.items_order.retain(|id, _| nodes.contains(id));
    edits.item_names.retain(|id, _| items.contains(id));
    edits.hidden_items.retain(|id, _| items.contains(id));
    edits.presentation_links.retain(|id, _| items.contains(id));
}
fn choices(
    node: &NativePlaylistNode,
    edits: &NativePlaylistEdits,
    depth: usize,
    out: &mut Vec<(String, String)>,
) {
    out.push((
        node.id.clone(),
        format!(
            "{}{}",
            "  ".repeat(depth),
            edits.node_names.get(&node.id).unwrap_or(&node.name)
        ),
    ));
    let order = edits
        .children_order
        .get(&node.id)
        .cloned()
        .unwrap_or_else(|| node.children.iter().map(|n| n.id.clone()).collect());
    for id in order {
        if let Some(child) = node.children.iter().find(|n| n.id == id) {
            choices(child, edits, depth + 1, out);
        }
    }
}
fn move_buttons(ui: &mut egui::Ui, index: usize, count: usize, russian: bool) -> Option<isize> {
    let mut action = None;
    if ui
        .add_enabled(index > 0, egui::Button::new("↑"))
        .on_hover_text(if russian { "Выше" } else { "Move up" })
        .clicked()
    {
        action = Some(-1);
    }
    if ui
        .add_enabled(index + 1 < count, egui::Button::new("↓"))
        .on_hover_text(if russian { "Ниже" } else { "Move down" })
        .clicked()
    {
        action = Some(1);
    }
    if ui
        .button(if russian { "Убрать" } else { "Remove" })
        .clicked()
    {
        action = Some(0);
    }
    action
}
fn change_order(order: &mut Vec<String>, index: usize, action: isize) {
    if action == 0 {
        order.remove(index);
    } else {
        order.swap(index, (index as isize + action) as usize);
    }
}
impl App {
    pub(crate) fn native_playlist_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.features.playlist_editor.take() else {
            return;
        };
        let russian = self.workspace.language == "ru";
        let tr = |en, ru| if russian { ru } else { en };
        let mut open = true;
        let mut export = false;
        let available = ctx.content_rect().shrink(12.0);
        egui::Window::new(tr(
            "ProPresenter playlist editor",
            "Редактор плейлиста ProPresenter",
        ))
        .id(egui::Id::new("native-playlist-editor"))
        .open(&mut open)
        .default_size([
            860.0_f32.min(available.width() - 24.0),
            620.0_f32.min(available.height() - 48.0),
        ])
        .min_width(360.0)
        .max_width((available.width() - 24.0).max(360.0))
        .max_height((available.height() - 48.0).max(260.0))
        .constrain_to(available)
        .show(ctx, |ui| {
            ui.add(egui::Label::new(&editor.name).truncate())
                .on_hover_text(&editor.name);
            ui.add(
                egui::Label::new(tr(
                    "Edits apply to the retained native tree. Export creates a separate file.",
                    "Правки относятся к исходному дереву. Экспорт создаёт отдельный файл.",
                ))
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tr(
                        "Export changes before closing this window.",
                        "Экспортируйте правки перед закрытием окна.",
                    ))
                    .small(),
                )
                .wrap(),
            );
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !editor.history.is_empty(),
                        egui::Button::new(tr("Undo", "Отменить")),
                    )
                    .clicked()
                {
                    editor.edits = editor.history.pop().unwrap();
                    editor.report.clear();
                }
                if ui.button(tr("Reset", "Сбросить")).clicked() {
                    editor.history.push(editor.edits.clone());
                    editor.edits = NativePlaylistEdits::default();
                    editor.selected = editor.document.root().id.clone();
                    editor.report.clear();
                }
                if ui
                    .button(tr("Validate export", "Проверить экспорт"))
                    .clicked()
                {
                    editor.report = match editor.export() {
                        Ok(bytes) => format!(
                            "{} {}",
                            tr(
                                "Export is representable. Bytes:",
                                "Экспорт представим. Байт:"
                            ),
                            bytes.len()
                        ),
                        Err(error) => error,
                    };
                }
                export = ui.button(tr("Export…", "Экспорт…")).clicked();
            });
            let mut nodes = vec![];
            choices(editor.document.root(), &editor.edits, 0, &mut nodes);
            if !nodes.iter().any(|(id, _)| *id == editor.selected) {
                editor.selected = editor.document.root().id.clone();
            }
            egui::ComboBox::from_id_salt("native-playlist-node")
                .selected_text(
                    nodes
                        .iter()
                        .find(|(id, _)| *id == editor.selected)
                        .map(|(_, name)| name.as_str())
                        .unwrap_or_default(),
                )
                .width(ui.available_width())
                .truncate()
                .show_ui(ui, |ui| {
                    for (id, name) in &nodes {
                        if ui
                            .add(egui::Button::selectable(editor.selected == *id, name).truncate())
                            .on_hover_text(name)
                            .clicked()
                        {
                            editor.selected = id.clone();
                        }
                    }
                });
            ui.separator();
            let before = editor.edits.clone();
            let mut changed = false;
            let node = find(editor.document.root(), &editor.selected).unwrap();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(430.0_f32.min((ui.available_height() - 45.0).max(100.0)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("Name", "Имя"));
                        let mut name = editor
                            .edits
                            .node_names
                            .get(&node.id)
                            .unwrap_or(&node.name)
                            .clone();
                        if ui.text_edit_singleline(&mut name).changed() {
                            editor.edits.node_names.insert(node.id.clone(), name);
                            changed = true;
                        }
                    });
                    if !node.children.is_empty() {
                        ui.strong(tr("Folders and playlists", "Папки и плейлисты"));
                        let mut order = editor
                            .edits
                            .children_order
                            .get(&node.id)
                            .cloned()
                            .unwrap_or_else(|| {
                                node.children.iter().map(|n| n.id.clone()).collect()
                            });
                        let count = order.len();
                        let mut order_changed = false;
                        for (index, id) in order.clone().iter().enumerate() {
                            let child = node.children.iter().find(|n| n.id == *id).unwrap();
                            ui.horizontal(|ui| {
                                let name = editor.edits.node_names.get(id).unwrap_or(&child.name);
                                let width = (ui.available_width() - 132.0).max(100.0);
                                if ui
                                    .add_sized(
                                        [width, 23.0],
                                        egui::Button::new(
                                            egui::RichText::new(name).color(crate::ui::BLUE),
                                        )
                                        .frame(false)
                                        .truncate(),
                                    )
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    editor.selected = id.clone();
                                }
                                if let Some(action) = move_buttons(ui, index, count, russian) {
                                    order_changed = true;
                                    change_order(&mut order, index, action);
                                    editor
                                        .edits
                                        .children_order
                                        .insert(node.id.clone(), order.clone());
                                    changed = true;
                                }
                            });
                            if order_changed {
                                break;
                            }
                        }
                    }
                    ui.separator();
                    ui.strong(tr("Items", "Элементы"));
                    let mut order = editor
                        .edits
                        .items_order
                        .get(&node.id)
                        .cloned()
                        .unwrap_or_else(|| node.items.iter().map(|n| n.id.clone()).collect());
                    let count = order.len();
                    let mut order_changed = false;
                    for (index, id) in order.clone().iter().enumerate() {
                        let item = node.items.iter().find(|n| n.id == *id).unwrap();
                        ui.push_id(id, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!("{}.", index + 1));
                                let mut name = editor
                                    .edits
                                    .item_names
                                    .get(id)
                                    .unwrap_or(&item.name)
                                    .clone();
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut name).desired_width(
                                            (ui.available_width() - 208.0).max(100.0),
                                        ),
                                    )
                                    .changed()
                                {
                                    editor.edits.item_names.insert(id.clone(), name);
                                    changed = true;
                                }
                                let mut hidden =
                                    *editor.edits.hidden_items.get(id).unwrap_or(&item.hidden);
                                if ui.checkbox(&mut hidden, tr("Hidden", "Скрыт")).changed() {
                                    editor.edits.hidden_items.insert(id.clone(), hidden);
                                    changed = true;
                                }
                                if let Some(action) = move_buttons(ui, index, count, russian) {
                                    order_changed = true;
                                    change_order(&mut order, index, action);
                                    editor
                                        .edits
                                        .items_order
                                        .insert(node.id.clone(), order.clone());
                                    changed = true;
                                }
                            });
                            if let Some(path) = &item.presentation_path {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(path).small()).truncate(),
                                )
                                .on_hover_text(path);
                            }
                            if item.header {
                                ui.small(tr(
                                    "Header — actions preserved",
                                    "Заголовок — действия сохраняются",
                                ));
                            }
                        });
                        if order_changed {
                            break;
                        }
                    }
                    if count == 0 {
                        ui.weak(tr("Empty playlist", "Пустой плейлист"));
                    }
                    for warning in editor.document.warnings() {
                        ui.add(egui::Label::new(egui::RichText::new(warning).small()).wrap());
                    }
                });
            if changed {
                prune_removed(&mut editor.edits, editor.document.root());
                editor.history.push(before);
                if editor.history.len() > 32 {
                    editor.history.remove(0);
                }
                editor.report.clear();
            }
            if !editor.report.is_empty() {
                ui.separator();
                ui.add(egui::Label::new(&editor.report).wrap());
            }
        });
        if export {
            match editor.export() {
                Ok(bytes) => {
                    let name = editor.name.replace(['/', '\\'], "_");
                    if let Some(path) = rfd::FileDialog::new().set_file_name(name).save_file() {
                        match presenter_store::atomic_write(&path, &bytes) {
                            Ok(()) => {
                                self.status = format!(
                                    "{} {}",
                                    tr("Playlist exported:", "Плейлист экспортирован:"),
                                    path.display()
                                )
                            }
                            Err(error) => editor.report = error.to_string(),
                        }
                    }
                }
                Err(error) => editor.report = error,
            }
        }
        if open {
            self.features.playlist_editor = Some(editor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_compat::wire::Message;
    fn uuid(id: &str) -> Message {
        let mut m = Message::default();
        m.set_text(1, id);
        m
    }
    fn fixture() -> Vec<u8> {
        let mut items = Message::default();
        for index in 0..3 {
            let mut item = Message::default();
            item.set_child(1, &uuid(&format!("item-{index}")));
            item.set_text(2, &format!("Item {index}"));
            items.push(1, 2, item.encode());
        }
        let mut node = Message::default();
        node.set_child(1, &uuid("playlist"));
        node.set_text(2, "Playlist");
        node.set_uint(3, 1);
        node.set_child(13, &items);
        let mut root = Message::default();
        root.set_child(1, &uuid("root"));
        root.set_text(2, "Root");
        root.set_uint(3, 4);
        root.push(9, 2, node.encode());
        let mut doc = Message::default();
        doc.set_uint(2, 1);
        doc.set_child(3, &root);
        doc.encode()
    }
    #[test]
    fn rename_then_remove_can_export_and_undo_restores_the_same_native_source() {
        let bytes = fixture();
        let mut editor = PlaylistEditor::new("Library".into(), &bytes).unwrap();
        assert_eq!(editor.selected, "playlist");
        assert_eq!(editor.export().unwrap(), bytes);
        editor
            .edits
            .item_names
            .insert("item-1".into(), "Renamed".into());
        editor.edits.hidden_items.insert("item-1".into(), true);
        let previous = editor.edits.clone();
        editor
            .edits
            .items_order
            .insert("playlist".into(), vec!["item-2".into(), "item-0".into()]);
        prune_removed(&mut editor.edits, editor.document.root());
        let out = editor.export().unwrap();
        let check = ProPlaylistDocument::parse(&out).unwrap();
        assert_eq!(
            check.root().children[0]
                .items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["item-2", "item-0"]
        );
        editor.edits = previous;
        let out = editor.export().unwrap();
        let check = ProPlaylistDocument::parse(&out).unwrap();
        assert_eq!(check.root().children[0].items[1].name, "Renamed");
        assert!(check.root().children[0].items[1].hidden);
        assert_eq!(editor.document.original_bytes(), bytes);
    }

    fn check_dialog_bounds(bytes: &[u8], stress_names: bool) {
        for language in ["en", "ru"] {
            for width in [1280.0, 800.0] {
                for root_selected in [false, true] {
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
                    app.workspace.language = language.into();
                    let mut editor = PlaylistEditor::new("Media".into(), bytes).unwrap();
                    if stress_names {
                        editor.name = "A very long imported native playlist name ".repeat(15);
                        let node = find(editor.document.root(), &editor.selected).unwrap();
                        editor
                            .edits
                            .node_names
                            .insert(node.id.clone(), "Long playlist label ".repeat(40));
                        for item in &node.items {
                            editor
                                .edits
                                .item_names
                                .insert(item.id.clone(), "Длинное имя файла ".repeat(40));
                        }
                    }
                    if root_selected {
                        editor.selected = editor.document.root().id.clone();
                    }
                    let before = editor.export().unwrap();
                    app.features.playlist_editor = Some(editor);
                    let screen =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 688.0));
                    // Window size and the animated scroll bar settle over successive frames.
                    for _ in 0..4 {
                        let mut output = context.run_ui(
                            egui::RawInput {
                                screen_rect: Some(screen),
                                ..Default::default()
                            },
                            |_ui| app.native_playlist_dialog(&context),
                        );
                        output.textures_delta.clear();
                    }
                    let window = context
                        .memory(|memory| memory.area_rect(egui::Id::new("native-playlist-editor")))
                        .unwrap();
                    assert!(
                        window.left() >= screen.left() - 1.0
                            && window.top() >= screen.top() - 1.0
                            && window.right() <= screen.right() + 1.0
                            && window.bottom() <= screen.bottom() + 1.0,
                        "{language} playlist window escapes {screen:?}: {window:?} (root={root_selected})"
                    );
                    assert_eq!(
                        app.features
                            .playlist_editor
                            .as_ref()
                            .unwrap()
                            .export()
                            .unwrap(),
                        before,
                        "Drawing a native playlist must not change its source or edits"
                    );
                }
            }
        }
    }

    #[test]
    fn playlist_dialog_keeps_long_names_and_all_controls_inside_small_windows() {
        check_dialog_bounds(&fixture(), true);
    }

    #[test]
    #[ignore = "requires the private native Media playlist supplied by the user"]
    fn supplied_native_media_playlist_dialog_fits_800_and_1280_windows() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference/windows/workspace/ProPresenter/Playlists/Media");
        check_dialog_bounds(&std::fs::read(path).unwrap(), false);
    }
}
