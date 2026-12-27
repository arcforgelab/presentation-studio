//! Ephemeral recording controller. Only the operator can arm it. Any absolute
//! destination is chosen in the operator. Recording never resumes on startup.
use crate::{SharedShow, respond};
use presenter_media::{
    capture::{CaptureRequest, CaptureStatus},
    pcm,
    transport::Channel,
};
use serde_json::json;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use tiny_http::{Method, Request};

#[derive(Default)]
pub struct Recording {
    pub status: Mutex<CaptureStatus>,
    pub pending: Mutex<Option<CaptureRequest>>,
    pub stopping: AtomicBool,
    pub audio: [Mutex<Option<pcm::Reader>>; 3],
}
impl Recording {
    pub fn reader(&self, channel: Channel) -> &Mutex<Option<pcm::Reader>> {
        &self.audio[match channel {
            Channel::Background => 0,
            Channel::Announcements => 1,
            Channel::Audio => 2,
        }]
    }
}
pub(crate) fn route(request: Request, show: &SharedShow, method: Method, path: &str, body: &[u8]) {
    let state = &show.recording;
    match (method, path) {
        (Method::Get, "/capture") => {
            let status = state
                .status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            respond(request, 200, json!(status))
        }
        (Method::Put, "/capture/start") => {
            let Ok(req) = serde_json::from_slice::<CaptureRequest>(body) else {
                return respond(request, 400, json!({"error":"Invalid recording request"}));
            };
            if let Err(e) = req.validate() {
                return respond(request, 422, json!({"error":e.to_string()}));
            }
            if !show
                .snapshot()
                .outputs
                .iter()
                .any(|o| o.id == req.spec.source)
            {
                return respond(request, 422, json!({"error":"Output not found"}));
            }
            let mut status = state.status.lock().unwrap_or_else(|e| e.into_inner());
            if status.running || status.finishing {
                return respond(request, 409, json!({"error":"Capture already in progress"}));
            }
            *status = CaptureStatus {
                source: req.spec.source.clone(),
                streamed: req.spec.target == presenter_media::capture::Destination::Rtmp,
                running: true,
                ..Default::default()
            };
            state.stopping.store(false, Ordering::Release);
            *state.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(req);
            drop(status);
            respond(request, 202, json!({"accepted":true}))
        }
        (Method::Post, "/capture/stop") => {
            let mut status = state.status.lock().unwrap_or_else(|e| e.into_inner());
            status.finishing = status.running;
            state.stopping.store(true, Ordering::Release);
            drop(status);
            respond(request, 202, json!({"accepted":true}))
        }
        _ => respond(request, 404, json!({"error":"Unknown recording action"})),
    }
}
