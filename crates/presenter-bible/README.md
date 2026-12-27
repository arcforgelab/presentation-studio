# Offline Bible library

This module stores user-supplied translations and offers an optional offline installation of the public-domain Russian Synodal Bible. See [the source notice](assets/RUSSYN.md). No service account or network request is needed. The built-in edition is installed only on demand. An existing edition under the same identifier is preserved.

Use `BibleLibrary::install_synodal` for the local edition. `index` supplies books, chapters and their actual verse numbers in source order. `adjacent` crosses chapter and book boundaries.

## API

- `BibleLibrary::open(&directory)` creates `bibles.sqlite3` in that directory.
- `translations()` returns `Translation { id, name, verse_count }` records.
- `import_file(&path)` validates a complete translation, then replaces the same
  translation ID in a SQLite transaction. Failed parsing or installation leaves
  the previous translation and search index unchanged.
- `search(translation_id, query, limit)` returns literal Unicode token-prefix
  matches. Terms use AND; query-language punctuation is quoted; limit is capped
  at 1000. An empty query or zero limit returns no results.
- `passage(translation_id, book, chapter, start, end)` returns an inclusive verse
  range in one chapter, ordered by verse number. Names and supplied aliases are
  matched without case sensitivity, including Russian text.
- `Verse { book, chapter, verse, text }.reference()` returns `Book 1:2`.

## Supported sources

**RVBible packages** are detected by the ZIP header. The file picker accepts
`.rvbible` and allows several local files to be queued. Each edition is
validated before the database transaction starts. An invalid archive leaves
the previous translation and search entries in place. The edition identifier
comes from the abbreviation in `rvmetadata.xml`.

- SQLite packages use one unprotected `.sqlite3` file with the tables
  `ZBIBLE`, `ZBOOK`, `ZCHAPTER` and `ZVERSE`. The reader uses an isolated
  read-only connection in memory. Empty placeholders are omitted and
  subsequent verse numbers are preserved.
- USX packages use `metadata.xml` and one XML file per book in `USX/` or
  `USX_1/`. The catalog determines the order. Identical mirrored parts are
  read once. Conflicting copies, missing books and unsupported verse ranges
  fail the import. Headings and editorial notes are excluded from verse text.
- Only unprotected local editions with license type 0 are supported. If an
  offline permission file is present it must allow offline use. The importer
  reads data in memory and never extracts archive paths to the filesystem.
  Up to 512 entries, 96 MiB of expanded data and 8 MiB per XML part are allowed.
- The 66-book SQLite layout and recognized USX codes share reference aliases
  with the bundled translation. Uzbek apostrophes are normalized for lookup.
  The original spelling is kept for display. Numbering can still vary by
  edition. A missing number is never assigned text from another verse.

Run `cargo test --locked -p presenter-bible` for the synthetic fixtures.
For local editions with John 3:16–18, run
`cargo run --locked -p presenter-bible --example check_editions -- PATH...`.
This example uses an isolated temporary library and prints counts only.

**Zefania XML:** `XMLBIBLE / BIBLEBOOK / CHAPTER / VERS`. Translation ID comes
from `bibleid` or `INFORMATION/identifier`; name comes from `biblename`, `title`
or finally the ID. `bname` provides the display name; `bsname` and `bnumber` are
accepted as lookup aliases. Inline styled elements, notes, escaped characters and
CDATA contribute their text to the verse.

**OSIS XML:** an `osis` root with `osisText.osisIDWork`, optional header title,
`div type="book" osisID="Book"`, container chapters, and either container verses
or matching empty verse `sID` / `eID` milestones. Each verse needs one explicit
`Book.Chapter.Verse` identifier. A book title before its first chapter becomes the
display name while retaining the OSIS code as an alias. Chapter milestones,
bridged/ranged verse IDs and multiple IDs on one verse are rejected explicitly.
Namespace prefixes are supported through local element names.

**JSON:** UTF-8 text in this application format:

```json
{
  "id": "my-synthetic-translation",
  "name": "My synthetic translation",
  "verses": [
    { "book": "Example", "chapter": 1, "verse": 1, "text": "Invented test text." }
  ]
}
```

Whitespace is normalized to single spaces. Style markup is reduced to its text;
notes inside verses are included rather than silently removed. The module does
not yet preserve rich formatting, expose footnotes separately, import copyright
metadata or guess canonical book names absent from the supplied translation.

UTF-8 and ASCII-compatible XML encodings supported by `quick-xml` / `encoding_rs`,
including Windows-1251, are accepted. UTF-16/32 XML is outside this importer.
DOCTYPEs and custom/external entities are rejected; only predefined XML entities
and numeric character references are decoded, with no network/file resolution.

## Bounds and checks

Inputs are capped at 64 MiB, nesting at 128 elements, verse count at 200000, verse
text at 64 KiB, identifiers at 256 bytes and names at 512 bytes. Book/chapter/verse
references must be nonempty and positive; duplicate verse coordinates and
ambiguous aliases reject the whole import. Passage requests are bounded to 1001
verses. SQLite WAL and FULL synchronization are enabled.

Tests cover independent synthetic Zefania and OSIS fixtures, both verse encodings,
Russian Unicode/Windows-1251, mixed text nodes and entities, CDATA, book aliases,
FTS/reopen, replacement without stale results, failed-import preservation, invalid
and malicious XML, input limits and user-readable references.
