//! The operator watches one loopback show for this workspace. It never adopts a
//! different instance, replays a missed cue or kills an output when the UI closes.
use std::{
    fs::OpenOptions,
    io::{ErrorKind, Write},
    net::{Ipv4Addr, TcpListener},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct ShowSupervisor {
    child: Option<mpsc::Receiver<std::io::Result<std::process::ExitStatus>>>,
    next_attempt: Option<Instant>,
    failures: u32,
    healthy_since: Option<Instant>,
    first_attempt: Option<Instant>,
    pub(crate) last_error: Option<String>,
    pub(crate) connected_once: bool,
    pub(crate) paused: bool,
}

impl ShowSupervisor {
    pub(crate) fn manage(&mut self, port: u16, dir: &Path, connected: bool, now: Instant) {
        if let Some(waiter) = &self.child {
            match waiter.try_recv() {
                Ok(result) => {
                    self.child = None;
                    let status = match result {
                        Ok(status) => format!("Show process exited ({status})"),
                        Err(error) => format!("Show process wait failed: {error}"),
                    };
                    if !self.paused {
                        self.last_error = Some(status);
                        self.schedule_retry(now);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.child = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.paused {
            return;
        }
        if connected {
            let since = self.healthy_since.get_or_insert(now);
            self.connected_once = true;
            self.first_attempt = None;
            self.last_error = None;
            if now.duration_since(*since) >= Duration::from_secs(8) {
                self.failures = 0;
            }
            self.next_attempt = Some(now + Duration::from_millis(450));
            return;
        }
        self.healthy_since = None;
        if self.child.is_some() || self.next_attempt.is_some_and(|next| now < next) {
            return;
        }
        // A bounded retry burst handles application errors, missing plugins or
        // invalid state without continually respawning a broken executable.
        if self.failures >= 5 {
            return;
        }
        self.launch(port, dir, now);
    }
    fn schedule_retry(&mut self, now: Instant) {
        let delay = Duration::from_millis(400 * (1 << self.failures.min(4)));
        self.failures = self.failures.saturating_add(1);
        self.next_attempt = Some(now + delay);
    }
    pub(crate) fn retry(&mut self) {
        self.paused = false;
        self.failures = 0;
        self.next_attempt = None;
        self.first_attempt = Some(Instant::now());
        self.last_error = None;
    }
    pub(crate) fn starting(&self) -> bool {
        !self.paused
            && !self.exhausted()
            && self.last_error.is_none()
            && self
                .first_attempt
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }
    pub(crate) fn exhausted(&self) -> bool {
        self.failures >= 5 && self.child.is_none()
    }
    fn launch(&mut self, port: u16, dir: &Path, now: Instant) {
        if port == 0 {
            return;
        }
        self.first_attempt.get_or_insert(now);
        // Windows can take much longer than a UI frame to reject a connection
        // to an unused port. Probe the actual loopback bind synchronously
        // instead. Release it before spawning, the runtime's bind is final.
        match probe_port(port) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                // Only the background client may adopt an existing show,
                // after checking workspace identity and protocol version.
                self.next_attempt = Some(now + Duration::from_secs(2));
                return;
            }
            Err(error) => {
                self.failed_launch(dir, format!("127.0.0.1:{port} — {error}"), now);
                return;
            }
        }
        match spawn_runtime(port, dir) {
            Ok(child) => {
                self.child = Some(reap(child, dir));
                self.next_attempt = Some(now + Duration::from_secs(2));
            }
            Err(error) => {
                self.failed_launch(dir, format!("presenter-runtime — {error}"), now);
            }
        }
    }

    fn failed_launch(&mut self, dir: &Path, reason: String, now: Instant) {
        if let Ok(mut log) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("runtime.log"))
        {
            let _ = writeln!(log, "{} {reason}", chrono::Local::now().to_rfc3339());
        }
        self.last_error = Some(reason);
        self.schedule_retry(now);
    }
}

fn probe_port(port: u16) -> std::io::Result<()> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map(drop)
}

fn spawn_runtime(port: u16, dir: &Path) -> std::io::Result<Child> {
    let executable = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "presenter-runtime.exe"
    } else {
        "presenter-runtime"
    });
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("runtime.log"))?;
    let _ = writeln!(
        file,
        "{} starting show on 127.0.0.1:{port}",
        chrono::Local::now().to_rfc3339()
    );
    let mut command = Command::new(&executable);
    command
        .arg("--port")
        .arg(port.to_string())
        .arg("--state-dir")
        .arg(dir.join("show-state"))
        .arg("--instance-id")
        .arg(super::client::instance_id(dir))
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file);
    if let Some(path) = std::env::var_os("PRESENTER_GST_PLUGIN_PATH") {
        command.arg("--gst-plugin-path").arg(path);
    }
    command.spawn()
}

fn reap(mut child: Child, dir: &Path) -> mpsc::Receiver<std::io::Result<std::process::ExitStatus>> {
    let log = dir.join("runtime.log");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let pid = child.id();
        let result = child.wait();
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log) {
            let _ = writeln!(
                file,
                "{} show PID {pid} ended: {result:?}",
                chrono::Local::now().to_rfc3339()
            );
        }
        let _ = tx.send(result);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_releases_the_port_and_never_opens_a_connection_to_the_listener() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        assert_eq!(probe_port(port).unwrap_err().kind(), ErrorKind::AddrInUse);
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        drop(listener);
        probe_port(port).unwrap();
        let _runtime = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    }

    #[test]
    fn failed_launch_is_logged_and_retry_does_not_duplicate_a_pending_show() {
        let dir = tempfile::tempdir().unwrap();
        let mut supervisor = ShowSupervisor::default();
        let now = Instant::now();
        supervisor.failed_launch(dir.path(), "missing program".to_owned(), now);
        assert!(!supervisor.starting());
        let log = dir.path().join("runtime.log");
        let before = std::fs::read_to_string(&log).unwrap();
        assert!(before.contains("missing program"));
        let (_tx, rx) = mpsc::channel();
        supervisor.child = Some(rx);
        supervisor.retry();
        assert!(supervisor.starting());
        supervisor.manage(0, dir.path(), false, now);
        assert!(supervisor.child.is_some());
        assert_eq!(std::fs::read_to_string(&log).unwrap(), before);
    }

    #[test]
    fn retries_are_bounded_and_an_explicit_retry_can_recover() {
        let mut supervisor = ShowSupervisor::default();
        let now = Instant::now();
        for _ in 0..5 {
            supervisor.schedule_retry(now);
        }
        assert!(supervisor.exhausted());
        supervisor.retry();
        assert!(!supervisor.exhausted());
        supervisor.manage(0, Path::new("."), true, now);
        assert!(supervisor.connected_once);
        assert!(supervisor.next_attempt.unwrap() > now);
    }
    #[test]
    fn occupied_port_is_never_replaced_or_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut supervisor = ShowSupervisor::default();
        supervisor.manage(
            listener.local_addr().unwrap().port(),
            dir.path(),
            false,
            Instant::now(),
        );
        assert!(supervisor.child.is_none());
        assert!(!dir.path().join("runtime.log").exists());
    }
}
