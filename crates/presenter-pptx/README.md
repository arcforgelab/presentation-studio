# Editable PowerPoint import

`presenter_pptx::import_path(&path, &managed_assets_directory)` returns `ImportReport { presentation, warnings, extracted_assets }`. `import_bytes(bytes, name, assets_directory)` supports a preloaded bounded package. The source PPTX is read without changes. The converted presentation has no ProPresenter native source marker; it must never be treated as a lossless `.pro` import.

Implemented offline conversion:

- Presentation slide order follows the presentation part's relationship IDs rather than ZIP entry order or slide filename sorting.
- Slide dimensions, object positions, extents and line widths convert from EMU to typographic points; rotation converts from 1/60000 degree.
- Editable text retains paragraphs, line breaks, saved field text and UTF-8 ranges for font size, color, bold and italic. A text box has one font and paragraph alignment in the current core model. Character bullets and percentage line spacing are supported within that restriction.
- Editable rectangle, ellipse and line geometry, direct solid colors, opacity, basic theme colors, font scheme references, and simple solid theme style references are supported. Other preset and custom paths become editable rectangles with a warning.
- Embedded supported raster pictures are copied to a uniquely named managed directory. No archive-controlled name is used as a filesystem destination. Reused images share one managed file.
- Slide-layout/master placeholder geometry and saved text defaults are inherited when a slide object omits them. Non-placeholder master/layout objects retain their draw order before slide objects. Nested groups flatten their translation and scale with a depth limit.
- Saved speaker notes and basic fade duration are imported.

Warnings identify skipped or simplified content: charts, tables, SmartArt, OLE, VBA, media playback, animations, automatic slide advance, crop/reflections, unsupported image formats, picture/theme-referenced/gradient backgrounds, custom/advanced geometry, effects and fills, typography outside the core model, dynamic fields and hyperlinks. PowerPoint fonts are referenced by family name and are not copied. This importer does **not** claim PowerPoint visual equivalence or support `.ppt`, `.pptm`, encrypted Office files, PowerPoint export or Office automation. A ZIP that happens to have a `.pptm` filename must not be accepted by the UI's PPTX route; VBA parts in an otherwise valid package are reported and never executed.

Limits: 256 MiB compressed input, 512 MiB declared uncompressed content, 128 MiB per part, 16 MiB per XML part, 4096 ZIP entries/slides, 250000 XML nodes per part, 100000 source shape nodes and 32 nested groups. ZIP entry names, duplicate case-folded names, symbolic links and internal relationship traversal are rejected. OPC package-root `/ppt/...` targets and in-package `../media/...` targets are supported. DTD/entity declarations are refused. External relationships are never fetched. A failed conversion removes its staged media, including when an error occurs after the first picture.

The independently constructed OOXML fixture tests cover saved run styles with Cyrillic byte ranges, XML/ZIP bounds and traversal, slide ordering, inherited placeholders/theme colors, editable shapes, external image refusal, image relinking, original-file preservation and cleanup after late failure. Native PowerPoint rendering and native reopen/save acceptance still require validation on Windows/macOS.

Primary format references:

- [Microsoft: Working with presentations](https://learn.microsoft.com/en-us/office/open-xml/presentation/working-with-presentations)
- [Microsoft: Working with slide masters](https://learn.microsoft.com/en-us/office/open-xml/presentation/working-with-slide-masters)
- [Microsoft: Structure of a PresentationML document](https://learn.microsoft.com/en-us/office/open-xml/presentation/structure-of-a-presentationml-document)
- [Microsoft: Open Packaging Conventions relationship target mode](https://learn.microsoft.com/en-us/windows/win32/api/msopc/nf-msopc-iopcrelationship-gettargetmode)
- [Microsoft: Introduction to DrawingML, ECMA-376 primer](https://download.microsoft.com/download/e/1/4/e14fb96f-83b8-4a2a-84db-7fa8acbe061a/Office%20Open%20XML%20Part%203%20-%20Primer.pdf)

Run `cargo test -p presenter-pptx --locked` and `cargo clippy -p presenter-pptx --all-targets --locked -- -D warnings`.
