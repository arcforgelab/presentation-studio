//! One worker per operator, one bounded streaming copy at a time. Destination
//! collection and audio/media kind belong to the job, not the current selection.
use super::*;
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
};
// Finish a background import in its original playlist without undoing
// searches, selections or navigation made while the files were copying.
#[derive(PartialEq)]
pub(super) struct ImportView {
    location: MediaLocation,
    search: String,
    filter: MediaFilter,
    selected: Option<String>,
    visible: bool,
}
impl ImportView {
    pub(super) fn capture(app: &App, state: &MediaUiState) -> Self {
        Self {
            location: state.location(),
            search: app.media_search.clone(),
            filter: app.ui_state.media_filter,
            selected: state.selected_asset.clone(),
            visible: app.ui_state.media_visible,
        }
    }
}
struct Job {
    view: ImportView,
    paths: Vec<PathBuf>,
    collection: Option<String>,
    audio: bool,
    total: u64,
}
struct Completed {
    view: ImportView,
    files: Vec<MediaAsset>,
    failures: Vec<String>,
    collection: Option<String>,
    audio: bool,
}
impl Drop for Completed {
    fn drop(&mut self) {
        // Only files created for an unaccepted job can still be in this list.
        for asset in self.files.drain(..) {
            let _ = std::fs::remove_file(asset.path);
        }
    }
}
struct Running {
    result: mpsc::Receiver<Completed>,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicU64>,
    total: u64,
}
impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
#[derive(Default)]
pub(crate) struct AssetQueue {
    waiting: VecDeque<Job>,
    current: Option<Running>,
}
impl AssetQueue {
    pub(crate) fn busy(&self) -> bool {
        self.current.is_some() || !self.waiting.is_empty()
    }
    pub(crate) fn cancel_all(&mut self) {
        self.waiting.clear();
        if let Some(job) = &self.current {
            job.cancel.store(true, Ordering::Release);
        }
    }
    pub(super) fn schedule(
        &mut self,
        paths: Vec<PathBuf>,
        collection: Option<String>,
        audio: bool,
        total: u64,
        view: ImportView,
    ) -> bool {
        if self.waiting.len() >= 32 || paths.len() > 4096 {
            return false;
        }
        self.waiting.push_back(Job {
            view,
            paths,
            collection,
            audio,
            total,
        });
        true
    }
    fn launch(&mut self, root: PathBuf, ctx: egui::Context) {
        let Some(job) = self.waiting.pop_front() else {
            return;
        };
        let (send, result) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicU64::new(0));
        self.current = Some(Running {
            result,
            cancel: cancel.clone(),
            done: done.clone(),
            total: job.total,
        });
        std::thread::spawn(move || {
            let mut output = Completed {
                view: job.view,
                files: Vec::new(),
                failures: vec![],
                collection: job.collection,
                audio: job.audio,
            };
            for path in job.paths {
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let Some(kind) = media_kind(&path).filter(|k| !job.audio || *k == MediaKind::Audio)
                else {
                    output.failures.push(name);
                    continue;
                };
                let result = presenter_store::Store::copy_asset(&root, &path, |bytes| {
                    done.fetch_add(bytes, Ordering::Relaxed);
                    !cancel.load(Ordering::Acquire)
                });
                match result {
                    Ok(file) => output.files.push(MediaAsset {
                        markers: Vec::new(),
                        presentation: Default::default(),
                        id: new_id(),
                        name,
                        path: file.to_string_lossy().into_owned(),
                        looping: kind == MediaKind::Video,
                        muted: kind == MediaKind::Video,
                        kind,
                    }),
                    Err(e) => output.failures.push(format!("{name} — {e}")),
                }
            }
            let _ = send.send(output);
            ctx.request_repaint();
        });
    }
}
impl App {
    pub(crate) fn poll_media_queue(&mut self, ctx: &egui::Context) {
        if self.imports.current.is_none() {
            self.imports.launch(self.data_dir.clone(), ctx.clone());
        }
        let Some(current) = self.imports.current.as_ref() else {
            return;
        };
        let ru = self.workspace.language == "ru";
        let tr = |e, r| if ru { r } else { e };
        let cancelled = current.cancel.load(Ordering::Acquire);
        match current.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(160));
                let done = current.done.load(Ordering::Relaxed);
                egui::Area::new("media-copy-progress".into())
                    .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12., -34.))
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_width(324.);
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{}   {:.1} / {:.1} {}",
                                    tr("Importing", "Импорт"),
                                    done as f64 / 1048576.,
                                    current.total as f64 / 1048576.,
                                    tr("MiB", "МиБ")
                                ));
                                if ui
                                    .add_enabled(
                                        !cancelled,
                                        egui::Button::new(tr("Cancel", "Отмена")),
                                    )
                                    .clicked()
                                {
                                    current.cancel.store(true, Ordering::Release);
                                }
                            });
                            ui.add(egui::ProgressBar::new(
                                (done as f64 / current.total.max(1) as f64).min(1.) as f32,
                            ));
                        });
                    });
                return;
            }
            Ok(mut batch) if !cancelled => {
                if self.workspace.media.len() + batch.files.len() > 65536
                    || batch.collection.as_ref().is_some_and(|id| {
                        !self.workspace.media_collections.iter().any(|c| c.id == *id)
                    })
                {
                    self.notify(
                        tr(
                            "Collection changed or media limit reached. Import cancelled.",
                            "Коллекция изменилась или достигнут лимит медиа. Импорт отменён.",
                        )
                        .into(),
                        true,
                    );
                } else {
                    let mut state = std::mem::take(&mut self.media_ui);
                    let reveal = batch.audio || batch.view == ImportView::capture(self, &state);
                    self.commit_bin_assets(
                        &mut state,
                        batch.audio,
                        batch.collection.as_deref(),
                        reveal,
                        std::mem::take(&mut batch.files),
                        std::mem::take(&mut batch.failures),
                    );
                    self.media_ui = state;
                }
            }
            Ok(_) => self.notify(tr("Import cancelled", "Импорт отменён").into(), false),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.notify(tr("Copy task stopped", "Копирование прервано").into(), true)
            }
        }
        self.imports.current = None;
        if self.imports.busy() {
            ctx.request_repaint();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_queue_preserves_filters_and_selection_after_leaving_playlist() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        app.workspace.media_collections.push(MediaCollection {
            folder: false,
            id: "destination".into(),
            name: "Destination".into(),
            parent_id: None,
            asset_ids: vec![],
            kind: MediaCollectionKind::Media,
        });
        app.media_ui.source = MediaSource::Collection;
        app.media_ui.selected_collection = Some("destination".into());
        let path = dir.path().join("test.png");
        image::RgbaImage::new(2, 2).save(&path).unwrap();
        app.import_media_paths(vec![path; 9]);
        assert!(app.imports.busy());
        app.media_ui.source = MediaSource::All;
        app.media_ui.selected_collection = None;
        app.media_ui.selected_asset = None;
        app.media_search = "My new filter".into();
        app.ui_state.media_filter = MediaFilter::Videos;
        app.ui_state.media_visible = false;
        let start = Instant::now();
        while app.imports.busy() && start.elapsed() < Duration::from_secs(6) {
            ctx.run_ui(Default::default(), |_| app.poll_media_queue(&ctx))
                .textures_delta
                .clear();
            std::thread::sleep(Duration::from_millis(12));
        }
        assert!(!app.imports.busy());
        assert_eq!(
            app.workspace
                .media_collections
                .last()
                .unwrap()
                .asset_ids
                .len(),
            9
        );
        assert!(app.media_ui.source == MediaSource::All);
        assert!(app.media_ui.selected_collection.is_none());
        assert!(app.media_ui.selected_asset.is_none());
        assert_eq!(app.media_search, "My new filter");
        assert!(app.ui_state.media_filter == MediaFilter::Videos);
        assert!(!app.ui_state.media_visible);
        app.workspace.validate().unwrap();
    }
    #[test]
    fn twenty_megabyte_video_import_is_async_and_uses_original_collection() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(&ctx, dir.path().into(), 0, true, None, false, false);
        let path = dir.path().join("big.mp4");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(20 * 1024 * 1024)
            .unwrap();
        for key in ["a", "b"] {
            app.workspace.media_collections.push(MediaCollection {
                folder: false,
                id: key.into(),
                name: key.into(),
                parent_id: None,
                asset_ids: vec![],
                kind: MediaCollectionKind::Media,
            });
        }
        app.media_ui.source = MediaSource::Collection;
        app.media_ui.selected_collection = Some("a".into());
        let count = app.workspace.media.len();
        app.import_media_paths(vec![path]);
        assert!(app.imports.busy());
        assert_eq!(app.workspace.media.len(), count);
        app.media_ui.selected_collection = Some("b".into());
        let start = Instant::now();
        while app.imports.busy() && start.elapsed() < Duration::from_secs(6) {
            ctx.run_ui(Default::default(), |_| app.poll_media_queue(&ctx))
                .textures_delta
                .clear();
            std::thread::sleep(Duration::from_millis(12));
        }
        assert!(!app.imports.busy());
        let imported = &app.workspace.media[count];
        assert_eq!(
            std::fs::metadata(&imported.path).unwrap().len(),
            20 * 1024 * 1024
        );
        assert!(
            app.workspace
                .media_collections
                .iter()
                .find(|c| c.id == "a")
                .unwrap()
                .asset_ids
                .contains(&imported.id)
        );
        assert_eq!(app.media_ui.selected_collection.as_deref(), Some("b"));
        app.undo();
        assert_eq!(app.workspace.media.len(), count);
    }
}
