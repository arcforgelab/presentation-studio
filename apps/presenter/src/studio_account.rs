//! A device grant is bound to an existing Ekkya login. Only the short public
//! code is shown. The browser never receives the polling credential.
use super::*;
use egui::{Color32, RichText, Ui};
use serde::Deserialize;
use serde_json::json;
use std::{path::PathBuf, time::Instant};

#[derive(Deserialize)]
struct User {
    name: String,
    organization: String,
    host: String,
    kind: String,
    expires: i64,
}
impl User {
    fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name.len() <= 512
            && self.organization.len() <= 512
            && matches!(self.kind.as_str(), "member" | "staff")
            && self.host.strip_suffix(".ekkya.ru").is_some_and(|name| {
                !name.is_empty()
                    && name.len() <= 63
                    && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
            && self.expires > chrono::Utc::now().timestamp_millis()
    }
}
#[derive(Deserialize)]
struct Start {
    code: String,
    device_code: String,
    expires_in: u64,
    interval: u64,
}
#[derive(Deserialize)]
struct Grant {
    token: String,
    user: User,
}
#[derive(Deserialize)]
struct Identity {
    user: User,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    Approved(Grant),
    Waiting { pending: bool },
}
struct Waiting {
    start: Start,
    deadline: Instant,
    next: Instant,
}
struct Signed {
    token: String,
    user: User,
    saved: bool,
    refresh: Instant,
}
enum Event {
    Code(Start),
    Pending,
    Login(Signed),
    Logout(bool),
    Empty,
}

fn valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|c| c.is_ascii_hexdigit())
}
fn entry() -> keyring::Result<keyring::Entry> {
    keyring::Entry::new("ru.ekkya.Studio", "studio.ekkya.ru")
}
fn remove_saved(flag: &std::path::Path) {
    let _ = std::fs::remove_file(flag);
    let _ = entry().and_then(|e| e.delete_credential());
}
fn check(token: String, saved: bool) -> Reply<Event> {
    if !valid_token(&token) {
        return Err(Failure::Expired);
    }
    let id: Identity = json("auth/session", Some(&token), None)?;
    if !id.user.valid() {
        return Err(Failure::Expired);
    }
    Ok(Event::Login(Signed {
        token,
        user: id.user,
        saved,
        refresh: Instant::now() + Duration::from_secs(300),
    }))
}
#[derive(Default)]
pub struct Account {
    flag: Option<PathBuf>,
    remember: bool,
    loaded: bool,
    pending: Option<Waiting>,
    user: Option<Signed>,
    job: Option<mpsc::Receiver<Reply<Event>>>,
    error: Option<Failure>,
    offline_logout: bool,
}
impl Account {
    pub fn new(dir: &std::path::Path, production: bool) -> Self {
        Self {
            flag: production.then(|| dir.join("studio-account-enabled")),
            ..Default::default()
        }
    }
    pub fn sidebar(&self, ru: bool) -> (&str, &str) {
        if let Some(active) = &self.user {
            return (&active.user.name, &active.user.organization);
        }
        if self.pending.is_some() {
            return (
                "Ekkya",
                if ru {
                    "Ожидаю подтверждение"
                } else {
                    "Awaiting approval"
                },
            );
        }
        if self.job.is_some() {
            return (
                "Ekkya",
                if ru {
                    "Подключение…"
                } else {
                    "Connecting…"
                },
            );
        }
        if ru {
            ("Войти", "Вышли из системы")
        } else {
            ("Sign in", "Signed out")
        }
    }
    pub fn sign_in(&mut self) {
        if self.job.is_some() || self.pending.is_some() || self.user.is_some() {
            return;
        }
        self.loaded = true;
        self.error = None;
        self.offline_logout = false;
        self.job = Some(background(|| {
            let start: Start = json("auth/device/start", None, Some(json!({"platform":OS})))?;
            if !valid_token(&start.device_code)
                || start.code.len() != 11
                || start.code.as_bytes()[5] != b'-'
                || !start
                    .code
                    .bytes()
                    .enumerate()
                    .all(|(i, c)| i == 5 || c.is_ascii_hexdigit())
            {
                return Err(Failure::Invalid);
            }
            Ok(Event::Code(start))
        }));
    }
    fn cancel(&mut self) {
        if let Some(p) = self.pending.take() {
            self.job = None;
            thread::spawn(move || {
                let _: Reply<serde_json::Value> = json(
                    "auth/device/cancel",
                    Some(&p.start.device_code),
                    Some(json!({})),
                );
            });
        }
        self.error = None;
    }
    fn logout(&mut self) {
        if let Some(user) = self.user.take() {
            let flag = self.flag.clone();
            self.error = None;
            self.job = Some(background(move || {
                if user.saved
                    && let Some(f) = flag
                {
                    remove_saved(&f);
                }
                let result: Reply<serde_json::Value> =
                    json("auth/logout", Some(&user.token), Some(json!({})));
                Ok(Event::Logout(
                    result.is_ok() || matches!(result, Err(Failure::Expired)),
                ))
            }));
        }
    }
    fn restore(&mut self) {
        self.loaded = true;
        if let Some(f) = self.flag.clone().filter(|f| f.is_file()) {
            self.remember = true;
            self.job = Some(background(move || {
                let token = match entry().and_then(|e| e.get_password()) {
                    Ok(token) => token,
                    Err(keyring::Error::NoEntry) => {
                        let _ = std::fs::remove_file(f);
                        return Ok(Event::Empty);
                    }
                    Err(_) => return Err(Failure::Storage),
                };
                check(token, true)
            }));
        }
    }
    pub fn tick(&mut self) {
        if !self.loaded {
            self.restore();
        }
        let now = Instant::now();
        if let Some(job) = &self.job {
            let result = match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(Failure::Network),
                Ok(event) => event,
            };
            self.job = None;
            match result {
                Ok(Event::Code(start)) => {
                    self.pending = Some(Waiting {
                        deadline: now + Duration::from_secs(start.expires_in.min(600)),
                        next: now + Duration::from_secs(start.interval.clamp(2, 15)),
                        start,
                    });
                    let _ = open::that_detached(format!("{SITE}/connect/#device"));
                }
                Ok(Event::Login(mut user)) => {
                    // An in-flight poll may complete after Cancel. Only the UI
                    // consuming the still active grant may persist a token.
                    let first = self.pending.take().is_some();
                    if first
                        && self.remember
                        && let Some(path) = self.flag.clone()
                    {
                        self.job = Some(background(move || {
                            if entry().and_then(|e| e.set_password(&user.token)).is_ok() {
                                user.saved = presenter_store::atomic_write(&path, b"1").is_ok();
                                if !user.saved {
                                    remove_saved(&path);
                                }
                            }
                            Ok(Event::Login(user))
                        }));
                        return;
                    }
                    self.user = Some(user);
                    self.error = None;
                }
                Ok(Event::Pending) => {
                    self.error = None;
                }
                Ok(Event::Logout(confirmed)) => {
                    self.offline_logout = !confirmed;
                }
                Ok(Event::Empty) => {}
                Err(Failure::Expired) => {
                    if self.pending.is_none()
                        && let Some(f) = self.flag.clone().filter(|f| f.is_file())
                    {
                        thread::spawn(move || remove_saved(&f));
                    }
                    self.pending = None;
                    self.user = None;
                    self.error = Some(Failure::Expired);
                }
                Err(e) => {
                    self.error = Some(e);
                    if let Some(wait) = &mut self.pending {
                        wait.next = now + Duration::from_secs(6);
                    }
                    if let Some(user) = &mut self.user {
                        user.refresh = now + Duration::from_secs(60);
                    }
                }
            }
        }
        if let Some(wait) = &mut self.pending {
            if now >= wait.deadline {
                self.pending = None;
                self.error = Some(Failure::Expired);
                return;
            }
            if now >= wait.next {
                wait.next = now + Duration::from_secs(wait.start.interval.clamp(2, 15));
                let key = wait.start.device_code.clone();
                self.job = Some(background(move || {
                    match json::<Answer>("auth/device/token", Some(&key), Some(json!({})))? {
                        Answer::Approved(Grant { token, user })
                            if valid_token(&token) && user.valid() =>
                        {
                            Ok(Event::Login(Signed {
                                user,
                                token,
                                saved: false,
                                refresh: Instant::now() + Duration::from_secs(300),
                            }))
                        }
                        Answer::Waiting { pending: true } => Ok(Event::Pending),
                        _ => Err(Failure::Invalid),
                    }
                }));
            }
        } else if let Some(user) = &self.user {
            if user.user.expires <= chrono::Utc::now().timestamp_millis() {
                self.logout();
            } else if now >= user.refresh {
                let token = user.token.clone();
                let saved = user.saved;
                self.job = Some(background(move || check(token, saved)));
            }
        }
    }
    pub fn panel(&mut self, ui: &mut Ui, ru: bool) {
        let tr = |en, rus| if ru { rus } else { en };
        ui.vertical_centered(|ui| {
            if let Some(signed) = &self.user {
                ui.label(RichText::new(&signed.user.name).strong().size(16.));
                ui.label(format!(
                    "{}  ·  {}",
                    signed.user.organization, signed.user.host
                ));
                ui.add_space(6.);
                if ui
                    .button(tr(
                        "Manage access in Ekkya ↗",
                        "Управление доступом в Ekkya ↗",
                    ))
                    .clicked()
                {
                    let _ = open::that_detached(format!(
                        "https://{}/api/v1/studio/connect{}",
                        signed.user.host,
                        if signed.user.kind == "member" {
                            "#member"
                        } else {
                            ""
                        }
                    ));
                }
                if ui
                    .add_enabled(
                        self.job.is_none(),
                        egui::Button::new(tr("Sign out", "Выйти из Studio")),
                    )
                    .clicked()
                {
                    self.logout();
                }
                if self.user.as_ref().is_some_and(|u| !u.saved) {
                    ui.small(tr(
                        "Signed in for this session only.",
                        "Вход действует до закрытия программы.",
                    ));
                }
            } else if let Some(wait) = &self.pending {
                ui.label(tr(
                    "Enter this code on Ekkya",
                    "Введите этот код на странице Ekkya",
                ));
                if ui
                    .button(RichText::new(&wait.start.code).size(20.).monospace())
                    .on_hover_text(tr("Copy code", "Скопировать код"))
                    .clicked()
                {
                    ui.ctx().copy_text(wait.start.code.clone());
                }
                let left = wait
                    .deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs();
                ui.small(format!(
                    "{} {}:{:02}",
                    tr("Expires in", "Осталось"),
                    left / 60,
                    left % 60
                ));
                if ui.button(tr("Open Ekkya ↗", "Открыть Ekkya ↗")).clicked() {
                    let _ = open::that_detached(format!("{SITE}/connect/#device"));
                }
                if ui.button(tr("Cancel", "Отмена")).clicked() {
                    self.cancel();
                }
            } else if self.job.is_some() {
                ui.spinner();
            } else {
                if self.flag.is_some() {
                    ui.checkbox(
                        &mut self.remember,
                        tr("Remember on this computer", "Запомнить на этом компьютере"),
                    );
                }
                if ui
                    .button(tr("Sign in with Ekkya ↗", "Войти через Ekkya ↗"))
                    .clicked()
                {
                    self.sign_in();
                }
                if self.flag.as_ref().is_some_and(|p| p.is_file()) {
                    if ui
                        .button(tr("Retry saved session", "Проверить сохранённый вход"))
                        .clicked()
                    {
                        self.restore();
                    }
                    if ui
                        .button(tr("Forget on this computer", "Забыть на этом компьютере"))
                        .clicked()
                        && let Some(f) = self.flag.clone()
                    {
                        thread::spawn(move || remove_saved(&f));
                        self.error = None;
                    }
                }
            }
            if let Some(error) = &self.error {
                let label = if *error == Failure::Storage {
                    tr(
                        "The system keychain is unavailable.",
                        "Не удалось открыть системное хранилище паролей.",
                    )
                } else {
                    error.label(ru)
                };
                ui.colored_label(Color32::LIGHT_YELLOW, label);
            }
            if self.offline_logout {
                ui.label(tr(
                    "Signed out locally. Revoke the connection in Ekkya when online.",
                    "Вход удалён с компьютера. Завершите сеанс в Ekkya, когда появится связь.",
                ));
            }
        });
    }
}
