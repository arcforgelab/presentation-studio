# Native playlist tree editing

The compatibility API reads installed extensionless `Playlists/Library` and
`Playlists/Media` files and raw `PlaylistDocument` `.proPlaylist` data. It retains
the original protobuf envelope and exposes edits against original UUID strings.
It does not generate a replacement document from the application's flat playlist
projection.

`ProPlaylistDocument::export_edited(&NativePlaylistEdits)` supports these changes:

| Edit | Native representation |
| --- | --- |
| Rename a playlist/folder node | `Playlist.name`, field 2 |
| Rename an existing item | `PlaylistItem.name`, or legacy `Cue.name`, field 2 |
| Reorder/remove child nodes in the same parent | Legacy repeated `Playlist.children` field 9 or modern `PlaylistArray.playlists` field 12/1 |
| Reorder/remove items in the same playlist | Legacy repeated `Playlist.cues` field 8 or modern `PlaylistItems.items` field 13/1 |
| Hide/show an existing modern item | `PlaylistItem.is_hidden`, field 9 |
| Change an existing presentation resource reference | `PlaylistItem.Presentation.document_path` field 4/1, explicitly relative to `ROOT_CURRENT_RESOURCE` |
| Change an existing presentation arrangement | Field 4/2; a native UUID selects an arrangement, an empty UUID selects Original |

Order maps contain the **complete ordered subset to retain** for that parent.
Omitted children/items are deleted. An empty vector deletes all entries in that
collection. An absent map key preserves the collection. Different parent IDs
cannot be used to move entries between folders.

```rust
use presenter_compat::{NativePlaylistEdits, ProPlaylistDocument};
use std::collections::HashMap;

let original = std::fs::read("Media")?;
let document = ProPlaylistDocument::parse(&original)?;
let playlist = &document.root().children[0];
let edits = NativePlaylistEdits {
    node_names: HashMap::from([(playlist.id.clone(), "Sunday".into())]),
    items_order: HashMap::from([(
        playlist.id.clone(),
        playlist.items.iter().rev().map(|item| item.id.clone()).collect(),
    )]),
    ..Default::default()
};
let edited_native_bytes = document.export_edited(&edits)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

Unchanged export is byte-identical. An unchanged supported order/name/visibility
patch also leaves the original wire encoding intact. Reordering moves complete
raw fields rather than serializing their projected contents. Removing entries
removes only their complete fields. Unknown interleaved fields, media cue actions,
headers, tags, scheduling fields, and nested UUID/URL data of retained entries
remain in their original encoding. The original document is immutable; rejected
edits do not modify it.

The API deliberately refuses:

- Duplicate node/item identities, absent identities, repeated order entries,
  cross-parent identities, and patches targeting entries removed by another patch.
- Creating nodes/items, changing their UUIDs, reparenting entries, converting
  legacy storage to modern storage, or reordering a mixed legacy/modern collection.
- Structural changes inside smart, Planning Center or placeholder playlists;
  item edits to linked Planning Center/placeholder data; hiding a legacy Cue.
- Removing entries referenced by a retained cue's completion UUID or a known
  playlist-item action, including header actions and the document's live-video or
  downloads playlists. The inner UUID of a modern item's Cue is checked as well
  as the wrapper item UUID. Removals also refuse retained linked metadata whose
  references cannot be completely classified.
- Replacing a known field number using an unrecognized wire type, and relocating
  a URL if doing so would discard opaque external-volume data.
- Presentation paths containing absolute roots, traversal, empty components,
  Windows-invalid punctuation or backslash separators; invalid arrangement UUIDs.

Resource-link editing does not copy or package the referenced presentation and
does not prove that the requested arrangement exists. The caller must supply the
presentation at the exported resource-relative location and use an arrangement
UUID belonging to that presentation. Edits do not rewrite external files that
may reference this playlist; unknown proprietary references cannot be qualified
without original-application validation. Existing IDs are retained for that
reason.

The provided Windows corpus contains two direct child nodes in each of `Library`
and `Media`; the Media nodes contain eight and two modern media items. These
files use omitted/default node type values for their children, so type 0 alone
is not treated as proof of unsupported storage. The private regression test
parses both real files, checks byte-identical no-op export, reverses their child
order, reverses/removes an item in each Media playlist, compares every retained
item's complete raw bytes, removes a whole child node, and compares the retained
node's complete raw bytes.

Run the public playlist tests with:

```sh
cargo test -p presenter-compat playlist::tests --lib
```

With the private copied Windows reference present, run the corpus test explicitly:

```sh
cargo test -p presenter-compat playlist::tests::supplied_native_playlist_trees_reorder_remove_and_preserve_entry_bytes --lib -- --ignored --exact
```

Synthetic tests cover modern and legacy collections, nested unknown fields and
noncanonical varints, reference guards, safe resource relocation, arrangement
clearing, wrong-wire and opaque-volume refusal, duplicate identities, and linked
playlist restrictions. These checks prove the local parser/exporter's behavior.
Opening, editing and saving the exported files in the original ProPresenter
application remains an acceptance gate.
