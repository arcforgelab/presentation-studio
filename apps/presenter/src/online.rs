//! Only explicit user actions and the optional startup update check reach this
//! host. Neither client is in the render process or on the operator's UI thread.
use serde::de::DeserializeOwned;
use std::{sync::mpsc, thread, time::Duration};

#[path = "studio_account.rs"]
pub mod account;
#[path = "studio_updates.rs"]
pub mod updates;
pub const SITE: &str = "https://studio.ekkya.ru";
pub const FEATURES: &str = "https://studio.ekkya.ru/features/";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const OS: &str = std::env::consts::OS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    Network,
    Expired,
    Invalid,
    Storage,
    Cancelled,
    Limited,
}
impl Failure {
    pub fn label(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::Network, true) => "Нет связи с Ekkya. Проверьте интернет и повторите попытку.",
            (Self::Network, false) => "Cannot reach Ekkya. Check your connection and try again.",
            (Self::Expired, true) => "Сеанс или код истёк. Войдите снова.",
            (Self::Expired, false) => "This session or code expired. Sign in again.",
            (Self::Invalid, true) => "Не удалось проверить данные сервера. Повторите позже.",
            (Self::Invalid, false) => "The server response could not be verified. Try again later.",
            (Self::Storage, true) => {
                "Не удалось сохранить файл. Проверьте место и права на запись."
            }
            (Self::Storage, false) => {
                "Could not save the file. Check storage and write permissions."
            }
            (Self::Limited, true) => "Слишком много попыток. Повторите позже.",
            (Self::Limited, false) => "Too many requests. Please try again later.",
            (Self::Cancelled, true) => "Загрузка отменена.",
            (Self::Cancelled, false) => "Download cancelled.",
        }
    }
}
pub type Reply<T> = Result<T, Failure>;
pub fn background<T: Send + 'static>(
    action: impl FnOnce() -> Reply<T> + Send + 'static,
) -> mpsc::Receiver<Reply<T>> {
    let (send, recv) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(action());
    });
    recv
}
pub fn agent(file: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_recv_body(Some(Duration::from_secs(if file { 90 } else { 10 })))
        .timeout_global(Some(Duration::from_secs(if file { 3600 } else { 16 })))
        .build()
        .into()
}
pub fn json<T: DeserializeOwned>(
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> Reply<T> {
    let agent = agent(false);
    let url = format!("{SITE}/api/v1/{path}");
    let mut response = if let Some(data) = body {
        let mut req = agent.post(&url).header("X-Ekkya-Studio", "1");
        if let Some(t) = token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        req.send_json(data)
    } else {
        let mut req = agent.get(&url).header("X-Ekkya-Studio", "1");
        if let Some(t) = token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        req.call()
    }
    .map_err(|_| Failure::Network)?;
    match response.status().as_u16() {
        200 | 202 => {}
        401 | 403 | 410 => return Err(Failure::Expired),
        429 => return Err(Failure::Limited),
        _ => return Err(Failure::Network),
    }
    response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_json()
        .map_err(|_| Failure::Invalid)
}
