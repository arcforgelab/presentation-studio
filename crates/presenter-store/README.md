# Local workspace storage

`Store::open` creates an offline SQLite database with WAL/FULL synchronization.
Saving a validated workspace and updating its FTS5 index is one transaction.
An atomically replaced `workspace.json` snapshot supports recovery when the
database is absent; existing corrupt database files are not silently replaced.
Search treats user input as literal token prefixes and supports Cyrillic.

Native source envelopes are BLOBs keyed by presentation ID, separate from the
editable JSON. Managed media imports use opaque names and atomic file creation.

`Store::export_bundle(path, &workspace)` atomically writes a versioned ZIP package
with a manifest, actual referenced media bytes, and stored native envelopes.
Image object references, per-slide media and media-library items are deduplicated
by source path. Missing assets or required native source envelopes fail export and leave the previous
destination untouched. Font families referenced only by name use locally
available fonts. The migrator can attach selected font files as native sources
with kind `font`. `Store::read_fonts` retrieves these bytes read-only for the
operator and show renderers, scoped to the active workspace. The limits are
32 MiB per file, 128 MiB and 256 font files per workspace.

`Store::import_bundle(path)` validates every path, symlink, duplicate, manifest
reference and declared size before extraction. It copies media into a unique
managed directory, rewrites references, restores source envelopes, and returns
a validated workspace. The caller then calls `save_workspace` to activate it.
Imported presentations retain a native-provenance marker. Packages missing a required
native source mapping are rejected, and conflicting source IDs cannot overwrite a
different existing native envelope. No source package or original media file is
modified. Limits are 4096 entries,
1 GiB per media asset, 128 MiB per manifest/native source and 2 GiB of media/native
payload. The ZIP CRC is checked while extracting each entry.

Tests verify persistent reopen, invalid-save preservation, Cyrillic prefix
search, source-envelope preservation, snapshot recovery, native file copying,
portable media roundtrip after deleting original assets, missing-media export
rollback and archive traversal rejection.


Portable packages also include images used as object backgrounds and by Stage
layouts. Shared image references are deduplicated and relocated together; missing
Stage/background media blocks export before replacing an existing package.

`Workspace.native_sources` descriptors preserve opaque imported configuration and
playlist envelopes in addition to native presentation sources. Each descriptor
requires a corresponding `Store.save_native(id, bytes)` record. A portable export
refuses missing required bytes; import verifies the mapping and refuses a source
ID with different existing bytes before committing any new source. These records
are transferred byte-for-byte without attempting to interpret future formats.
