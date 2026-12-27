//! A document step owns the selection that was current at that step. Cursor and
//! list context are restored with the document, independently of live output.
use super::*;
use crate::ui::LibraryScope;

pub(crate) struct EditStep {
    pub(crate) workspace: Workspace,
    presentation: usize,
    slide: usize,
    object: Option<usize>,
    scope: LibraryScope,
    occurrence: Option<(String, usize)>,
}

impl App {
    pub(crate) fn edit_step(&self, workspace: Workspace) -> EditStep {
        EditStep {
            workspace,
            presentation: self.selected_presentation,
            slide: self.selected_slide,
            object: self.selected_object,
            scope: self.ui_state.library_scope.clone(),
            occurrence: self.ui_state.library_occurrence.clone(),
        }
    }
    pub(crate) fn record_step(&mut self, step: EditStep) {
        self.undo.push(step);
        if self.undo.len() > 80 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }
    pub(crate) fn checkpoint(&mut self) {
        self.record_step(self.edit_step(self.workspace.clone()));
    }
    fn restore_step(&mut self, step: EditStep) -> EditStep {
        let original = std::mem::replace(&mut self.workspace, step.workspace);
        if original.font_sources().ne(self.workspace.font_sources()) {
            self.refresh_workspace_fonts();
        }
        let reverse = self.edit_step(original);
        self.selected_presentation = step
            .presentation
            .min(self.workspace.presentations.len().saturating_sub(1));
        self.selected_slide = self
            .selected()
            .map_or(0, |p| step.slide.min(p.slides.len().saturating_sub(1)));
        self.selected_object = step
            .object
            .filter(|i| self.slide().is_some_and(|s| *i < s.objects.len()));
        self.ui_state.library_scope = step.scope;
        self.ui_state.library_occurrence = step.occurrence;
        self.ui_state.grid_scroll_target = self.ui_state.library_occurrence.clone();
        self.features.playback_selection = None;
        self.reflow_draft = None;
        self.ui_state.slide_selection.clear();
        self.dirty = true;
        reverse
    }
    pub(crate) fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            let reverse = self.restore_step(previous);
            self.redo.push(reverse);
        }
    }
    pub(crate) fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            let reverse = self.restore_step(next);
            self.undo.push(reverse);
        }
    }
}
