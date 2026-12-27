//! Small posters for local clips and images. A single background queue bounds
//! simultaneous decodes. Video plugins always live in a disposable process.
use crate::media_surface::{Pixels, Texture};
use egui::{Rect, Ui};
use presenter_core::{MediaAsset, MediaKind};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant, SystemTime},
};
const MAX_ENTRIES: usize = 80;
const QUEUE: usize = 12;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    video_ms: Option<u32>,
    effects: presenter_core::MediaEffects,
    blur: bool,
}
impl From<&MediaAsset> for Key {
    fn from(asset: &MediaAsset) -> Self {
        let p = asset.presentation;
        Self {
            path: PathBuf::from(&asset.path),
            video_ms: (asset.kind == MediaKind::Video).then_some(p.poster_ms.unwrap_or(p.in_ms)),
            effects: p.effects,
            blur: p.scale == presenter_core::MediaScale::Blur,
        }
    }
}
struct Poster {
    key: Key,
    modified: Option<SystemTime>,
    pixels: Option<Pixels>,
}
struct Cached {
    texture: Texture,
    modified: Option<SystemTime>,
    last_checked: Instant,
    used: u64,
}
struct Queue {
    requests: SyncSender<Key>,
    completed: Receiver<Poster>,
}
#[derive(Default)]
pub(crate) struct Posters {
    queue: Option<Queue>,
    pending: HashSet<Key>,
    cache: HashMap<Key, Cached>,
    counter: u64,
}
impl Queue {
    fn start(ctx: egui::Context) -> Self {
        let (requests, rx) = mpsc::sync_channel::<Key>(QUEUE);
        let (tx, completed) = mpsc::sync_channel(QUEUE);
        std::thread::spawn(move || {
            while let Ok(key) = rx.recv() {
                let modified = modified(&key.path);
                let pixels = if modified.is_none() {
                    None
                } else if let Some(ms) = key.video_ms {
                    still(&key.path, false, ms).ok()
                } else {
                    image_preview(&key.path).ok()
                }
                .map(|p| Pixels::new(&p, key.effects, key.blur));
                if tx
                    .send(Poster {
                        key,
                        modified,
                        pixels,
                    })
                    .is_err()
                {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            requests,
            completed,
        }
    }
}
fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())?
        .modified()
        .ok()
}
fn image_preview(path: &Path) -> anyhow::Result<image::RgbaImage> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode()?.thumbnail(480, 270).to_rgba8())
}
pub(crate) fn still(
    path: &Path,
    full_size: bool,
    source_ms: u32,
) -> anyhow::Result<image::RgbaImage> {
    let exe = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "presenter-media-worker.exe"
    } else {
        "presenter-media-worker"
    });
    let mut output = tempfile::tempfile()?;
    let mut cmd = Command::new(exe);
    cmd.args([if full_size { "--still" } else { "--thumbnail" }, "--file"])
        .arg(path)
        .arg("--frame-ms")
        .arg(source_ms.to_string())
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(Stdio::null());
    let plugins = std::env::var_os("PRESENTER_GST_PLUGIN_PATH").map(PathBuf::from);
    presenter_media::configure_decoder(&mut cmd, plugins.as_deref())?;
    let mut child = cmd.spawn()?;
    let until = Instant::now() + Duration::from_secs(6);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => anyhow::bail!("Could not decode poster"),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(12)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("Poster decoder unavailable");
            }
        }
    }
    output.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    output
        .take(if full_size {
            40 * 1024 * 1024
        } else {
            1024 * 1024
        })
        .read_to_end(&mut bytes)?;
    Ok(image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.to_rgba8())
}
impl Posters {
    pub(crate) fn loading(&self) -> bool {
        !self.pending.is_empty()
    }
    fn drain(&mut self, ctx: &egui::Context) {
        let Some(queue) = &self.queue else { return };
        while let Ok(poster) = queue.completed.try_recv() {
            self.pending.remove(&poster.key);
            let mut texture = Texture::default();
            if let Some(pixels) = poster.pixels {
                texture.set(ctx, pixels);
            }
            self.cache.insert(
                poster.key,
                Cached {
                    texture,
                    modified: poster.modified,
                    last_checked: Instant::now(),
                    used: self.counter,
                },
            );
        }
        while self.cache.len() > MAX_ENTRIES {
            let key = self
                .cache
                .iter()
                .min_by_key(|(_, e)| e.used)
                .unwrap()
                .0
                .clone();
            self.cache.remove(&key);
        }
    }
    pub(crate) fn paint(&mut self, ui: &Ui, rect: Rect, asset: &MediaAsset, radius: f32) -> bool {
        if !ui.is_rect_visible(rect) || asset.kind == MediaKind::Audio {
            return false;
        }
        self.counter = self.counter.wrapping_add(1);
        self.drain(ui.ctx());
        let key = Key::from(asset);
        if let Some(cached) = self.cache.get_mut(&key) {
            cached.used = self.counter;
            if cached.last_checked.elapsed() >= Duration::from_secs(3) {
                cached.last_checked = Instant::now();
                if cached.modified != modified(&key.path) {
                    self.cache.remove(&key);
                }
            }
        }
        if let Some(cached) = self.cache.get(&key) {
            return cached.texture.paint(ui, rect, asset.presentation, radius);
        }
        if self.pending.len() < QUEUE && !self.pending.contains(&key) {
            let queue = self
                .queue
                .get_or_insert_with(|| Queue::start(ui.ctx().clone()));
            if queue.requests.try_send(key.clone()).is_ok() {
                self.pending.insert(key);
            }
        }
        false
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn poster_cache_tracks_source_time_independently_of_playback_speed() {
        use super::{Key, MediaAsset, MediaKind};
        let mut asset = MediaAsset {
            markers: Vec::new(),
            id: "video".into(),
            name: "Video".into(),
            path: "source.mp4".into(),
            kind: MediaKind::Video,
            looping: false,
            muted: true,
            presentation: Default::default(),
        };
        asset.presentation.in_ms = 1200;
        let start = Key::from(&asset);
        assert_eq!(start.video_ms, Some(1200));
        asset.presentation.rate_percent = 200;
        assert!(Key::from(&asset) == start);
        asset.presentation.poster_ms = Some(2400);
        assert_eq!(Key::from(&asset).video_ms, Some(2400));
        assert!(Key::from(&asset) != start);
        asset.presentation.poster_ms = Some(0);
        assert_eq!(Key::from(&asset).video_ms, Some(0));
        asset.presentation.poster_ms = None;
        assert!(Key::from(&asset) == start);
        asset.kind = MediaKind::Image;
        assert_eq!(Key::from(&asset).video_ms, None);
    }

    #[test]
    fn preview_size_is_bounded_and_bad_files_do_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("poster.png");
        image::RgbaImage::from_pixel(950, 900, image::Rgba([2, 4, 6, 255]))
            .save(&path)
            .unwrap();
        let preview = super::image_preview(&path).unwrap();
        assert_eq!(preview.height(), 270);
        assert!(preview.width() < 480);
        assert_eq!(preview.get_pixel(0, 0).0, [2, 4, 6, 255]);
        std::fs::write(&path, b"invalid").unwrap();
        assert!(super::image_preview(&path).is_err());
    }
}
