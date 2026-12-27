//! Exercises the actual runtime executable, including operator disconnect and restart.
use presenter_core::{
    Command, Layer, LiveState, PROTOCOL_VERSION, RuntimeReply, RuntimeRequest, Slide,
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command as Process, Stdio},
    sync::mpsc,
    time::Duration,
};

fn test_client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

struct Running {
    process: Child,
    url: String,
}
impl Running {
    fn start(directory: &std::path::Path) -> Self {
        let mut process = Process::new(env!("CARGO_BIN_EXE_presenter-runtime"))
            .args(["--headless", "--port", "0", "--state-dir"])
            .arg(directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = process.stderr.take().unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(address) = line
                    .strip_prefix("Presenter runtime listening on ")
                    .and_then(|s| s.split_whitespace().next())
                {
                    let _ = sender.send(address.to_owned());
                    break;
                }
            }
        });
        let url = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("runtime did not announce listener");
        Self { process, url }
    }
    fn state(&self) -> LiveState {
        crate::test_client()
            .get(format!("{}/state", self.url))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    }
    fn apply(&self, command: Command) -> RuntimeReply {
        crate::test_client()
            .post(format!("{}/command", self.url))
            .send_json(RuntimeRequest {
                protocol_version: PROTOCOL_VERSION,
                request_id: presenter_core::new_id(),
                command,
            })
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    }
    fn action(&self, path: &str) {
        crate::test_client()
            .post(format!("{}{path}", self.url))
            .send_empty()
            .unwrap();
    }
    fn automation_status(&self) -> serde_json::Value {
        crate::test_client()
            .get(format!("{}/automation/status", self.url))
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    }
    fn stop(&mut self) {
        crate::test_client()
            .post(format!("{}/shutdown", self.url))
            .send_empty()
            .unwrap();
        for _ in 0..100 {
            if let Some(status) = self.process.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("runtime did not stop on explicit shutdown");
    }
}

#[test]
fn headless_timeline_runs_without_operator_and_catalog_survives_restart() {
    use presenter_automation::{Catalog, Cue, Macro, Timeline};
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = Running::start(directory.path());
    let message = |text: &str| Command::SetMessage { text: text.into() };
    let catalog = Catalog {
        collections: Default::default(),
        calendar_disabled: false,
        macros: vec![Macro {
            id: "macro".into(),
            name: "Message".into(),
            commands: vec![message("manual macro")],
        }],
        timelines: vec![Timeline {
            id: "timeline".into(),
            name: "Without an operator".into(),
            duration_ms: 1200,
            looping: false,
            cues: vec![
                Cue {
                    id: "zero".into(),
                    at_ms: 0,
                    commands: vec![message("first cue")],
                },
                Cue {
                    id: "second".into(),
                    at_ms: 350,
                    commands: vec![message("second cue")],
                },
                Cue {
                    id: "late".into(),
                    at_ms: 1000,
                    commands: vec![message("must remain stopped")],
                },
            ],
        }],
        schedules: vec![],
    };
    crate::test_client()
        .put(format!("{}/automation", runtime.url))
        .send_json(&catalog)
        .unwrap();
    runtime.action("/automation/macros/macro/trigger");
    assert_eq!(runtime.state().message, "manual macro");
    runtime.action("/automation/timelines/timeline/start");
    std::thread::sleep(Duration::from_millis(150));
    runtime.action("/automation/pause");
    assert_eq!(runtime.state().message, "first cue");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(runtime.state().message, "first cue");
    assert_eq!(runtime.automation_status()["engine"]["paused"], true);
    runtime.action("/automation/resume");
    // No operator connection exists while the independent process advances time.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(runtime.state().message, "second cue");
    runtime.action("/automation/stop");
    std::thread::sleep(Duration::from_millis(650));
    assert_eq!(runtime.state().message, "second cue");
    assert_eq!(runtime.automation_status()["engine"]["running"], false);
    runtime.stop();
    let mut restarted = Running::start(directory.path());
    let restored: Catalog = crate::test_client()
        .get(format!("{}/automation", restarted.url))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(restored.macros[0].id, "macro");
    assert_eq!(restored.timelines[0].cues.len(), 3);
    assert_eq!(
        restarted.automation_status()["engine"]["timeline_id"],
        serde_json::Value::Null
    );
    assert_eq!(restarted.state().message, "second cue");
    restarted.stop();
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn actual_output_process_survives_operator_disconnect_and_restores_show() {
    let directory = tempfile::tempdir().unwrap();
    let mut runtime = Running::start(directory.path());
    assert!(
        runtime
            .apply(Command::Take {
                presentation_name: "Actual process".into(),
                slide: Slide::text("Stable", "Текст остаётся на экране", "Verse"),
                next: None
            })
            .accepted
    );
    // Each call opens and closes an independent operator connection. No client lease
    // or input connection owns the runtime's current slide.
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(
        runtime.state().current.unwrap().plain_text(),
        "Текст остаётся на экране"
    );
    assert!(
        runtime
            .apply(Command::SetOverlay {
                layer: Layer::Props,
                slides: vec![Slide::text("Prop", "Overlay", "Props")]
            })
            .accepted
    );
    assert!(
        crate::test_client()
            .post(format!("{}/command", runtime.url))
            .send("not-json")
            .is_err()
    );
    assert_eq!(runtime.state().revision, 2);
    runtime.stop();
    let mut restarted = Running::start(directory.path());
    let restored = restarted.state();
    assert_eq!(
        restored.current.unwrap().plain_text(),
        "Текст остаётся на экране"
    );
    assert_eq!(restored.overlays[&Layer::Props][0].plain_text(), "Overlay");
    restarted.stop();
}
