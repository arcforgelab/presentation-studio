//! Persistent automation catalog and a scheduler owned by the independent show.
use crate::{SharedShow, respond, validate_command};
use anyhow::{Context, Result};
use presenter_automation::{Catalog, Engine, EngineStatus};
use presenter_core::LiveState;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, atomic::Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tiny_http::{Method, Request};

pub struct AutomationController {
    inner: Mutex<ControllerState>,
    origin: Instant,
    path: Option<PathBuf>,
}
struct ControllerState {
    engine: Engine,
    last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub engine: EngineStatus,
    pub last_error: Option<String>,
}

impl AutomationController {
    pub fn load(directory: Option<&Path>) -> Result<Self> {
        let path = directory.map(|directory| directory.join("automation.json"));
        let mut last_error = None;
        let engine = match &path {
            Some(path) if path.is_file() => {
                let bytes = fs::read(path)?;
                // Do not validate transient media availability on recovery.
                let decoded = (|| -> Result<Engine> {
                    let catalog: Catalog = serde_json::from_slice(&bytes)?;
                    Ok(Engine::new(catalog)?)
                })();
                match decoded {
                    Ok(engine) => engine,
                    Err(error) => {
                        last_error = Some(crate::preserve_invalid(path, &error)?);
                        Engine::new(Catalog::default())?
                    }
                }
            }
            _ => Engine::new(Catalog::default())?,
        };
        Ok(Self {
            inner: Mutex::new(ControllerState { engine, last_error }),
            origin: Instant::now(),
            path,
        })
    }

    pub fn catalog(&self) -> Catalog {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .catalog()
            .clone()
    }
    pub fn status(&self) -> Status {
        let state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Status {
            engine: state.engine.status(),
            last_error: state.last_error.clone(),
        }
    }

    pub fn replace_catalog(&self, catalog: Catalog) -> Result<()> {
        self.update_catalog(catalog, None)
    }
    fn update_catalog(&self, catalog: Catalog, expected: Option<&Value>) -> Result<()> {
        validate_catalog(&catalog)?;
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(expected) = expected {
            let status = state.engine.status();
            if status.running
                || status.paused
                || serde_json::to_value(state.engine.catalog())? != *expected
            {
                anyhow::bail!("The automation catalog changed or a timeline is active");
            }
        }
        // Write first. A failed save must not replace an armed catalog or stop a show.
        if let Some(path) = &self.path {
            let directory = path
                .parent()
                .context("automation catalog has no parent directory")?;
            let temporary = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer(temporary.as_file(), &catalog)?;
            temporary.as_file().sync_all()?;
            temporary.persist(path).map_err(|error| error.error)?;
        }
        if expected.is_some() {
            state.engine.edit_catalog(catalog)?;
        } else {
            state.engine.replace_catalog(catalog)?;
        }
        state.last_error = None;
        Ok(())
    }

    pub fn trigger_macro(&self, id: &str, show: &SharedShow) -> Result<()> {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let commands = state.engine.trigger_macro(id)?;
        let reply = show.apply_batch(commands);
        if !reply.accepted {
            let error = reply
                .error
                .unwrap_or_else(|| "Automation command was rejected".into());
            state.last_error = Some(error.clone());
            show.set_error(format!("Automation: {error}"));
            anyhow::bail!(error);
        }
        state.last_error = None;
        Ok(())
    }

    pub fn start_timeline(&self, id: &str) -> Result<()> {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.engine.start_timeline(id, self.origin.elapsed())?;
        state.last_error = None;
        Ok(())
    }
    pub fn pause(&self) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .pause(self.origin.elapsed());
    }
    pub fn resume(&self) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .resume(self.origin.elapsed());
    }
    pub fn stop(&self) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .engine
            .stop();
    }

    // Read exactly once from a locally saved show, never from the catalog
    // edit path. Adding a binding does not execute its constituent actions.
    fn startup(&self, show: &SharedShow) {
        let catalog = self.catalog();
        for item in &catalog.macros {
            if catalog
                .collections
                .attributes
                .get(&item.id)
                .is_some_and(|a| a.startup)
                && let Err(error) = self.trigger_macro(&item.id, show)
            {
                show.set_error(format!("Startup macro: {error}"));
                break;
            }
        }
    }
    fn tick(&self, show: &SharedShow) {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let unix_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(u64::MAX as u128) as u64;
        let commands = state
            .engine
            .tick_with_calendar(self.origin.elapsed(), unix_millis);
        if commands.is_empty() {
            return;
        }
        // Keep the engine lock until commit. Stop/pause requests cannot return with
        // an earlier scheduled batch still waiting to change the live show.
        let reply = show.apply_batch(commands);
        if !reply.accepted {
            state.engine.stop();
            let error = reply
                .error
                .unwrap_or_else(|| "Automation command was rejected".into());
            state.last_error = Some(error.clone());
            show.set_error(format!("Automation stopped: {error}"));
        }
    }
}

fn validate_catalog(catalog: &Catalog) -> Result<()> {
    catalog.validate()?;
    for commands in catalog
        .macros
        .iter()
        .map(|item| item.commands.as_slice())
        .chain(
            catalog
                .timelines
                .iter()
                .flat_map(|timeline| timeline.cues.iter().map(|cue| cue.commands.as_slice())),
        )
    {
        let mut staged = LiveState::default();
        for command in commands {
            validate_command(command).map_err(anyhow::Error::msg)?;
            if let presenter_core::Command::PresentMessage { preset, .. } = command {
                for t in &preset.timers {
                    if !staged.timers.iter().any(|a| a.id == t.id) {
                        staged.timers.push(t.clone());
                    }
                }
            }
            staged.apply(command.clone()).map_err(anyhow::Error::msg)?;
        }
    }
    Ok(())
}

pub fn start_scheduler(show: SharedShow) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        show.automation.startup(&show);
        while !show.shutdown.load(Ordering::Relaxed) {
            show.automation.tick(&show);
            thread::sleep(Duration::from_millis(10));
        }
    })
}

pub(crate) fn handle_route(
    request: Request,
    show: &SharedShow,
    method: Method,
    path: &str,
    body: &[u8],
) {
    match (method, path) {
        (Method::Get, "/automation") => respond(
            request,
            200,
            serde_json::to_value(show.automation.catalog()).unwrap(),
        ),
        (Method::Put, "/automation/edit") => {
            #[derive(serde::Deserialize)]
            struct Edit {
                before: Value,
                after: Catalog,
            }
            let update = match serde_json::from_slice::<Edit>(body) {
                Ok(v) => v,
                Err(e) => return respond(request, 400, json!({"error":e.to_string()})),
            };
            result(
                request,
                show.automation
                    .update_catalog(update.after, Some(&update.before)),
            );
        }
        (Method::Put, "/automation") => {
            let catalog = match serde_json::from_slice::<Catalog>(body) {
                Ok(catalog) => catalog,
                Err(error) => return respond(request, 400, json!({"error":error.to_string()})),
            };
            result(request, show.automation.replace_catalog(catalog));
        }
        (Method::Get, "/automation/status") => respond(
            request,
            200,
            serde_json::to_value(show.automation.status()).unwrap(),
        ),
        (Method::Post, "/automation/pause") => {
            show.automation.pause();
            respond(request, 204, Value::Null);
        }
        (Method::Post, "/automation/resume") => {
            show.automation.resume();
            respond(request, 204, Value::Null);
        }
        (Method::Post, "/automation/stop") => {
            show.automation.stop();
            respond(request, 204, Value::Null);
        }
        (Method::Post, _) => {
            let parts: Vec<_> = path.trim_start_matches('/').split('/').collect();
            match parts.as_slice() {
                ["automation", "macros", id, "trigger"] => {
                    let decoded = match percent_encoding::percent_decode_str(id).decode_utf8() {
                        Ok(id) => id,
                        Err(_) => {
                            return respond(
                                request,
                                400,
                                json!({"error":"Invalid UTF-8 macro identifier"}),
                            );
                        }
                    };
                    result(request, show.automation.trigger_macro(&decoded, show));
                }
                ["automation", "timelines", id, "start"] => {
                    let decoded = match percent_encoding::percent_decode_str(id).decode_utf8() {
                        Ok(id) => id,
                        Err(_) => {
                            return respond(
                                request,
                                400,
                                json!({"error":"Invalid UTF-8 timeline identifier"}),
                            );
                        }
                    };
                    result(request, show.automation.start_timeline(&decoded));
                }
                _ => respond(request, 404, json!({"error":"Unknown automation route"})),
            }
        }
        _ => respond(
            request,
            404,
            json!({"error":"Unknown automation route or method"}),
        ),
    }
}
fn result(request: Request, result: Result<()>) {
    match result {
        Ok(()) => respond(request, 204, Value::Null),
        Err(error) => {
            let status = match error.downcast_ref::<presenter_automation::AutomationError>() {
                Some(
                    presenter_automation::AutomationError::UnknownMacro(_)
                    | presenter_automation::AutomationError::UnknownTimeline(_),
                ) => 404,
                _ => 400,
            };
            respond(request, status, json!({"error":error.to_string()}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presenter_core::{Command, MediaAsset, MediaKind};
    #[test]
    fn editing_macro_does_not_start_timer_and_stale_edit_cannot_erase_it() {
        use presenter_core::{ShowTimer, TimerAction};
        let directory = tempfile::tempdir().unwrap();
        let show = SharedShow::new(Some(directory.path().to_owned())).unwrap();
        let stale = serde_json::to_value(show.automation.catalog()).unwrap();
        let timer = ShowTimer::countdown("Countdown", 5.);
        let mut catalog = Catalog::default();
        for (id, command) in [
            ("on-launch", timer.command(TimerAction::Start)),
            (
                "manual",
                Command::SetMessage {
                    text: "Should not run".into(),
                },
            ),
        ] {
            catalog.macros.push(presenter_automation::Macro {
                id: id.to_owned(),
                name: id.to_owned(),
                commands: vec![command],
            });
        }
        catalog
            .collections
            .attributes
            .entry("on-launch".into())
            .or_default()
            .startup = true;
        show.automation
            .update_catalog(catalog, Some(&stale))
            .unwrap();
        assert!(show.snapshot().timers.is_empty());
        assert!(
            show.automation
                .update_catalog(Catalog::default(), Some(&stale))
                .is_err()
        );
        assert_eq!(show.automation.catalog().macros.len(), 2);
        drop(show);
        let restored = SharedShow::new(Some(directory.path().to_owned())).unwrap();
        assert_eq!(restored.automation.catalog().macros.len(), 2);
        restored.automation.startup(&restored);
        let live = restored.snapshot();
        assert_eq!(live.timers.len(), 1);
        assert_eq!(live.timers[0].id, timer.id);
        assert!(live.timers[0].running);
        assert!(live.message.is_empty());
    }
    #[test]
    fn batch_rejection_does_not_partly_clear_the_show() {
        let show = SharedShow::new(None).unwrap();
        show.apply(Command::SetMessage {
            text: "Keep me".into(),
        });
        let reply = show.apply_batch(vec![
            Command::Clear { layer: None },
            Command::SetTransition {
                milliseconds: 90_000,
            },
        ]);
        assert!(!reply.accepted);
        assert_eq!(show.snapshot().message, "Keep me");
        assert_eq!(show.snapshot().revision, 1);
    }
    #[test]
    fn macro_revalidates_runtime_dependencies_without_partial_application() {
        let show = SharedShow::new(None).unwrap();
        show.apply(Command::SetMessage {
            text: "Keep me".into(),
        });
        let media = tempfile::NamedTempFile::new().unwrap();
        let catalog = Catalog {
            macros: vec![presenter_automation::Macro {
                id: "missing-media".into(),
                name: "Validated while file exists".into(),
                commands: vec![
                    Command::Clear { layer: None },
                    Command::SetMedia {
                        media: Some(MediaAsset {
                            markers: Vec::new(),
                            presentation: Default::default(),
                            id: "asset".into(),
                            name: "Temporary".into(),
                            path: media.path().to_string_lossy().into_owned(),
                            kind: MediaKind::Video,
                            looping: false,
                            muted: true,
                        }),
                    },
                ],
            }],
            ..Default::default()
        };
        show.automation.replace_catalog(catalog).unwrap();
        drop(media);
        assert!(
            show.automation
                .trigger_macro("missing-media", &show)
                .is_err()
        );
        assert_eq!(show.snapshot().message, "Keep me");
        assert_eq!(show.snapshot().revision, 1);
        assert!(
            show.automation
                .status()
                .last_error
                .unwrap()
                .contains("Media file")
        );
        assert!(show.snapshot().last_error.unwrap().contains("Automation"));
    }
}
