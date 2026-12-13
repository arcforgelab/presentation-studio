# Shared slide and Stage renderer

`Renderer` shapes text in document coordinates with Parley and rasterizes glyphs
with Swash. The operator canvas, thumbnails, Audience, Stage and PNG export share
that path. Raster resolution changes sampling rather than wrapping or font fit.

Text boxes support horizontal alignment, native top/middle/bottom vertical
alignment and independent left/right/top/bottom insets. Insets reduce the width
used for wrapping and the height available for font fitting. Glyph pixels are
clipped to the remaining content rectangle. The completed object, including its
insets, is rotated as a unit. An exhausted content rectangle is transparent.
`TextMetrics` includes the insets in its reported width and height; byte ranges
refer to the original text. Changing fit, alignment or insets does not rewrite
the source font sizes or styled spans.

Native all-caps capitalization is applied while shaping rather than by rewriting
the editable string. Unicode expansions such as `ß` to `SS`, `ı` to `I`, and `ﬃ`
to `FFI` retain the source span's formatting and map measured line ranges back
to valid source UTF-8 boundaries. Only exceptional changes in byte width or
character count need mapping entries. The projection is reused across bounded
font-fit searches. The editor provides an `AA` toggle with Russian/English help.

The shared RU/EN text toolbar edits vertical alignment and insets as text-box
properties, and its undo history includes them. Hidden slide cards skip image
reads, text shaping and texture allocation. Text raster dimensions and texture
cache allocation retain their existing bounds.

Native property projection can be checked without distributing user files:

```sh
cargo test -p presenter-render
cargo run -p presenter-render --example audit_native_text -- \
  /path/to/ProPresenter/Themes /path/to/private-output
```

The audit compares every imported theme text box with protobuf fields 6 and 8
and capitalization in text attributes field 2,
checks byte-exact no-op native export, changes all text-box properties and
verifies reimport plus byte-exact preservation of RTF and unrelated fields. It
writes aggregate evidence plus a few before/after images rendered by this
application. Those images demonstrate the implemented property behavior; they do
not establish visual equivalence to the original application. Native text
effects, arbitrary paths, media cropping, gradients, other capitalization modes
and platform font equivalence still require separate work and native application
comparisons.
