# UI test promotion audit

This index covers the September and October 2026 migration to native journeys.
For current commands and coverage see [desktop journeys](desktop-ui-journeys.md).
The [original audit](https://github.com/clvnkhr/tiptoptyp/blob/1ff01d5d5866e62b3b56082c20606b76e9a8c0e6/docs/desktop-ui-audit.md)
preserves the full test mapping, failure investigations and build receipts.

## Promoted interaction contracts

| Area | What the native journey establishes | What the narrower tests establish |
| --- | --- | --- |
| Editing and folding | Physical shortcuts, caret restoration and selection across undo | Scalar offsets, nested folds, revision ownership and atomic edits |
| Find, completion and settings | Keyboard commands reach the active child and return to its owner | Stale replies, invalid drafts and focus handoff sequences |
| Tabs, file versions and Git | Open, drag, compare, restore and cancel with the correct file active | Identity, atomic writes, dirty tabs, diff ranges and source snapshots |
| Explorer, tables and terminal | Real wheel, divider, focus and pane changes survive repeated use | Clipping, hit areas, scroll preservation, grid parsing and terminal protocol |
| Preview and output | The requested renderer becomes ready, shows visible ink and handles native input | Replacement races, malformed artifacts, page geometry and cache bounds |
| Windows and themes | Activation, focus, native lifecycle and frame stability | Host flags, framebuffer alpha, screenshot freshness and decoding |

## Execution evidence

The runner records binary identity, actions and completed journeys in
`.tiptoptyp/desktop-ui-tests/run-*/result.json`. An interaction receipt
cannot establish the appearance of a composed window. See
[viewport capture limits](ui-qa-screenshots.md) and the
[performance measurements](performance.md) for the other evidence types.

## Buffered Tinymist mode acceptance (9 October 2026)

`partial_preview` passed on build `1de1cf7896a4-dirty.1791556459` in
`run-sy9mviyc`. The executable SHA-256 was
`1f95c4d6ce77b34db7bcdcc786b9a449d9f1fb4933ae575f5bed442be030be9a`.
On the 48-page fixture, 1–2 pages were visible, 4–6 populated in partial
mode and 48 populated in full mode. The first page could legitimately be
empty offscreen. Readiness therefore checks ink on visible pages.
[Standalone timings](preview-partial-rendering.md) used a separate build.

## Table imports (11 October 2026)

The optimized `tables` journey passed on Apple Silicon running macOS 14.6.1
in `run-en41ar8p` with build `1de1cf7896a4-dirty.1791721435`, executable SHA-256
`bc55a7e8c758c13b27d2e153e18e42aef5813cbd124bc7420036b8f5789e9976`.
The fixture started without `siunitx` and covered Cancel, Apply, Undo, Redo
and repeat Apply. Package order, deduplication and cursor remapping remain
covered separately. See [table editing](table-editor.md).
