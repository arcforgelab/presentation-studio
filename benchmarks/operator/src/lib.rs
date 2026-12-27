//! Framework-independent benchmark. One producer polls the same local native
//! show at 10 Hz or 60 Hz. Keep just the last decoded preview, never a backlog.
use image::RgbaImage;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
pub const W: f32 = 1500.;
pub const H: f32 = 880.;
pub const CARDS: usize = 20;
pub fn fast() -> bool {
    static FAST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FAST.get_or_init(|| std::env::var("BENCH_HZ").is_ok_and(|s| s == "60"))
}
pub fn period() -> Duration {
    if fast() {
        Duration::from_nanos(16_666_667)
    } else {
        Duration::from_millis(100)
    }
}
pub const LABELS: [&str; 6] = [
    "Показ",
    "Редактирование",
    "Разбивка",
    "Библия",
    "Зрительный зал",
    "Сцена",
];
pub const CLIPS: [&str; 6] = ["Орбита", "Рассвет", "Волна", "Сияние", "Вершина", "Пламя"];
pub fn caption(i: usize) -> String {
    format!("{:02}    {}", i + 1, CLIPS[i % 6])
}
pub fn position(i: usize) -> (f32, f32) {
    (196. + (i % 4) as f32 * 205., 84. + (i / 4) as f32 * 148.)
}
pub fn assets() -> Vec<RgbaImage> {
    ["orbit", "daybreak", "tide", "aurora", "summit", "ember"]
        .map(|name| {
            let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/presenter/assets/samples")
                .join(format!("{name}.jpg"));
            image::open(p).unwrap().thumbnail(192, 108).to_rgba8()
        })
        .into()
}
#[derive(Default)]
struct Latest {
    preview: Option<RgbaImage>,
    frames: u64,
    requests: u64,
    errors: u64,
}
pub struct Scene {
    latest: Arc<Mutex<Latest>>,
    start: Instant,
    frames: u64,
    uploads: u64,
    report_at: Instant,
}
impl Scene {
    pub fn start() -> Self {
        let port = std::env::var("BENCH_PORT").unwrap().parse::<u16>().unwrap();
        let owner = std::env::var("BENCH_INSTANCE").unwrap();
        let latest = Arc::new(Mutex::new(Latest::default()));
        let dest = latest.clone();
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_millis(800)))
                .build()
                .into();
            let base = format!("http://127.0.0.1:{port}");
            let health: serde_json::Value = agent
                .get(format!("{base}/health"))
                .call()
                .unwrap()
                .body_mut()
                .read_json()
                .unwrap();
            assert_eq!(health["instance_id"], owner);
            let raw = std::env::var_os("BENCH_RAW").is_some();
            let mut last_tag = None::<String>;
            let mut next = Instant::now();
            loop {
                let data = (|| -> Option<Option<RgbaImage>> {
                    if !raw {
                        let state = agent
                            .get(format!("{base}/state"))
                            .call()
                            .ok()?
                            .body_mut()
                            .read_json::<serde_json::Value>()
                            .ok()?;
                        if state["media"].is_null() {
                            return Some(None);
                        }
                    } else if std::env::var_os("BENCH_IDLE").is_some() {
                        return Some(None);
                    }
                    let mut req = agent.get(format!("{base}/preview/frame"));
                    if raw {
                        req = req.header("Accept", "application/x-ekkya-rgba");
                        if let Some(tag) = &last_tag {
                            req = req.header("If-None-Match", tag);
                        }
                    }
                    let mut response = req.call().ok()?;
                    if response.status() == 304 {
                        return Some(None);
                    }
                    let tag = response
                        .headers()
                        .get("ETag")
                        .and_then(|s| s.to_str().ok())
                        .map(str::to_owned);
                    let bytes = response
                        .body_mut()
                        .with_config()
                        .limit(4 * 1024 * 1024)
                        .read_to_vec()
                        .ok()?;
                    let image = if raw {
                        RgbaImage::from_raw(640, 360, bytes)?
                    } else {
                        image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                            .ok()?
                            .into_rgba8()
                    };
                    last_tag = tag;
                    Some(Some(image))
                })();
                {
                    let mut slot = dest.lock().unwrap();
                    slot.requests += 1;
                    match data {
                        Some(Some(image)) => {
                            slot.preview = Some(image);
                            slot.frames += 1;
                        }
                        Some(None) => {}
                        None => slot.errors += 1,
                    }
                }
                next += period();
                if next < Instant::now() {
                    next = Instant::now();
                }
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        });
        Self {
            latest,
            start: Instant::now(),
            report_at: Instant::now(),
            frames: 0,
            uploads: 0,
        }
    }
    pub fn tick(&mut self, w: f32, h: f32) -> (usize, Option<RgbaImage>, f32) {
        self.frames += 1;
        let mut data = self.latest.lock().unwrap();
        let next = data.preview.take();
        if next.is_some() {
            self.uploads += 1;
        }
        if self.frames == 1 || self.report_at.elapsed() >= Duration::from_millis(900) {
            println!(
                "{}",
                serde_json::json!({"elapsed":self.start.elapsed().as_secs_f32(),"frames":self.frames,"requests":data.requests,
                "downloaded":data.frames,"uploads":self.uploads,"errors":data.errors,"width":w,"height":h,"cards":CARDS})
            );
            self.report_at = Instant::now();
        }
        (
            (self.start.elapsed().as_secs() as usize) % CARDS,
            next,
            self.start.elapsed().as_secs_f32().fract() * 448.,
        )
    }
}
