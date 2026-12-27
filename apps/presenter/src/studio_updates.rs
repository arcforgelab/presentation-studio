//! Verify the signed catalog before accepting an OS-specific installer. The
//! downloader never opens an executable or changes the running installation.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ring::{digest, signature};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

const SIGNER: &[u8; 32] = include_bytes!("../assets/release-public.bin");
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Package {
    platform: String,
    file: String,
    url: String,
    bytes: u64,
    sha256: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Release {
    product: String,
    version: String,
    channel: String,
    packages: Vec<Package>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed {
    release: Release,
    signature: String,
}
struct Offer {
    version: String,
    newer: bool,
    package: Package,
}
fn version(s: &str) -> Reply<[u32; 3]> {
    let mut parts = s.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next().ok_or(Failure::Invalid)?;
        if part.is_empty()
            || part.len() > 6
            || !part.bytes().all(|b| b.is_ascii_digit())
            || part.len() > 1 && part.starts_with('0')
        {
            return Err(Failure::Invalid);
        }
        *n = part.parse().map_err(|_| Failure::Invalid)?;
    }
    if parts.next().is_some() {
        return Err(Failure::Invalid);
    }
    Ok(result)
}
fn platform_file(os: &str) -> Reply<&'static str> {
    match (os, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("Linux-x86_64.run"),
        ("windows", "x86_64") => Ok("Windows-x64.exe"),
        ("macos", "aarch64" | "x86_64") => Ok("macOS-Universal.dmg"),
        _ => Err(Failure::Invalid),
    }
}
fn verify(signed: Signed, key: &[u8], channel: &str, current: &str) -> Reply<Offer> {
    let release = signed.release;
    let payload = serde_json::to_vec(&release).map_err(|_| Failure::Invalid)?;
    let sig = STANDARD
        .decode(&signed.signature)
        .map_err(|_| Failure::Invalid)?;
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(&payload, &sig)
        .map_err(|_| Failure::Invalid)?;
    if release.product != "ru.ekkya.Studio" || release.channel != channel {
        return Err(Failure::Invalid);
    }
    let newer = version(&release.version)? > version(current)?;
    let mut available = release.packages.into_iter().filter(|p| p.platform == OS);
    let package = available.next().ok_or(Failure::Invalid)?;
    let filename = format!("Ekkya-Studio-{}-{}", release.version, platform_file(OS)?);
    if available.next().is_some()
        || package.file != filename
        || package.url
            != format!(
                "{SITE}/api/v1/updates/download/{}/{filename}",
                release.version
            )
        || !(1..=2_147_483_648).contains(&package.bytes)
        || package.sha256.len() != 64
        || !package.sha256.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(Failure::Invalid);
    }
    Ok(Offer {
        version: release.version,
        newer,
        package,
    })
}
fn check(beta: bool) -> Reply<Offer> {
    let (path, channel) = if beta {
        ("updates/beta.json", "beta")
    } else {
        ("updates/latest.json", "stable")
    };
    verify(json(path, None, None)?, SIGNER, channel, VERSION)
}
#[derive(Default)]
struct Progress {
    bytes: AtomicU64,
    cancel: AtomicBool,
}
fn save_verified(
    mut stream: impl Read,
    file: &Package,
    destination: &Path,
    progress: &Progress,
) -> Reply<PathBuf> {
    let parent = destination.parent().ok_or(Failure::Storage)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|_| Failure::Storage)?;
    let mut digest = digest::Context::new(&digest::SHA256);
    let mut buf = vec![0; 128 * 1024];
    let mut count = 0;
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        let n = stream.read(&mut buf).map_err(|_| Failure::Network)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > file.bytes {
            return Err(Failure::Invalid);
        }
        tmp.write_all(&buf[..n]).map_err(|_| Failure::Storage)?;
        digest.update(&buf[..n]);
        progress.bytes.store(count, Ordering::Relaxed);
    }
    let actual = digest
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if count != file.bytes || actual != file.sha256 {
        return Err(Failure::Invalid);
    }
    if progress.cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o700))
            .map_err(|_| Failure::Storage)?;
    }
    tmp.as_file().sync_all().map_err(|_| Failure::Storage)?;
    tmp.persist_noclobber(destination)
        .map_err(|_| Failure::Storage)?;
    Ok(destination.to_owned())
}
fn download(package: Package, destination: PathBuf, progress: Arc<Progress>) -> Reply<PathBuf> {
    let response = agent(true)
        .get(&package.url)
        .call()
        .map_err(|_| Failure::Network)?;
    if response.status() != 200 {
        return Err(Failure::Network);
    }
    let reader = response.into_body().into_reader();
    save_verified(reader, &package, &destination, &progress)
}
#[derive(Default)]
pub struct Updates {
    started: bool,
    manual: bool,
    beta: bool,
    task: Option<mpsc::Receiver<Reply<Offer>>>,
    saving: Option<mpsc::Receiver<Reply<PathBuf>>>,
    progress: Arc<Progress>,
    offer: Option<Offer>,
    saved: Option<PathBuf>,
    error: Option<Failure>,
}
impl Updates {
    fn start(&mut self, beta: bool) {
        if self.saving.is_some() || self.task.is_some() {
            return;
        }
        self.started = true;
        self.offer = None;
        self.saved = None;
        self.error = None;
        self.beta = beta;
        self.task = Some(background(move || check(beta)));
    }
    pub fn tick(&mut self, manual: bool, automatic: bool, beta: bool) -> Option<String> {
        if (manual && !self.manual || automatic && !self.started) && self.saving.is_none() {
            self.start(beta);
        }
        self.manual = manual;
        if let Some(job) = &self.saving {
            match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Ok(Ok(path)) => self.saved = Some(path),
                Ok(Err(e)) => self.error = Some(e),
                _ => self.error = Some(Failure::Network),
            }
            self.saving = None;
        }
        if let Some(job) = &self.task {
            match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Ok(Ok(offer)) => self.offer = Some(offer),
                Ok(Err(e)) => self.error = Some(e),
                _ => self.error = Some(Failure::Network),
            }
            self.task = None;
            if !manual
                && automatic
                && let Some(offer) = self.offer.as_ref().filter(|o| o.newer)
            {
                return Some(offer.version.clone());
            }
        }
        None
    }
    pub fn show(&mut self, ui: &mut egui::Ui, ru: bool, beta: bool) -> bool {
        let tr = |en, rus| if ru { rus } else { en };
        let mut done = false;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(40.), egui::Sense::hover());
            crate::brand::mark(ui, rect, None);
            ui.vertical(|ui| {
                ui.heading("Ekkya Studio");
                ui.weak(format!(
                    "{} {VERSION}  ·  studio.ekkya.ru",
                    tr("Installed", "Установлено")
                ));
            });
        });
        ui.add_space(9.);
        if self.task.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Checking for updates…", "Проверяю обновления…"));
            });
        } else if let Some(path) = &self.saved {
            ui.label(tr(
                "Installer verified. Stop the show and close Studio before installing.",
                "Установщик проверен. Перед установкой остановите показ и закройте Studio.",
            ));
            ui.add(egui::Label::new(path.display().to_string()).truncate())
                .on_hover_text(path.display().to_string());
            if ui.button(tr("Show folder", "Открыть папку")).clicked()
                && let Some(parent) = path.parent()
            {
                let _ = open::that_detached(parent);
            }
        } else if let Some(offer) = &self.offer {
            let label = if offer.newer {
                tr("Update available", "Доступно обновление")
            } else {
                tr("No newer release", "У вас актуальная версия")
            };
            ui.strong(format!(
                "{}  ·  {}  ·  {:.1} {}",
                label,
                offer.version,
                offer.package.bytes as f64 / 1048576.,
                tr("MiB", "МиБ")
            ));
            if self.saving.is_some() {
                let count = self.progress.bytes.load(Ordering::Relaxed);
                let pct = count as f32 / offer.package.bytes as f32;
                ui.add(egui::ProgressBar::new(pct).show_percentage());
                if ui
                    .button(tr("Cancel download", "Отменить загрузку"))
                    .clicked()
                {
                    self.progress.cancel.store(true, Ordering::Relaxed);
                }
            } else if offer.newer || offer.version == VERSION {
                let label = if offer.newer {
                    tr("Download update…", "Скачать обновление…")
                } else {
                    tr("Download installer…", "Скачать установщик…")
                };
                if ui.button(label).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&offer.package.file)
                        .save_file()
                {
                    self.error = None;
                    if path.exists() {
                        self.error = Some(Failure::Storage);
                    } else {
                        let package = offer.package.clone();
                        self.progress = Arc::new(Progress::default());
                        let progress = self.progress.clone();
                        self.saving = Some(background(move || download(package, path, progress)));
                    }
                }
            }
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_YELLOW, error.label(ru));
        }
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            if self.saving.is_none()
                && self.task.is_none()
                && ui.button(tr("Check again", "Проверить снова")).clicked()
            {
                self.start(beta);
            }
            if ui
                .button(tr("All platforms ↗", "Все платформы ↗"))
                .clicked()
            {
                let _ = open::that_detached(format!("{SITE}/#download"));
            }
            done = ui.button(tr("Close", "Закрыть")).clicked();
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{rand, signature::KeyPair};
    fn example(bytes: &[u8]) -> Package {
        let file = format!("Ekkya-Studio-0.2.17-{}", platform_file(OS).unwrap());
        Package {
            platform: OS.into(),
            url: format!("{SITE}/api/v1/updates/download/0.2.17/{file}"),
            file,
            bytes: bytes.len() as u64,
            sha256: digest::digest(&digest::SHA256, bytes)
                .as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        }
    }
    #[test]
    fn only_signed_matching_releases_are_offered() {
        let pair = signature::Ed25519KeyPair::generate_pkcs8(&rand::SystemRandom::new()).unwrap();
        let key = signature::Ed25519KeyPair::from_pkcs8(pair.as_ref()).unwrap();
        let mut release = Release {
            product: "ru.ekkya.Studio".into(),
            version: "0.2.17".into(),
            channel: "stable".into(),
            packages: vec![example(b"abc")],
        };
        let signed =
            |r: &Release| STANDARD.encode(key.sign(&serde_json::to_vec(r).unwrap()).as_ref());
        let check = |s| verify(s, key.public_key().as_ref(), "stable", "0.2.9");
        let good = signed(&release);
        let raw = serde_json::to_vec(&release).unwrap();
        assert!(
            check(Signed {
                release: serde_json::from_slice(&raw).unwrap(),
                signature: good.clone()
            })
            .unwrap()
            .newer
        );
        release.packages[0].url = "https://example.org/installer.exe".into();
        let wrong = signed(&release);
        assert!(
            check(Signed {
                release,
                signature: wrong
            })
            .is_err()
        );
        let mut changed: Release = serde_json::from_slice(&raw).unwrap();
        changed.packages[0].bytes += 1;
        assert!(
            check(Signed {
                release: changed,
                signature: good
            })
            .is_err()
        );
        assert!(version("0.2.17").unwrap() > version("0.2.9").unwrap());
        for v in ["0.2", "2.1.0.0", "0.2.-1", "0.2.01", "2.3.4?"] {
            assert!(version(v).is_err());
        }
    }
    #[test]
    fn partial_mismatched_or_cancelled_download_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("package");
        let file = example(b"abc");
        let progress = Progress::default();
        for data in [b"ab".as_slice(), b"abd", b"abcd"] {
            assert!(save_verified(data, &file, &out, &progress).is_err());
            assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        }
        progress.cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            save_verified(b"abc".as_slice(), &file, &out, &progress),
            Err(Failure::Cancelled)
        );
        progress.cancel.store(false, Ordering::Relaxed);
        save_verified(b"abc".as_slice(), &file, &out, &progress).unwrap();
        assert!(save_verified(b"xyz".as_slice(), &example(b"xyz"), &out, &progress).is_err());
        assert_eq!(std::fs::read(out).unwrap(), b"abc");
    }
    #[test]
    #[ignore = "manual check after publishing all three release files"]
    fn verify_published_installer() {
        let result = check(false).unwrap();
        assert_eq!(result.version, VERSION);
        let target = tempfile::tempdir().unwrap();
        let path = target.path().join(&result.package.file);
        let count = result.package.bytes;
        let output = download(result.package, path, Default::default()).unwrap();
        assert_eq!(output.metadata().unwrap().len(), count);
        assert!(check(true).is_ok());
    }
}
