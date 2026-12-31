# PDF preview backend review

**Keep PDFium for the daily build.** If we try a second engine, start with
a read-only, offline comparison of BloodPDF on pages produced by our own
TeX and Typst fixtures. It is the most interesting candidate for removing
a foreign dependency. MuPDF is the alternative to investigate if a documented
[C library](https://mupdf.readthedocs.io/en/latest/reference/c/index.html)
is more important.

## What the comparison shows

The [PDF Arena panorama](https://pdf-arena.com/panorama/) compares readers
on its own corpus. These are the last aggregate entries for **30 December
2026** for each selected reader in the [published history](https://pdf-arena.com/historial.js).
Using one date matters. BloodPDF has two different versions on that day.
The [overview](https://pdf-arena.com/en/) and
[benchmark source](https://github.com/devruso-php-caca/pdf-arena)
explain the measurements.

| Reader in the Arena | Score | Relevance to Tiptoptyp |
| --- | ---: | --- |
| [H1st0ry](https://github.com/felipe9962/h1st0ry-pdf) 0.1.13 | 97.21% | An interesting reference for failing pages. A new Rust integration would conflict with the freeze. |
| [Fiuu-Boom](https://github.com/javieratomic/fiuu-boom) 0.5.0 | 94.66% | A separate RPG IV toolchain would add a deployment path. |
| [BloodPDF](https://github.com/ikurotime/blood-pdf) 0.3.0 | 89.54% | The language matches. Its documented command emits PPM files and JSON events. |
| MuPDF 1.28.7 | 72.47% | Suitable for a native adapter evaluation, subject to packaging and license review. |
| Poppler 24.04.0 | 59.86% | Test font fallback and dependencies before considering an additional native distribution. |
| PDFium 8206 | 55.68% | Already integrated. We ship [8244](../blood/mac-tools.json), a different build. |
| PDFKit on macOS 26.6.2 | 53.60% | System version varies with the host. Test the oldest supported macOS too. |
| pdf.js 6.5.438 | 51.90% | Would require a separate JavaScript rendering path. |

The scores cannot predict input latency, resident memory or mathematical
typesetting fidelity in this editor. In particular, the difference between
the two PDFium versions is unmeasured here. [Hyssop](https://github.com/nathanhoulamy/hyssop)
is useful as a Mac reader and interaction reference. Its application UI
does not supply the adapter contract below.

## What must work before a change

The [current adapter](../blood/native/pdf.m) opens in-memory revisions,
loads individual pages, renders directly into owned RGBA buffers, and
releases those buffers when a page is dropped. A transparent page must
preserve antialiased glyphs, explicit fills and illustrations against the
editor's own backdrop. A raster-only subprocess would lose that contract
and duplicate work if we kept PDFium around for hit testing.

1. Reuse the same document bytes at equal pixel sizes. Compare small math,
   embedded Type 1 and CFF fonts, missing fonts, CJK, diagrams, gradients
   and scanned pages. BloodPDF's [documented limitations](https://github.com/ikurotime/blood-pdf#qué-le-falta)
   make the font and graphics cases particularly important.
2. Check page sizes, Unicode search and match rectangles, bookmark trees,
   named destinations, internal targets and URI links. Re-run preview
   navigation, equation hover, reverse search, selection and detached zoom.
3. Measure cold open, first visible page, a repeat zoom, a random page
   seek, cancelled builds, peak process-tree memory and return to idle.
   Reject old page replies after a source revision or renderer switch.
4. Check licenses, reproducible offline packaging, code signing and launch
   for arm64 and x86_64. Keep the existing backend selectable until local
   quality and resource measurements justify replacing it.

This review compares published evidence with the current implementation.
It includes no local timing claims about alternative engines.
