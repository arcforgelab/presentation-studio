# Native workspace configuration import

This crate reads the extensionless binary protobuf files under a ProPresenter
Documents `Configuration` folder. It uses the pinned, unofficial schemas in
`vendor/propresenter`, with additional validation against the supplied private
Windows reference. It never executes the installed application or copies
proprietary resources into the source tree.

```rust,no_run
use presenter_profile::NativeProfile;
let profile = NativeProfile::load(std::path::Path::new("/path/to/ProPresenter"))?;
let outputs = profile.to_core_outputs();
let timers = profile.paused_timers();
# Ok::<(), presenter_profile::ProfileError>(())
```

`NativeProfile::load` accepts the ProPresenter folder or its Configuration folder.
The supported source files are Workspace, Timers, Stage, Props and KeyMappings.
All supplied source files remain available byte-for-byte through `original_file`.
Unknown fields, device configurations, masks and graphics remain in those bytes.
Conservative patch exports are available for existing Stage layouts and countdown
settings. They are partial native operations, not a complete configuration round trip.

The typed `summary()` includes logical and physical screens, Single/Mirror/
Grouped/Edge Blend metadata, Looks and layer switches, optional themes/masks,
countdown/wall-clock/elapsed timer definitions, Stage layouts and their dynamic
links, Stage assignments, and keyboard shortcuts. It may contain user names and
content labels. Use `inspection()` for diagnostic reports: it contains aggregate
counts and application version, with no paths, device identifiers or document
text.

The runtime projection is deliberate:

- `to_core_outputs()` returns at most 16 disabled logical placeholders, retaining
  screen names, identities, dimensions and supported live Look switches. It does
  not activate hardware found on another computer. Grouped and Edge Blend remain
  metadata until the renderer can represent them correctly. Mirror retains its
  physical device list while projecting one logical placeholder.
- `paused_timers()` projects countdowns only, always paused. Wall-clock and
  elapsed timers remain typed metadata, with warnings. Overrun behavior is not
  applied by the current runtime.
- `apply_look()` changes layer switches for matching logical screen identities.
  Theme selection and mask geometry remain metadata; they are not claimed as
  rendered by applying the switches.
- Stage graphics and supported dynamic links can be projected with
  `to_core_stage_layouts()` and `to_core_stage_assignments()`. The shared renderer
  resolves current/next text and slide snapshots, notes, clock, timer, Stage
  message, presentation, group and slide-label bindings. Unsupported effects,
  visibility rules, links and typography generate warnings and remain in the
  original bytes. Stable identities are required for native assignments.
- Native audio routes and key mappings are retained, not silently applied to local
  devices or operator shortcuts.

The parser enforces source size, field/item counts, valid geometry and durations,
identity presence, no duplicate screen/timer IDs, no conflicting arrangements,
and regular non-symlinked configuration files. It does not read network paths.

Validation:

```sh
cargo test -p presenter-profile --locked
cargo clippy -p presenter-profile --all-targets --locked -- -D warnings
cargo run -p presenter-profile --example inspect -- /private/reference/ProPresenter
```

The `inspect` example verifies every original source file is retained exactly and
prints only aggregate evidence. Tests generate synthetic fixtures; private source
files and user data are not included in the repository.

## Conservative native configuration export

`export_stage(&layouts)` patches the original `Stage` document. It supports names,
geometry, supported fills/text edits, vertical alignment, insets, font fit and
All Caps on existing graphics. The original layout order and stable identities
must remain the same. Changed bindings, added/removed/reordered layouts, unsupported
object edits, media/cue metadata and structural changes are explicitly refused.
Unprojected native layouts, data links, unknown nested fields and application
metadata are retained. No-op export is byte-identical. The internal slide name is
an alias of the one persisted native layout name and is rebuilt on import.

`export_countdowns(&timers)` patches the name and configured duration of selected
existing countdown identities in `Timers`. Unspecified timers and wall-clock or
elapsed definitions retain their exact bytes. Duplicate/unknown/non-countdown IDs,
invalid durations and oversized names are refused. Running state and remaining
time are local playback state and do not alter the native configuration.

The operator exposes these under **File → Original import files** beside the
corresponding retained source. Both export routes write a chosen separate file
atomically; the source configuration remains immutable. Native ProPresenter
reopening remains an external acceptance check.
