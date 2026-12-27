# Independent show process

```sh
cargo build -p presenter-runtime -p presenter-media
target/debug/presenter-runtime --state-dir /path/to/runtime-state
target/debug/presenter-runtime --headless --port 18181
```

The runtime owns the current slide, all enabled output windows, timers, media workers,
and layers. Closing the operator does not end the show. The hidden controller opens
Audience/Stage system windows only when enabled output configurations are received.
Closing an individual output window disables that output. `POST /shutdown` explicitly
ends the runtime and reaps its decoder. A second process cannot bind the same port.

`--state-dir` enables atomic show/workspace checkpoints. Restart restores the last
checkpoint and pauses timers. Without this argument, no show data is written.
`--media-worker` overrides the sibling `presenter-media-worker` executable path.
`--gst-plugin-path` prepends a local plugin directory **only for decoder children**;
it does not modify global environment or system plugin directories.
`--instance-id` supplies the workspace owner identifier returned by `/health`.
Native clients compare it alongside service and protocol before connecting. The
default is `unbound`; this prevents workspace mix-ups and is not authentication.

## Native local protocol

The listener binds **127.0.0.1 only**, default port 18180. Requests with a non-local Host,
an Origin header, or a cross-site fetch header are rejected. This interface is intended
for native local clients; it is not a network Remote server or a browser API.

| Method/path | Body/result |
|---|---|
| GET `/health` | Service name, protocol version, PID, revision, media transport |
| GET `/state` | `presenter_core::LiveState` |
| POST `/command` | `RuntimeRequest` → `RuntimeReply`, 200 accepted / 400 rejected |
| GET/PUT `/workspace` | Complete `presenter_core::Workspace` |
| GET `/preview/frame` | Cached PNG of media only, at most 640×360; 404 no frame / 503 encoder busy |
| GET `/displays` | Monitor inventory and per-window dimensions, revision, error and frame counters |
| PUT `/windowed-outputs` | `{"source":"output-id"}` opens a transient copy. `{"close":"window-id"}` closes just that copy |
| GET/PUT `/media/transport`, `/announcements/transport`, `/audio/transport` | Independent channels and playback control |
| GET `/media/prepared` | ID of the cued background when its decoder has a complete frame |
| GET `/capture`, PUT `/capture/start`, POST `/capture/stop` | Capture lifecycle. Use the operator for setting sensitive destinations |
| POST `/shutdown` | Explicit clean shutdown, 204 |
| GET/PUT `/automation` | `presenter_automation::Catalog`, successful PUT returns 204 |
| GET `/automation/status` | `{engine: EngineStatus, last_error: string or null}` |
| POST `/automation/macros/{id}/trigger` | Execute one validated macro, empty body, 204 |
| POST `/automation/timelines/{id}/start` | Start timeline at zero, empty body, 204 |
| POST `/automation/pause`, `/automation/resume`, `/automation/stop` | Control the active timeline, empty body, 204 |

The operator uses local protocol version **3**. Restart the old show process after an event to use the latest routes, or rehearse on a separate port. The installer never terminates an active show. This internal version is separate from the public `/v1` API.

Commands contain a version and request ID. Duplicate IDs with an identical payload
are acknowledged without repeating a command; ID reuse with a different payload is
rejected. The recent-request cache is bounded to 1024 IDs and 16 MiB. Inputs and
unsupported output adapters are rejected before changing the show.

Display frames use a double-buffered mapping and shared GPU textures. The operator requests a small raw preview. For PNG clients, preview encoding runs outside the command listener, caches by frame identity and releases the frame-slot lock before encoding.
Headers `X-Frame-Sequence` and `X-Frame-Timestamp-Ns` describe the decoder frame;
sequence numbers restart when a new worker is created.

## Timers and messages

Use `control_timer` with the stable timer ID and an `action`. The server advances the current value under its show lock before applying the action. `pause` preserves the current value, `start` resumes it, `reset` returns to the configured start, and `restart` resets and starts it. A clock target is resolved on each start. `configure` changes the preset without rewinding a running or paused countdown. A type change resets the timer. `start_configured`, `pause_configured` and `reset_configured` take their configuration from a cue or macro. The configured stop returns to the new initial value and stays stopped. Timer names survive a previously saved macro being called after a rename. The legacy `set_timer` accepts a complete snapshot, primarily for imports.

The runtime owns timer ticks, dynamic message values, message expiry and overlay lifetimes even after the operator closes. A natural completion or a clean stop is checkpointed. A restored timer starts paused. Recovery after a forced process loss reuses the last committed state, so it can omit elapsed time since the last checkpoint. Exercise the packaged service with `scripts/verify_timer_lifecycle.py`.

## Independent automation

The runtime owns a dedicated 10 ms scheduler thread using a monotonic clock for
timelines and Unix milliseconds for calendar schedules. It continues with no
operator connection, no visible output windows, or a busy HTTP connection. Macros
and timeline cues contain the same core commands used by the native operator.

Every due batch is validated and applied to a staged copy of live state, then
committed atomically. A missing dependency or invalid command cannot partly clear
or replace the show. A failed timeline stops and reports its error in both automation
status and live diagnostics; the last confirmed output remains. Macro/clock control
and scheduler commits are serialized so stop cannot leave an earlier batch queued
for a later commit. Unknown macro/timeline IDs return 404; invalid catalogs/actions
return 400. Unsupported core output adapters are rejected as usual.

With `--state-dir`, catalog changes are saved atomically to `automation.json`.
Successful catalog replacement stops the active timeline and resets its schedule
guards. A failed validation/save leaves the prior catalog intact. Restart restores
the catalog with the timeline stopped. Calendar entries already in the past are
skipped by default; `fire_if_past: true` explicitly requests startup catch-up.
Pause/resume/stop affect the active timeline; calendar schedules remain armed and
manual macro triggers remain usable. Stop preserves the current rendered content.

Use `PUT /automation/edit` for operator edits. Supply `before` and `after` catalogs. A stale snapshot or an active timeline rejects the change. Editing a name preserves already-handled schedules. The explicit `PUT /automation` route replaces the entire catalog. Local startup macros run when the scheduler starts. Selecting the startup option alone does not trigger them.

The catalog has `macros`, `timelines`, and `schedules` arrays. A macro contains
`id`, `name`, and `commands`; a timeline contains `id`, `name`, `duration_ms`,
`looping`, and `cues`; a cue contains `id`, `at_ms`, and `commands`; a schedule
contains `id`, `macro_id`, `at_unix_millis`, and optional `fire_if_past`.

## Implemented ProPresenter API subset

Response shapes and trigger methods follow the official [OpenAPI documentation](https://openapi.propresenter.com/)
for these endpoints:

- GET `/version`, `/v1/status/slide`, `/v1/status/layers`, `/v1/status/screens`.
- GET/PUT `/v1/status/audience_screens`, `/v1/status/stage_screens`.
- GET/PUT/DELETE `/v1/stage/message`.
- GET `/v1/playlists`, `/v1/playlist/{uuid|name|index}`.
- GET `/v1/playlist/{uuid|name|index}/trigger` and `/{item_index}/trigger`.
- GET `/v1/presentation/{uuid|active}/trigger` and `/{slide_index|next|previous}/trigger`.
- GET `/v1/presentation/{uuid}` with identifiers, groups, slides, text, notes,
  labels, sizes, source path and the presentation destination.
- GET `/v1/presentation/active`, using the documented `{ "presentation": ... }`
  wrapper, and `/v1/presentation/slide_index`, using a nullable
  `{ "presentation_index": { "index": ..., "presentation_id": ... } }` value.
- GET `/v1/presentation/{uuid}/thumbnail/{index}` with binary PNG/JPEG image data.
- GET `/v1/clear/layer/{slide|media|messages|announcements|props}`.

The four presentation read operations are pinned in
[`spec/presentation-api.json`](spec/presentation-api.json), a dereferenced excerpt
of the official unversioned Swagger document retrieved on 26 October 2026 with
the full source response's SHA-256. It is not a claim that the HTTP documentation
corresponds to the supplied Windows 21.3.1 build. The official schema requires
`current_location` and a slide `image` without defining their property types;
these unknown fields are deliberately omitted. The required but undefined
top-level `name` repeats the known presentation name. Contract tests validate
the documented fields while explicitly recording those schema defects. This is
an expanded subset, not full OpenAPI conformance or a proprietary Remote server.

Selected arrangements determine group/slide order for details, explicit trigger
indices and thumbnails; adjacent repeated groups remain separate occurrences.
The current runtime does not retain the occurrence of a live slide repeated in
an arrangement. In that ambiguous case slide-index and next/previous operations
return 501; an explicit index still works. The present document model has no
group/slide label color, disabled-slide flag or native timeline, so exported
details use transparent unset label colors, enabled slides, and false timeline
flags. Focus, timeline and announcement presentation semantics remain unsupported.

Thumbnail `quality` is the largest image dimension in pixels, default **400**,
bounded to **1–2048**. `thumbnail_type=png|jpeg` overrides `Accept`; otherwise
PNG/JPEG content negotiation applies and JPEG is the default. Dimensions preserve
the slide aspect ratio, PNG retains alpha, and JPEG composites alpha over black.
Thumbnails use the same CPU text, image and object renderer as document export.
Static cue media images are included; video/audio cue thumbnail decoding returns
501. Missing/corrupt images return 422 instead of a successful incomplete image.
One independently owned renderer processes one thumbnail and at most two queued
requests; a full/unavailable queue returns 503. Render/encode work and thumbnail
responses do not hold show-state or command-listener locks.

Explicit `chunked=false` keeps a supported one-shot read; `chunked=true` and
updates endpoints remain unsupported. Invalid/duplicate `chunked` values return
400. Other v1 operations and streaming requests return **501**, not an empty successful
placeholder. Full Companion compatibility, firmware discovery, password handshake,
and the proprietary ProPresenter Remote protocol have not been implemented or tested.

## Current output capabilities

Audience composition order is Screen Color → Media → Slide → Announcements → Props →
Messages → Mask. Each global layer and each output's layer visibility is respected.
Video Input has a reserved layer but no input adapter. Slide transitions crossfade;
Stage shows current/next, notes, clock, two timers and the stage message. The renderer
is shared with the operator/editor. Placeholders do not create physical outputs.

System and windowed outputs use winit and wgpu. Each system output can bind to a specific monitor. An absent monitor records an error instead of redirecting the show to the operator's desktop. Physical device outputs, hardware edge blending, frame synchronization across GPUs, and 4K performance certification remain outstanding.

`cargo test -p presenter-runtime` checks input errors, deduplicated commands, independent
HTTP connections, persisted state, actual executable lifecycle and restore. Presentation
tests exercise the pinned known JSON fields, active wrapper, nullable current index,
selected arrangements/repetitions, actual PNG and JPEG bytes and portrait dimensions,
format precedence, static cue images, missing image errors, size bounds, and command
availability when the thumbnail queue is saturated. A separate
manual integration run has decoded a looping Theora/Ogg fixture, generated a PNG
preview, killed its decoder process, confirmed the last complete frame and current
slide survived, and performed a clean runtime shutdown. The same process test also
passed with 1280×720 H.264/AAC MP4 after preparing the verified local Arch plugins.
A native X11/wgpu smoke run confirmed zero initially visible controller windows,
two enabled Audience/Stage windows, and a clean explicit shutdown.

The focused media/process acceptance is reproducible without changing system packages:

```sh
python crates/presenter-runtime/scripts/verify_media_process.py
```

It retains a synthetic H.264/AAC fixture at
`.local/fixtures/acceptance-h264-aac.mp4`, creates a dated folder under
`artifacts/qa/media/`, and writes the latest report to
`artifacts/qa/media/evidence.json`. Reports include hashes of the tested binaries,
decoder/plugin logs, CRC-validated first/held PNGs, loop proof beyond the file's frame
count, text status while the same worker keeps decoding, deliberate decoder termination,
last-frame retention, clean shutdown and persisted state/restart. AAC decoding is
also checked independently to a muted sink. The script controls only its own recorded
runtime and worker processes.

This acceptance profile is one 1280×720 background. Text switching is checked through
the runtime/status APIs because the media preview excludes slide text. Audible output,
composited physical screen pixels, 4K loads and output latency require separate checks.


Stage output accepts `SetStageLayouts { layouts, assignments }`, with a logical
screen UUID to layout UUID map. It validates the entire update before changing
confirmed state, persists it across operator disconnection/runtime restart, and
falls back to the built-in layout for unassigned screens. The common renderer
resolves live text, current/next snapshots, notes, local clocks, timer values,
Stage messages, presentation names, groups and slide labels. Layouts and dynamic
text use the same document geometry and Parley renderer as the editor/Audience.
Imported unsupported Stage effects or data links remain explicit import warnings.
