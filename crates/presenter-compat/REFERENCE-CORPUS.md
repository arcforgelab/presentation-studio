# Verification against the supplied Windows Documents workspace

The supplied installed workspace contains 23 real extensionless theme payloads,
two native playlist documents, configuration and media assets. It contains no
`.pro` library presentations. The native playlist application metadata records
ProPresenter Windows 21.3.1, build 352518401; some theme payloads were saved by
older application versions. This is evidence for these real containers, not a
completed historical `.pro` format matrix or the planned macOS 21.4 UI reference.

Reproduce the read-only document audit from the repository root:

```sh
cargo run -p presenter-compat --example audit_corpus --locked -- \
  reference/windows/workspace/ProPresenter \
  artifacts/qa/reference-corpus/native-corpus.json
```

Reproduce a complete import into disposable managed storage:

```sh
cargo run -p presenter-compat --example audit_workspace --locked -- \
  reference/windows/workspace/ProPresenter \
  artifacts/qa/reference-corpus/workspace-import.json
```

The private archive, extracted documents and reports stay in ignored directories.
Neither command executes the installed application's binaries or changes source
files. The workspace audit checks copied assets before disposing its temporary
managed directory.

Observed result on 18 October 2026:

| Check | Result |
|---|---:|
| Genuine native theme documents parsed | 23 / 23 |
| Theme no-op export byte-identical to original | 23 / 23 |
| Theme geometry edit/export/reparse | 23 / 23 |
| Original template slides and projected objects | 206 / 670 |
| Extracted modeled rich-text ranges | 61 |
| Uniform text edit candidates | 314 |
| Safe uniform edits exported and text re-read correctly | 289 |
| Conservative refusals among the candidates | 25 |
| Native playlist no-op export byte-identical | 2 / 2 |
| Complete workspace import | 33 presentations, 4 playlists, 17 assets |
| Imported text image fills | 26 |
| Native theme export/reparse after managed relocation | 23 / 23 |
| Unresolved references after complete workspace import | 0 |

The ten media-cue projections account for the difference between 23 native themes
and 33 application presentations. The 17 actual asset files include ten media
images and seven files under theme folders; repeated identical stock files remain
separate source files. Two stock themes reference a missing historical folder.
During a complete workspace import their image is recovered from byte-identical
stock copies elsewhere in the supplied theme assets. Isolated import of either
of those theme folders reports its missing dependency instead of guessing.

Two distinct theme envelopes share the first template slide UUID. Because a
native theme has no document UUID, the importer preserves both original payloads
and separates their application identities using the source folder. A conflicting
UUID in real Presentation documents still refuses the import and removes staging.

The 25 refused text edits require more than replacing a uniform visible run.
Their original text and RTF stay preserved. The checks do not establish exact
native typography, animation/effects, opening the exports in ProPresenter, or
visual equality with the original output. Those remain separate acceptance tests.

The presentation-with-media ZIP export has a separate reproducible check:

```sh
cargo run -p presenter-compat --example audit_bundle --locked -- \
  reference/windows/workspace/ProPresenter \
  artifacts/qa/reference-corpus
```

This generates a presentation using the supplied ten media images, exports the
schema-based ZIP payload, imports it back into disposable managed storage and
compares every asset's bytes. Current result: ten slides, ten media files
(2,625,722 bytes), eleven ZIP entries; all ten assets are byte-identical after
re-import, and all supported media URL paths are relative. The audit writes
`native-media-portable.zip` and `bundle-export.json` in the ignored QA directory.
The generated presentation is not a native `.pro` fixture. Opening this ZIP in
ProPresenter remains unverified.

The portable-root implementation follows the pinned schema's
`URL.LocalRelativePath.ROOT_CURRENT_RESOURCE` value with a relative storage path.
This is an implementation inference, not a published native archive specification.
Official documentation describes the purpose of
[presentation bundles](https://learn.renewedvision.com/propresenter/working-with-files)
and [cross-platform root/relative media paths](https://support.renewedvision.com/hc/en-us/articles/360044707314-How-to-use-Search-Paths-in-ProPresenter7),
but does not specify the ZIP wrapper or establish acceptance of this exporter.

Run the compatibility regression suite and strict lint:

```sh
cargo test -p presenter-compat --locked
cargo clippy -p presenter-compat --all-targets --locked -- -D warnings
```

The regular file-import route is also checked against the private original
extensionless playlist files directly, with no directory import: `Library`
produces two empty playlists and no media presentations; `Media` produces two
playlists, ten ordered media presentations and ten managed images. Original
playlist payloads stay byte-exact in both cases. Run this private check explicitly:

```sh
cargo test -p presenter-compat --locked \
  supplied_extensionless_playlists_import_independently_with_real_media -- --ignored
```

Synthetic regressions cover raw relative media URLs, a completely empty native
library, ZIP playlists before their later documents/assets, unresolved links,
opaque source bytes, and rollback after a malformed late playlist or conflicting
media item UUID. Native application acceptance of exported playlist wrappers is
still not implied by these parsing checks.
