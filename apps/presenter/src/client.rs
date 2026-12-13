use presenter_core::*;
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Default, Clone)]
pub struct Connection {
    pub state: LiveState,
    pub connected: bool,
    pub error: Option<String>,
    pub command_error: Option<String>,
    pub preview: Option<Arc<image::RgbaImage>>,
    pub media_transport: presenter_media::transport::TransportStatus,
    pub automation: serde_json::Value,
    pub automation_status: serde_json::Value,
    pub catalog_busy: bool,
    pub automation_ready: bool,
}
impl Connection {
    pub fn can_control_automation(&self) -> bool {
        self.connected && self.automation_ready && !self.catalog_busy
    }
    pub fn can_edit_automation(&self) -> bool {
        self.can_control_automation()
            && self.automation_status["engine"]["running"] != true
            && self.automation_status["engine"]["paused"] != true
    }
}
pub enum Outgoing {
    Command(Box<Command>),
    Workspace(Workspace),
    PutJson {
        path: String,
        value: serde_json::Value,
    },
    Post {
        path: String,
    },
}
pub struct RuntimeClient {
    pub connection: Arc<Mutex<Connection>>,
    tx: mpsc::Sender<Outgoing>,
}
impl RuntimeClient {
    pub fn start(port: u16, instance_id: String, ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel::<Outgoing>();
        let connection = Arc::new(Mutex::new(Connection::default()));
        let shared = connection.clone();
        std::thread::spawn(move || {
            let base = format!("http://127.0.0.1:{port}");
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_millis(800)))
                .http_status_as_error(false)
                .build()
                .into();
            let mut last_poll = Instant::now() - Duration::from_secs(1);
            let mut last_preview = Instant::now() - Duration::from_secs(1);
            let mut trusted = false;
            let mut last_automation = Instant::now() - Duration::from_secs(2);
            loop {
                if !trusted {
                    trusted = check_peer(&agent, &base, &instance_id).is_ok();
                }
                match rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(outgoing) => {
                        let automation_request = matches!(&outgoing,
                            Outgoing::PutJson { path, .. } | Outgoing::Post { path }
                                if path.starts_with("/automation"));
                        let result: Result<(), String> = (|| {
                            if !trusted {
                                return Err(
                                    "The show process for this workspace is not connected".into()
                                );
                            }
                            match outgoing {
                                Outgoing::Command(command) => {
                                    let request = RuntimeRequest {
                                        protocol_version: PROTOCOL_VERSION,
                                        request_id: new_id(),
                                        command: *command,
                                    };
                                    let reply: RuntimeReply = agent
                                        .post(format!("{base}/command"))
                                        .send_json(&request)
                                        .map_err(|e| e.to_string())?
                                        .body_mut()
                                        .read_json()
                                        .map_err(|e| e.to_string())?;
                                    if !reply.accepted {
                                        return Err(reply
                                            .error
                                            .unwrap_or_else(|| "Command rejected".into()));
                                    }
                                    shared.lock().unwrap().state = reply.state;
                                }
                                Outgoing::Workspace(ws) => {
                                    let reply = agent
                                        .put(format!("{base}/workspace"))
                                        .send_json(&ws)
                                        .map_err(|e| e.to_string())?;
                                    successful(reply)?;
                                }
                                Outgoing::PutJson { path, value } => {
                                    let reply = agent
                                        .put(format!("{base}{path}"))
                                        .send_json(value)
                                        .map_err(|e| e.to_string())?;
                                    successful(reply)?;
                                    last_automation = Instant::now() - Duration::from_secs(2);
                                }
                                Outgoing::Post { path } => {
                                    let reply = agent
                                        .post(format!("{base}{path}"))
                                        .send_empty()
                                        .map_err(|e| e.to_string())?;
                                    successful(reply)?;
                                    last_automation = Instant::now() - Duration::from_secs(2);
                                }
                            }
                            Ok(())
                        })();
                        // Keep the controls locked until a fresh acknowledged state is loaded.
                        // Otherwise a stale idle snapshot can replace a just-started timeline.
                        if automation_request && trusted {
                            refresh_automation(&agent, &base, &shared);
                        }
                        let mut c = shared.lock().unwrap();
                        if automation_request {
                            c.catalog_busy = false;
                        }
                        c.command_error = result.err();
                        drop(c);
                        ctx.request_repaint();
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if last_poll.elapsed() >= Duration::from_millis(150) {
                    let result = if trusted {
                        agent
                            .get(format!("{base}/state"))
                            .call()
                            .and_then(|mut r| r.body_mut().read_json::<LiveState>())
                            .map_err(|e| e.to_string())
                    } else {
                        Err("Show process identity has not been verified".to_owned())
                    };
                    let mut c = shared.lock().unwrap();
                    match result {
                        Ok(state) => {
                            c.state = state;
                            c.connected = true;
                            c.error = None;
                        }
                        Err(e) => {
                            c.connected = false;
                            c.automation_ready = false;
                            c.error = Some(e);
                            trusted = false;
                        }
                    }
                    let has_media = c.state.media.is_some() && trusted;
                    if !has_media {
                        c.preview = None;
                    }
                    drop(c);
                    if trusted {
                        let status = agent
                            .get(format!("{base}/media/transport"))
                            .call()
                            .ok()
                            .filter(|r| r.status().is_success())
                            .and_then(|mut reply| {
                                reply
                                    .body_mut()
                                    .read_json::<presenter_media::transport::TransportStatus>()
                                    .ok()
                            })
                            .unwrap_or_default();
                        shared.lock().unwrap().media_transport = status;
                    } else {
                        shared.lock().unwrap().media_transport = Default::default();
                    }
                    last_poll = Instant::now();
                    ctx.request_repaint();
                    if has_media && last_preview.elapsed() >= Duration::from_millis(200) {
                        if let Ok(mut reply) = agent.get(format!("{base}/preview/frame")).call()
                            && let Ok(bytes) = reply.body_mut().read_to_vec()
                            && let Ok(image) = image::load_from_memory(&bytes)
                        {
                            shared.lock().unwrap().preview = Some(Arc::new(image.to_rgba8()));
                        }
                        last_preview = Instant::now();
                    }
                    if trusted && last_automation.elapsed() > Duration::from_secs(1) {
                        refresh_automation(&agent, &base, &shared);
                        last_automation = Instant::now();
                    }
                }
            }
        });
        Self { connection, tx }
    }
    pub fn command(&self, c: Command) {
        let _ = self.tx.send(Outgoing::Command(Box::new(c)));
    }
    pub fn workspace(&self, w: &Workspace) {
        let _ = self.tx.send(Outgoing::Workspace(w.clone()));
    }
    pub fn snapshot(&self) -> Connection {
        self.connection.lock().unwrap().clone()
    }
    pub fn put_json(&self, path: &str, value: serde_json::Value) {
        if path == "/automation" {
            let mut connection = self.connection.lock().unwrap();
            if !connection.can_edit_automation() {
                return;
            }
            connection.catalog_busy = true;
        }
        let _ = self.tx.send(Outgoing::PutJson {
            path: path.into(),
            value,
        });
    }
    pub fn post(&self, path: &str) {
        if path.starts_with("/automation") {
            let mut connection = self.connection.lock().unwrap();
            if !connection.can_control_automation() {
                return;
            }
            connection.catalog_busy = true;
        }
        let _ = self.tx.send(Outgoing::Post { path: path.into() });
    }
}
fn refresh_automation(agent: &ureq::Agent, base: &str, shared: &Mutex<Connection>) {
    let load = |path: &str| -> Result<serde_json::Value, String> {
        let mut reply = agent
            .get(format!("{base}{path}"))
            .call()
            .map_err(|e| e.to_string())?;
        if !reply.status().is_success() {
            return Err(format!("HTTP {}", reply.status()));
        }
        reply.body_mut().read_json().map_err(|e| e.to_string())
    };
    let catalog = load("/automation");
    let status = load("/automation/status");
    let mut c = shared.lock().unwrap();
    c.automation_ready = false;
    if let (Ok(catalog), Ok(status)) = (catalog, status)
        && catalog["macros"].is_array()
        && catalog["timelines"].is_array()
        && catalog["schedules"].is_array()
        && status["engine"]["running"].is_boolean()
        && status["engine"]["paused"].is_boolean()
    {
        c.automation = catalog;
        c.automation_status = status;
        c.automation_ready = true;
    }
}
fn successful(mut response: ureq::http::Response<ureq::Body>) -> Result<(), String> {
    if response.status().is_success() {
        return Ok(());
    }
    let code = response.status();
    let value = response
        .body_mut()
        .read_json::<serde_json::Value>()
        .unwrap_or_default();
    Err(value["error"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("HTTP {code}")))
}
pub fn instance_id(directory: &std::path::Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    directory
        .canonicalize()
        .unwrap_or_else(|_| directory.to_owned())
        .hash(&mut hash);
    format!("workspace-{:016x}", hash.finish())
}
fn check_peer(agent: &ureq::Agent, base: &str, expected: &str) -> Result<(), String> {
    let health: serde_json::Value = agent
        .get(format!("{base}/health"))
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    if health["service"] != "presenter-runtime" || health["instance_id"] != expected {
        return Err(
            "This port belongs to another service or workspace; use a different --port".into(),
        );
    }
    if health["protocol_version"] != PROTOCOL_VERSION {
        return Err("The running show process uses another version. Restart it after the event, or use a different --port for this build.".into());
    }
    Ok(())
}

pub fn ensure_runtime(port: u16, data_dir: &std::path::Path) -> Result<(), String> {
    let id = instance_id(data_dir);
    if std::net::TcpStream::connect_timeout(
        &format!("127.0.0.1:{port}").parse().unwrap(),
        Duration::from_millis(100),
    )
    .is_ok()
    {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(Duration::from_millis(300)))
            .build()
            .into();
        return check_peer(&agent, &format!("http://127.0.0.1:{port}"), &id);
    }
    let name = if cfg!(windows) {
        "presenter-runtime.exe"
    } else {
        "presenter-runtime"
    };
    let executable = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(name);
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("runtime.log"))
        .map_err(|e| e.to_string())?;
    let mut process = std::process::Command::new(&executable);
    process
        .arg("--port")
        .arg(port.to_string())
        .arg("--state-dir")
        .arg(data_dir.join("show-state"))
        .arg("--instance-id")
        .arg(id);
    if let Some(path) = std::env::var_os("PRESENTER_GST_PLUGIN_PATH") {
        process.arg("--gst-plugin-path").arg(path);
    }
    process
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|e| format!("{}: {e}", executable.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn client(connection: Connection) -> (RuntimeClient, mpsc::Receiver<Outgoing>) {
        let (tx, rx) = mpsc::channel();
        (
            RuntimeClient {
                connection: Arc::new(Mutex::new(connection)),
                tx,
            },
            rx,
        )
    }

    #[test]
    fn unloaded_or_disconnected_catalog_cannot_be_replaced() {
        let (client, rx) = client(Connection::default());
        client.put_json(
            "/automation",
            json!({"macros":[],"timelines":[],"schedules":[]}),
        );
        client.post("/automation/timelines/test/start");
        assert!(rx.try_recv().is_err());
        let mut snapshot = client.connection.lock().unwrap();
        snapshot.connected = true;
        assert!(!snapshot.can_control_automation());
        snapshot.automation_ready = true;
        assert!(snapshot.can_control_automation());
        snapshot.connected = false;
        assert!(!snapshot.can_edit_automation());
    }

    #[test]
    fn pending_start_blocks_stale_catalog_edits_until_fresh_status() {
        let (client, rx) = client(Connection {
            connected: true,
            automation_ready: true,
            automation_status: json!({"engine":{"running":false,"paused":false}}),
            ..Default::default()
        });
        client.post("/automation/timelines/test/start");
        assert!(matches!(rx.try_recv().unwrap(), Outgoing::Post { .. }));
        client.put_json(
            "/automation",
            json!({"macros":[],"timelines":[],"schedules":[]}),
        );
        assert!(rx.try_recv().is_err());
        let mut snapshot = client.connection.lock().unwrap();
        snapshot.automation_status = json!({"engine":{"running":true,"paused":false}});
        snapshot.catalog_busy = false;
        assert!(!snapshot.can_edit_automation());
        assert!(snapshot.can_control_automation());
        snapshot.automation_status = json!({"engine":{"running":false,"paused":true}});
        assert!(!snapshot.can_edit_automation());
    }
}
