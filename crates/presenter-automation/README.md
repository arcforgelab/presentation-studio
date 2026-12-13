# Local command automation

This crate implements native macros, command timelines and one-shot calendar entries. It returns `presenter_core::Command` batches and does not own live output, threads, network access, device connections or persistence. It does not implement ProPresenter macro-file or timecode compatibility.

## API

- `Catalog { macros, timelines, schedules }` supports Serde and `Default`; `validate()` checks identifiers, references, command validity and resource limits.
- `Macro { id, name, commands }` returns an ordered, owned command batch through `Engine::trigger_macro(id)`.
- `Timeline { id, name, duration_ms, looping, cues }` contains `Cue { id, at_ms, commands }`. Cues are stably sorted by time when playback starts.
- `ScheduledMacro { id, macro_id, at_unix_millis, fire_if_past }` refers to a catalog macro. `fire_if_past` defaults to `false` when omitted from JSON.
- `Engine::new(catalog)` and `replace_catalog(catalog)` validate before accepting configuration. Replacement stops active playback and resets calendar one-shot guards; failed replacement preserves the previous state.
- `start_timeline(id, now: Duration)`, `pause(now)`, `resume(now)`, `stop()` control one active timeline. An unknown start identifier leaves existing playback intact.
- `tick(now) -> Vec<Command>` accepts elapsed time from a caller-owned monotonic clock, such as `origin.elapsed()`.
- `tick_with_calendar(now, unix_millis)` also evaluates absolute wall-clock schedules. Timeline commands precede calendar commands in the returned batch.
- `status() -> EngineStatus` serializes `timeline_id`, `running`, `paused`, `position_ms`, `completed_loops` and `skipped_loops`.

## Timing behavior

Cues at time zero fire on the first eligible tick. Cues at the same time retain author order. At a looping boundary, the old cycle's end cue precedes the next cycle's time-zero cue, with each emitted once. A completed non-looping timeline retains its identifier and end position for status reporting, with `running=false`.

A delayed non-looping tick catches up all due cues once. Looping catch-up retains at most four recent cycles; older pending cycles are deliberately skipped and counted in `skipped_loops`. This bounds recovery work after a long suspension. Operators must treat a nonzero skip count as missed timeline cycles, not successful execution of every historical cue.

Pause freezes elapsed show time without consuming the pending cursor. Cues already due at the pause instant remain queued for the next tick, including a tick while paused. Resume excludes paused wall time. Backwards monotonic ticks emit nothing and do not move the cursor. Stopping clears active timeline state and does not disable calendar schedules.

Calendar entries are one-shot per accepted catalog load. Entries strictly before the first calendar timestamp are skipped unless `fire_if_past=true`; entries exactly at startup fire normally. Subsequent forward clock crossings fire once, including after a delayed tick. Backwards wall-clock adjustments do not replay entries. At most 32 calendar entries fire per tick; additional due entries remain pending for following ticks. Reloading a catalog reapplies startup policy, so an explicit past-entry catch-up flag can intentionally fire again after reload.

The engine consumes command cursors when returning a batch. The caller is responsible for atomic validation/application and for stopping or reporting failures; failed commands are not retried automatically. Persisting the catalog alone does not restore a running timeline's cursor across process restarts.

## Bounds

The published constants limit macros, schedules, timelines, cues and command counts. Timeline duration is 1 millisecond through 7 days. A command's serialized payload is limited to 1 MiB. These limits keep a tick bounded; they are local application limits rather than ProPresenter file-format claims. The runtime should also bound incoming JSON bodies and apply device-specific command validation.

## Tests

`cargo test -p presenter-automation` covers chronological and equal-time ordering, exact loop boundaries, first delayed frames, bounded catch-up, saturated durations, pause/resume pending cues, backwards clocks, atomic configuration failure, invalid command/reference/count rejection, calendar startup policy, one-shot behavior, queued calendar catch-up and Serde defaults.
