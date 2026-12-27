//! Selection is local to one presentation. Modified clicks never send a cue.
use super::*;
use std::collections::HashSet;

#[derive(Default, Clone)]
pub(crate) struct SlideSelection {
    presentation: String,
    ids: HashSet<String>,
    anchor: Option<usize>,
}
impl SlideSelection {
    pub(crate) fn clear(&mut self) {
        self.ids.clear();
        self.presentation.clear();
        self.anchor = None;
    }
    pub(crate) fn contains(&self, presentation: &str, slide: &str) -> bool {
        self.presentation == presentation && self.ids.contains(slide)
    }
    pub(crate) fn active(&self, presentation: &str) -> bool {
        self.presentation == presentation && !self.ids.is_empty()
    }
    pub(crate) fn set(&mut self, presentation: &Presentation, indices: &[usize]) {
        self.presentation = presentation.id.clone();
        self.ids = indices
            .iter()
            .filter_map(|&i| presentation.slides.get(i).map(|s| s.id.clone()))
            .collect();
        self.anchor = None;
    }
}

#[derive(Clone)]
pub(super) struct SlideDrag {
    pub presentation: String,
    pub slides: Vec<String>,
}

impl App {
    pub(super) fn drop_slides(
        &mut self,
        drag: &SlideDrag,
        destination: &str,
        gap: usize,
        copy: bool,
    ) {
        let Some(source) = self
            .workspace
            .presentations
            .iter()
            .find(|p| p.id == drag.presentation)
        else {
            return;
        };
        let Some(target) = self
            .workspace
            .presentations
            .iter()
            .position(|p| p.id == destination)
        else {
            return;
        };
        let slides = &self.workspace.presentations[target].slides;
        let mut at = gap.min(slides.len());
        let ids: HashSet<_> = drag.slides.iter().collect();
        let mut moving: Vec<_> = source
            .slides
            .iter()
            .filter(|s| ids.contains(&s.id))
            .cloned()
            .collect();
        let count = moving.len();
        if count == 0 || count != ids.len() {
            return;
        }
        let copy = copy || drag.presentation != destination;
        if !copy {
            at -= slides[..at].iter().filter(|s| ids.contains(&s.id)).count();
            if slides.get(at..at + count) == Some(&moving) {
                return;
            }
        } else {
            for slide in &mut moving {
                slide.id = new_id();
                for object in &mut slide.objects {
                    object.renew_id();
                }
            }
        }
        self.checkpoint();
        self.select_document(target);
        let p = &mut self.workspace.presentations[target];
        if !copy {
            p.slides.retain(|s| !ids.contains(&s.id));
        }
        p.slides.splice(at..at, moving);
        self.selected_slide = at;
        self.ui_state
            .slide_selection
            .set(p, &(at..at + count).collect::<Vec<_>>());
        self.ui_state.grid_reveal_slide = Some(p.slides[at].id.clone());
    }

    pub(crate) fn selected_slide_indices(&self) -> Vec<usize> {
        let Some(p) = self.selected() else {
            return vec![];
        };
        let selection = &self.ui_state.slide_selection;
        if selection.active(&p.id) {
            let indices: Vec<_> = p
                .slides
                .iter()
                .enumerate()
                .filter_map(|(i, s)| selection.contains(&p.id, &s.id).then_some(i))
                .collect();
            if !indices.is_empty() {
                return indices;
            }
        }
        self.slide()
            .map(|_| vec![self.selected_slide])
            .unwrap_or_default()
    }

    pub(crate) fn select_all_slides(&mut self) {
        let indices = self.play_order();
        if let Some(p) = self.workspace.presentations.get(self.selected_presentation) {
            self.ui_state.slide_selection.set(p, &indices);
        }
    }
    pub(crate) fn select_slide_range(
        &mut self,
        pi: usize,
        position: usize,
        order: &[usize],
        shift: bool,
        toggle: bool,
    ) {
        let Some(p) = self.workspace.presentations.get(pi) else {
            return;
        };
        let Some(&index) = order.get(position) else {
            return;
        };
        let Some(slide) = p.slides.get(index) else {
            return;
        };
        let selection = &mut self.ui_state.slide_selection;
        if selection.presentation != p.id {
            selection.clear();
            selection.presentation = p.id.clone();
            if self.selected_presentation == pi {
                selection.anchor = order.iter().position(|&i| i == self.selected_slide);
            }
        }
        if shift {
            let anchor = selection.anchor.unwrap_or(position).min(order.len() - 1);
            if !toggle {
                selection.ids.clear();
            }
            for &i in &order[anchor.min(position)..=anchor.max(position)] {
                if let Some(s) = p.slides.get(i) {
                    selection.ids.insert(s.id.clone());
                }
            }
            selection.anchor = Some(anchor);
        } else {
            if toggle
                && selection.ids.is_empty()
                && self.selected_presentation == pi
                && let Some(s) = p.slides.get(self.selected_slide)
            {
                selection.ids.insert(s.id.clone());
            }
            if !toggle {
                selection.ids.clear();
            }
            if !selection.ids.remove(&slide.id) {
                selection.ids.insert(slide.id.clone());
            }
            selection.anchor = Some(position);
        }
        self.selected_presentation = pi;
        self.selected_slide = if selection.ids.contains(&slide.id) {
            index
        } else {
            p.slides
                .iter()
                .position(|s| selection.ids.contains(&s.id))
                .unwrap_or(index)
        };
        self.selected_object = None;
        self.features.playback_selection = None;
    }

    pub(crate) fn insert_slide_copies(&mut self, mut copies: Vec<Slide>) {
        if copies.is_empty() || self.selected().is_none() {
            return;
        }
        let indices = self.selected_slide_indices();
        let position = indices.last().map_or(0, |i| i + 1);
        for slide in &mut copies {
            slide.id = new_id();
            slide.behavior.hot_key = None;
            for object in &mut slide.objects {
                object.renew_id();
            }
        }
        let count = copies.len();
        self.checkpoint();
        let p = &mut self.workspace.presentations[self.selected_presentation];
        let position = position.min(p.slides.len());
        p.slides.splice(position..position, copies);
        self.ui_state
            .slide_selection
            .set(p, &(position..position + count).collect::<Vec<_>>());
        self.selected_slide = position;
        self.selected_object = None;
        self.reflow_draft = None;
        self.features.playback_selection = None;
    }
    pub(crate) fn selected_slides(&self) -> Vec<Slide> {
        let Some(p) = self.selected() else {
            return vec![];
        };
        self.selected_slide_indices()
            .into_iter()
            .map(|i| p.slides[i].clone())
            .collect()
    }
    pub(crate) fn delete_selected_slides(&mut self) {
        let indices = self.selected_slide_indices();
        let Some(first) = indices.first().copied() else {
            return;
        };
        let Some(p) = self.selected() else {
            return;
        };
        if indices.len() >= p.slides.len() {
            return;
        }
        let removed: HashSet<_> = indices.iter().map(|&i| p.slides[i].id.clone()).collect();
        self.checkpoint();
        let p = &mut self.workspace.presentations[self.selected_presentation];
        p.slides.retain(|s| !removed.contains(&s.id));
        self.selected_slide = first.min(p.slides.len() - 1);
        self.ui_state.slide_selection.clear();
        self.selected_object = None;
        self.features.playback_selection = None;
        self.reflow_draft = None;
    }
    pub(crate) fn move_selected_slides(&mut self, down: bool) {
        let indices = self.selected_slide_indices();
        let Some(p) = self.selected() else { return };
        if indices.is_empty()
            || (!down && indices[0] == 0)
            || (down && indices.last() == p.slides.len().checked_sub(1).as_ref())
        {
            return;
        }
        self.checkpoint();
        let p = &mut self.workspace.presentations[self.selected_presentation];
        if down {
            for &i in indices.iter().rev() {
                p.slides.swap(i, i + 1);
            }
        } else {
            for &i in &indices {
                p.slides.swap(i, i - 1);
            }
        }
        self.selected_slide = if down {
            self.selected_slide + 1
        } else {
            self.selected_slide.saturating_sub(1)
        };
        self.features.playback_selection = None;
        self.reflow_draft = None;
        self.selected_object = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_drag_preserves_order_and_does_not_move_away_another_documents_slides() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            dir.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        let p = app.selected().unwrap().clone();
        let drag = SlideDrag {
            presentation: p.id.clone(),
            slides: vec![p.slides[1].id.clone(), p.slides[3].id.clone()],
        };
        app.drop_slides(&drag, &p.id, p.slides.len(), false);
        assert_eq!(app.selected_slide_indices(), vec![4, 5]);
        assert_eq!(
            app.selected_slides(),
            vec![p.slides[1].clone(), p.slides[3].clone()]
        );
        app.undo();
        assert_eq!(app.selected().unwrap(), &p);
        let destination = app.workspace.presentations[0].id.clone();
        app.drop_slides(&drag, &destination, 0, false);
        assert_eq!(app.workspace.presentations[1], p);
        assert_eq!(app.selected_slides().len(), 2);
        assert_ne!(app.selected_slides()[0].id, drag.slides[0]);
        app.workspace.validate().unwrap();
    }
    #[test]
    fn range_selection_keeps_live_frame_unchanged_and_undo_restores_the_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            dir.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        let before = app.selected().unwrap().clone();
        let order = app.play_order();
        app.select_slide_range(1, 1, &order, false, false);
        app.select_slide_range(1, 3, &order, true, false);
        assert_eq!(app.selected_slide_indices(), [1, 2, 3]);
        assert!(app.client.snapshot().last_failure.is_none());
        assert!(app.client.snapshot().state.current.is_none());
        app.insert_slide_copies(app.selected_slides());
        let p = app.selected().unwrap();
        assert_eq!(p.slides.len(), 9);
        assert_eq!(p.slides[4].plain_text(), p.slides[1].plain_text());
        assert_ne!(p.slides[4].id, p.slides[1].id);
        assert_eq!(app.selected_slide_indices(), [4, 5, 6]);
        app.move_selected_slides(true);
        assert_eq!(app.selected_slide_indices(), [5, 6, 7]);
        app.delete_selected_slides();
        assert_eq!(app.selected().unwrap(), &before);
        app.undo();
        assert_eq!(app.selected_slide, 5);
        app.undo();
        assert_eq!(app.selected_slide, 4);
        app.undo();
        assert_eq!(app.selected_slide, 3);
        assert_eq!(app.selected().unwrap(), &before);
        app.redo();
        assert_eq!(app.selected_slide, 4);
    }
    #[test]
    fn repeated_groups_do_not_duplicate_physical_selection_and_last_slide_is_protected() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            dir.path().into(),
            0,
            true,
            None,
            false,
            false,
        );
        app.select_slide_range(1, 0, &[0, 1, 0], false, false);
        app.select_slide_range(1, 2, &[0, 1, 0], true, false);
        assert_eq!(app.selected_slide_indices(), [0, 1]);
        app.select_all_slides();
        let old = app.selected().unwrap().clone();
        app.delete_selected_slides();
        assert_eq!(app.selected(), Some(&old));
        assert!(app.undo.is_empty());
    }
}
