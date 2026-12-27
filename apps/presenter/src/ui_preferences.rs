//! Reversible operator layout preferences, separate from show/document content.
use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    version: u32,
    last_settings_page: ui::settings::SettingsPage,
    preferences_size: Option<[f32; 2]>,
    screens_size: Option<[f32; 2]>,
    media_inspector_size: Option<[f32; 2]>,
    list_templates: Vec<Playlist>,
    grid: ui::GridMode,
    thumbnails: ui::grid::GridViewOptions,
    bible: ui::bible::PassageOptions,
    bible_navigation: ui::bible::BiblePreferences,
    bible_translation: String,
    gallery: ui::themes::Gallery,
    recording: ui::capture::Profiles,
    autosave_seconds: u64,
    continuous_playlist: bool,
    menu_pinned: bool,
    library_width: f32,
    right_width: f32,
    media_height: f32,
    outline_fraction: f32,
    preview_height_fraction: f32,
    thumbnail_width: f32,
    media_visible: bool,
    library_outline_open: bool,
    clear_group_layers: Vec<Layer>,
    clear_group_audio: bool,
    clear_groups: Vec<ui::clear_groups::ClearPreset>,
    clear_index: usize,
    go_to_end_seconds: f64,
    media: ui::media::MediaUiState,
}
impl Default for Preferences {
    fn default() -> Self {
        let ui = ui::UiState::default();
        Self {
            version: 1,
            last_settings_page: Default::default(),
            preferences_size: None,
            screens_size: None,
            media_inspector_size: None,
            list_templates: vec![],
            grid: Default::default(),
            thumbnails: Default::default(),
            bible: Default::default(),
            bible_navigation: Default::default(),
            bible_translation: String::new(),
            gallery: Default::default(),
            recording: Default::default(),
            autosave_seconds: ui.autosave_seconds,
            continuous_playlist: ui.continuous_playlist,
            menu_pinned: ui.menu_pinned,
            library_width: ui.library_width,
            right_width: ui.right_width,
            media_height: ui.media_height,
            outline_fraction: ui.outline_fraction,
            preview_height_fraction: ui.preview_height_fraction,
            thumbnail_width: ui.thumbnail_width,
            media_visible: ui.media_visible,
            library_outline_open: ui.library_outline_open,
            clear_group_layers: ui.clear_group_layers,
            clear_group_audio: ui.clear_group_audio,
            clear_groups: vec![],
            clear_index: 0,
            go_to_end_seconds: ui.go_to_end_seconds,
            media: Default::default(),
        }
    }
}
fn bounded(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}
impl App {
    pub(crate) fn load_ui_preferences(&mut self) {
        let path = self.data_dir.join("operator-layout.json");
        let bytes = match std::fs::read(&path) {
            Ok(b) if b.len() <= 1024 * 1024 => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            _ => {
                self.ui_preferences_writable = false;
                return;
            }
        };
        let Ok(p) = serde_json::from_slice::<Preferences>(&bytes) else {
            self.ui_preferences_writable = false;
            return;
        };
        if p.version != 1 {
            self.ui_preferences_writable = false;
            return;
        }
        let ui = &mut self.ui_state;
        ui.settings.page = p.last_settings_page;
        ui.settings.preferences_size = p.preferences_size;
        ui.settings.screens_size = p.screens_size;
        ui.settings.media_inspector_size = p.media_inspector_size;
        ui.autosave_seconds = p.autosave_seconds.clamp(1, 300);
        ui.continuous_playlist = p.continuous_playlist;
        ui.list_templates = p.list_templates;
        ui.grid_mode = p.grid;
        ui.grid_options = p.thumbnails;
        ui.menu_pinned = p.menu_pinned;
        ui.library_width = bounded(p.library_width, 172., 145., 390.);
        ui.right_width = bounded(p.right_width, 510., 280., 800.);
        ui.media_height = bounded(p.media_height, 275., 120., 650.);
        ui.outline_fraction = bounded(p.outline_fraction, 0.45, 0.15, 0.8);
        ui.preview_height_fraction = bounded(p.preview_height_fraction, 0.5, 0.3, 0.75);
        ui.thumbnail_width = bounded(p.thumbnail_width, 190., 120., 330.);
        ui.media_visible = p.media_visible;
        ui.library_outline_open = p.library_outline_open;
        if p.recording.items.len() <= 64 {
            ui.capture.profiles = p.recording;
        }
        ui.clear_group_audio = p.clear_group_audio;
        ui.clear_group_layers = p
            .clear_group_layers
            .into_iter()
            .filter(|l| *l != Layer::ScreenColor)
            .collect();
        ui.clear_group_layers.sort();
        ui.clear_group_layers.dedup();
        if !p.clear_groups.is_empty()
            && p.clear_groups.len() <= 32
            && p.clear_groups.iter().all(|g| g.valid())
        {
            ui.clear_groups = p.clear_groups;
            ui.clear_index = p.clear_index.min(ui.clear_groups.len() - 1);
        }
        ui.remember_group();
        ui.go_to_end_seconds = if p.go_to_end_seconds.is_finite() {
            p.go_to_end_seconds.clamp(0., 3600.)
        } else {
            10.
        };
        ui.bible_view.options = p.bible;
        ui.bible_view.preferences = p.bible_navigation;
        ui.bible_view.preferences.sanitize();
        self.bible_translation = p.bible_translation;
        ui.gallery = p.gallery;
        self.media_ui = p.media;
        self.media_ui.zoom = bounded(self.media_ui.zoom, 220., 90., 500.);
        self.media_ui.audio_zoom = bounded(self.media_ui.audio_zoom, 1., 0.6, 2.);
        self.last_ui_preferences = self.ui_preferences_bytes().unwrap_or_default();
    }
    fn ui_preferences_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        let ui = &self.ui_state;
        // Media state includes ephemeral skipped fields; deserialize avoids copying handles.
        let media = serde_json::from_value(serde_json::to_value(&self.media_ui)?)?;
        serde_json::to_vec_pretty(&Preferences {
            version: 1,
            last_settings_page: ui.settings.page,
            preferences_size: ui.settings.preferences_size,
            screens_size: ui.settings.screens_size,
            media_inspector_size: ui.settings.media_inspector_size,
            grid: ui.grid_mode,
            list_templates: ui.list_templates.clone(),
            thumbnails: ui.grid_options.clone(),
            recording: ui.capture.profiles.clone(),
            bible: ui.bible_view.options.clone(),
            bible_navigation: ui.bible_view.preferences.clone(),
            bible_translation: self.bible_translation.clone(),
            gallery: ui.gallery.clone(),
            autosave_seconds: ui.autosave_seconds,
            continuous_playlist: ui.continuous_playlist,
            menu_pinned: ui.menu_pinned,
            library_width: ui.library_width,
            right_width: ui.right_width,
            media_height: ui.media_height,
            outline_fraction: ui.outline_fraction,
            preview_height_fraction: ui.preview_height_fraction,
            thumbnail_width: ui.thumbnail_width,
            media_visible: ui.media_visible,
            library_outline_open: ui.library_outline_open,
            clear_group_layers: ui.clear_group_layers.clone(),
            clear_group_audio: ui.clear_group_audio,
            clear_groups: {
                let mut groups = ui.clear_groups.clone();
                groups[ui.clear_index] = ui.selected_group();
                groups
            },
            clear_index: ui.clear_index,
            go_to_end_seconds: ui.go_to_end_seconds,
            media,
        })
    }
    pub(crate) fn save_ui_preferences(&mut self) {
        self.last_ui_preferences_save = Instant::now();
        if !self.ui_preferences_writable || self.storage_error.is_some() {
            return;
        }
        let Ok(bytes) = self.ui_preferences_bytes() else {
            return;
        };
        if bytes != self.last_ui_preferences {
            match presenter_store::atomic_write(&self.data_dir.join("operator-layout.json"), &bytes)
            {
                Ok(()) => self.last_ui_preferences = bytes,
                Err(error) => {
                    self.status = format!(
                        "{}: {error}",
                        self.tr(
                            "Could not save the window layout",
                            "Не удалось сохранить расположение панелей"
                        )
                    )
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operator_layout_round_trip_does_not_change_document_or_overwrite_future_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(
            &egui::Context::default(),
            dir.path().into(),
            0,
            false,
            None,
            false,
            false,
        );
        app.ui_state.library_width = 198.;
        app.ui_state.right_width = 427.;
        app.ui_state.media_height = 220.;
        app.media_ui.zoom = 180.;
        app.ui_state.settings.preferences_size = Some([925., 690.]);
        app.ui_state.settings.screens_size = Some([1000., 777.]);
        app.ui_state.settings.media_inspector_size = Some([1111., 497.5]);
        app.save_ui_preferences();
        let workspace = serde_json::to_value(&app.workspace).unwrap();
        app.ui_state.library_width = 172.;
        app.ui_state.settings.preferences_size = None;
        app.ui_state.settings.screens_size = None;
        app.ui_state.settings.media_inspector_size = None;
        app.load_ui_preferences();
        assert_eq!(app.ui_state.library_width, 198.);
        assert_eq!(app.ui_state.settings.preferences_size, Some([925., 690.]));
        assert_eq!(app.ui_state.settings.screens_size, Some([1000., 777.]));
        assert_eq!(
            app.ui_state.settings.media_inspector_size,
            Some([1111., 497.5])
        );
        assert_eq!(app.ui_state.right_width, 427.);
        assert_eq!(app.media_ui.zoom, 180.);
        assert_eq!(serde_json::to_value(&app.workspace).unwrap(), workspace);
        let future = br#"{"version":99,"keep":"original"}"#;
        std::fs::write(dir.path().join("operator-layout.json"), future).unwrap();
        app.load_ui_preferences();
        app.save_ui_preferences();
        assert_eq!(
            std::fs::read(dir.path().join("operator-layout.json")).unwrap(),
            future
        );
    }
}
