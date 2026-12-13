//! Editable section headers are document data, shared by the outline and grid.
use super::*;

pub(super) struct SectionDraft {
    playlist: String,
    id: String,
    name: String,
    color: [u8; 4],
    before_index: usize,
}
impl App {
    pub(crate) fn open_playlist_section_editor(
        &mut self,
        playlist: &str,
        section: Option<&str>,
        before_index: usize,
    ) {
        let Some(list) = self.workspace.playlists.iter().find(|p| p.id == playlist) else {
            return;
        };
        let old = section.and_then(|id| list.sections.iter().find(|s| s.id == id));
        self.ui_state.section_editor = Some(SectionDraft {
            playlist: playlist.into(),
            id: old.map(|s| s.id.clone()).unwrap_or_else(new_id),
            name: old
                .map(|s| s.name.clone())
                .unwrap_or_else(|| self.tr("New header", "Новый раздел").into()),
            color: old.map(|s| s.color).unwrap_or([94, 153, 197, 255]),
            before_index: old
                .map(|s| s.before_index)
                .unwrap_or(before_index.min(list.presentation_ids.len())),
        });
    }
    pub(crate) fn remove_playlist_section(&mut self, playlist: &str, section: &str) {
        let Some(index) = self
            .workspace
            .playlists
            .iter()
            .position(|p| p.id == playlist && p.sections.iter().any(|s| s.id == section))
        else {
            return;
        };
        self.checkpoint();
        self.workspace.playlists[index]
            .sections
            .retain(|s| s.id != section);
    }
    pub(super) fn playlist_section_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.ui_state.section_editor.take() else {
            return;
        };
        let Some(list) = self
            .workspace
            .playlists
            .iter()
            .find(|p| p.id == draft.playlist)
        else {
            return;
        };
        let len = list.presentation_ids.len();
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new(self.tr("Playlist header", "Раздел плейлиста"))
            .id(egui::Id::new("playlist_header_editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(340.);
                ui.label(self.tr("Name", "Название"));
                ui.add(
                    egui::TextEdit::singleline(&mut draft.name)
                        .char_limit(256)
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal(|ui| {
                    ui.label(self.tr("Color", "Цвет"));
                    ui.color_edit_button_srgba_unmultiplied(&mut draft.color);
                });
                ui.horizontal(|ui| {
                    ui.label(self.tr("Before item", "Перед элементом"));
                    ui.add(egui::DragValue::new(&mut draft.before_index).range(0..=len));
                });
                ui.small(self.tr(
                    "Position 0 is the start; the final position adds a trailing header.",
                    "Позиция 0 — начало; последняя позиция добавляет раздел в конце.",
                ));
                ui.separator();
                ui.horizontal(|ui| {
                    apply = ui
                        .add_enabled(
                            !draft.name.trim().is_empty(),
                            egui::Button::new(self.tr("Apply", "Применить")),
                        )
                        .clicked();
                    cancel = ui.button(self.tr("Cancel", "Отмена")).clicked();
                });
            });
        if apply {
            if let Some(index) = self
                .workspace
                .playlists
                .iter()
                .position(|p| p.id == draft.playlist)
            {
                self.checkpoint();
                let list = &mut self.workspace.playlists[index];
                let section = PlaylistSection {
                    id: draft.id.clone(),
                    name: draft.name.trim().into(),
                    color: draft.color,
                    before_index: draft.before_index.min(len),
                };
                if let Some(old) = list.sections.iter_mut().find(|s| s.id == draft.id) {
                    *old = section;
                } else {
                    list.sections.push(section);
                }
                list.sections.sort_by_key(|s| s.before_index);
            }
        } else if open && !cancel {
            self.ui_state.section_editor = Some(draft);
        }
    }
}
