# Native interface QA — 27 October 2026

**final result: blocked** for a claim of complete pixel and behavioral parity with
ProPresenter. The visible main-window layout has been ported and the concrete
layout regressions found in this iteration were repaired. Product-wide 1:1
acceptance remains separate from an installable Linux build.

## Reference and normalization

- User image: `/tmp/codex-clipboard-a25829e4-3f73-41a7-9612-d39a8013c706.png`,
  SHA256 `469174a854babc582a87d7ba4af92d0e31930ee0a8537045a425b7a806eec6eb`.
- Source dimensions: 3680 × 2178 px. Application-owned body crop:
  `[112,128,3568,2030]`; normalize at 2 source pixels per logical point to
  **1728 × 951**. The macOS title bar and external black margin are excluded.
- Official structural reference: [Understanding the ProPresenter UI](https://support.renewedvision.com/hc/en-us/articles/360041345954-Understanding-The-ProPresenter-User-Interface).
- Implementation: actual Rust/egui/wgpu windows, not an HTML mockup. Screenshots
  are obtained through the application's native viewport screenshot command.
- QA workspace: `artifacts/qa/iteration4-interface-2026-10-27/fixture/`. The supplied
  slide artwork and cover crops are private comparison inputs. No window or panel
  is rendered as a screenshot. The fixture and proprietary image crops are excluded
  from source and application packages.

The English capture is compared at the same body size. Russian captures validate
translation and clipping; they do not establish the original's Russian typography.
The 1280 × 720 cases validate window adaptation without resizing the source image
and pretending it is the same layout.

## Comparison history

All paths below are relative to `artifacts/qa/iteration4-interface-2026-10-27/`.
Each comparison PNG contains both the source and the implementation in one image.

| Pass | Evidence | Findings and correction |
|---|---|---|
| 1 | `pass1-en/comparison.png`, `pass1-ru/` | P1: media content enlarged the bottom panel and displaced Good Grace. P2: compact preview/transport and incorrect grid width. Fixed bounded child layouts, fixed thumbnail width, independent panel geometry. |
| 2 | `pass2-en/comparison.png`, `pass2-ru/` | P2: doubled row padding, extra section strip, missing media navigation and preview spacing. Fixed 27-point headers/footer, 36-point sections, first-header scroll alignment, real media navigation, frame and clear-group column. |
| 3 | `pass3-release/` | Four native release captures and focused comparisons. P2: early library truncation, media catalog stride, transport line position. Also found saved dimensions shrinking by one point and missing initial live screen configuration. Fixed adaptive title/category widths, outer panel dimensions, bounded transport geometry and first-show initialization. |
| 4 | `pass4-release/` | All four captures pass fixture/live-output assertions. Correct Screen 1 and enabled Stage status. Small-window Audio controls remain visible after adapting list and import areas. Progress line differs by approximately one pixel; remaining catalog stride difference is 11 points, P3. |
| 5 | `pass5-release/` | Final executable, including the stale-media seek guard. Four fresh native captures, complete and focused comparisons, runtime survival and binary SHA256 metadata. |

## Five fidelity surfaces

**Fonts and typography.** Independently licensed Roboto Regular/Bold with Cyrillic
coverage and a DejaVu fallback replace the original macOS font. Source sizes,
hierarchy, bold section names and ellipsis behavior are matched. The final library
columns preserve the primary title before shortening its category. Different font
outlines and antialiasing prevent a pixel-identical claim.

**Spacing and layout rhythm.** Toolbar: 46 points; default library: 172 points;
right column: 510 points; media area: 275 points; presentation headers and grid
footer: 27 points; playlist section header: 36 points; thumbnails: 190 points with
12-point horizontal gaps. Panels resize and retain their outer dimensions.
1280 × 720 Audio regions adapt while preserving the bottom filter. A residual
11-point catalog stride difference in the partially shown July section is P3.

**Colors and tokens.** Main background, source/detail panels, section colors,
selection and preview colors were sampled from the supplied reference. Sidebar
section colors use a 20% blend of the document color over the detail panel; central
headers use the same stored color at full opacity. Live indicators reflect actual
confirmed state, including fresh placeholder screen configurations.

**Image quality and assets.** Native renderer draws real slide and image objects.
The private QA fixture supplies only slide-content and cover regions from the
user's image, at recorded crop coordinates. July covers are known only from the
visible strip. Production packages use their own application icon and licensed
Phosphor control icons. Their shapes differ from proprietary icons in the target.

**Copy and content.** Operator labels, tooltips, menus and added controls are
available in English and Russian. Document names and imported artwork remain
original content. The fixture has 350 ms transitions and no modeled 20-second
presentation timeline; it therefore displays actual values rather than the
reference's `5.0s` and `0:00:20`. Placeholder outputs do not prove physical display
behavior. Catalog browsing is local; ProContent authentication is unavailable.

## Functional checks and limits

Pointer-driven tests cover toolbar actions, F10/Status menus, outline collapse,
repeated playlist occurrences and both languages. Regression tests cover panel
dimensions across new contexts, exact header/footer geometry, clipping, long
catalogs and small Audio regions. Displaying these controls does not edit the
document. Layout preferences are stored separately from workspace data.

Real media tests cover measured stereo levels, pause/resume, seek, end/replay,
decoder failure and retained output. The seek operation carries the rendered
media ID and is rejected after that clip has changed. These are process/runtime
tests; they do not certify external display latency or the dual-4K requirement.

Complete 1:1 acceptance is still blocked by original font/icon differences,
unverified windows/menus/states outside the supplied screenshot, and unavailable
features including destination routing, independent announcement audio/video,
account integrations, recording and streaming. The interface exposes their
availability honestly. Those gaps do not prevent building, installing and
launching the implemented Linux application.


## Итерация 5 — 1 ноября 2026

Новые меню, настройки и редакторы проверены в настоящих окнах Linux: 20 состояний,
EN/RU, 1728×951 и 1280×720. Подробный разбор и хеши:
`artifacts/qa/iteration5-interface-2026-11-01/native-debug-final/visual-review.md`.
Подтверждены исправления скрытого футера Settings/Screens и HiDPI-минимума окна.
В перечисленных снимках после исправлений не найдено новых P1/P2; остаток P3 —
крайняя подпись шкалы Timeline. Поведение меню/черновиков/выделения проверено отдельно
тестами. Это не сравнение отсутствующих эталонных окон macOS.

**final result: blocked for complete ProPresenter pixel/behavior parity.**
Текущее покрытие: `docs/INTERFACE-COVERAGE.md`; проверка:
`docs/ITERATION5-VERIFICATION.md`. Ни один недоступный движок не считается
реализованным из-за наличия пункта меню.
