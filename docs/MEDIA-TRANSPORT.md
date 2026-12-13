# Local media transport

The operator controls the existing independent decoder through loopback HTTP.
These are Presentation Studio endpoints; they are not a claim of ProPresenter
API or Remote compatibility. The operator can disconnect without stopping media.

`GET /media/transport` returns the active asset identity, decoder availability,
playing/ended state, position and optional duration in seconds, measured audio
peak/RMS values in dBFS, and the most recent decoder control error. The decoder
publishes status every 100 ms; the operator polls it with the show state.

`PUT /media/transport` accepts these JSON requests:

```json
{"media_id":"existing-asset-id","action":"pause"}
{"media_id":"existing-asset-id","action":"play"}
{"media_id":"existing-asset-id","action":"seek","seconds":12.5}
{"media_id":"existing-asset-id","action":"seek_relative","seconds":-15.0}
{"media_id":"existing-asset-id","action":"go_to_end","seconds_before":10.0}
```

HTTP 202 acknowledges a queued command. Actual playback state is reported by the
decoder status, rather than inferred from the acknowledgement. Invalid values
return 400; changed assets, unavailable decoders and saturated queues return 409.
Absolute times and remaining duration cannot be negative. Time values must be
finite and within one year. Seek targets are clamped to the media duration.

Both the supervisor and decoder control queues hold at most 16 commands; a line
is limited to 8192 bytes. A decoder generation prevents late status from a
replaced process from reviving stale controls. Control I/O does not run in the
streaming callback or hold the show-state mutex. Slide/text commands remain
independent of the media pipeline.

At the end of non-looping media the decoder stays paused and available. Play
starts it again from the beginning. A failed decoder keeps the last complete
video frame and disables its transport; other show commands continue to work.

The meters use the GStreamer `level` plugin's actual decoded audio values before
the output sink. They can therefore show a muted clip's source level. If the
plugin or an audio stream is unavailable, the value arrays are empty and the UI
does not invent levels. Paused/ended media clears the displayed readings.

The current runtime has one media channel. Audio files and background video use
that channel, and independent announcement media is not implemented. The
announcement transport tab is disabled. Audio Clear stops an active audio file;
it does not pretend to clear a second audio engine while video continues.
Playback position is not restored after a runtime restart.

The added endpoints do not change protocol version 2. An older running show
process may pass the workspace handshake while lacking these endpoints; its
media transport remains disabled. Restart that process after the event, or run
the new build on a separate port. Updating the operator never kills a live show.

Linux process verification is recorded in
`artifacts/qa/iteration4-media-transport-2026-10-27/worker-evidence.json` and
`runtime-evidence.json`: real stereo levels, duration, pause/seek/resume, both
15-second directions, end/replay, text without decoder replacement, and decoder
failure with an identical retained PNG. These checks do not qualify Windows,
macOS, physical audio outputs, 4K load or end-to-end output latency.
