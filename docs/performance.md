# Performance workflow

## Repeated Undo and Redo (15 December 2026)

Run `cargo test --locked --bin tiptoptyp -- editor_history_frames_probe --ignored --nocapture`.
The test restores and verifies every source and galley, including the final
character. On Apple silicon, macOS 14.6.1, we used the optimized test profile
with debug info, the 850 × 500 egui test viewport, default theme and test
fonts, a simulated 60 Hz clock, editor effects off and four warmup frames.
The fixture contains 1,600 distinct lines of prose and inline math (92,180
ASCII bytes). After 48 single-character edits, each run measures two passes
of 48 undos followed by 48 redos, for 192 editor frames per language.

| Language | Original median / p95 (ms) | Final medians (ms) | Final p95s (ms) |
| --- | --- | --- | --- |
| TeX | 9.783 / 11.679 | 7.732, 7.111, 7.699 | 9.385, 9.123, 9.464 |
| Typst | 12.231 / 13.987 | 6.723, 6.718, 6.692 | 8.087, 8.202, 7.933 |

These are local wall times from the history command through one editor frame.
They exclude native event delivery, background services and PDF rendering.
No build was active during the baseline or final measurements. The TeX maximum
reached 21.961 ms in the second run. Intermediate versions still took about
12.6 ms for TeX and 16.8 ms for Typst. Timing individual stages exposed
whole-document directive matching and repeated syntax walks. The final
version checks candidate comment lines, skips single-line scope subtrees
and reads bracket offsets directly from borrowed syntax nodes. It also reuses
unchanged paragraph layouts. During key repeat, only the current revision is
sent to deferred services when the run settles.

## Application memory footprint (6 December 2026)

The bundled grammar service releases Java after a check and its suggestions
have been quiet for 60 seconds by default. Set **Java idle timeout** under
**Grammar & spelling → LTeX+ setup and configuration** to change the delay.
The editor keeps the diagnostics and their actions. The next changed snapshot
starts a new server in the same workspace.
An open document with a recent check keeps its warm server. The bundled Java
heap starts at a 640 MiB ceiling and can retry once with a 1 GiB ceiling after
exhaustion. Parking drops the served source snapshot. Custom Java options and
custom launchers retain their own settings.

| One-window workload | Before | After | Reduction |
| --- | ---: | ---: | ---: |
| Plain-text editor | 286.3 MiB | 186.0 MiB | 35% |
| LaTeX with grammar warm, PDFium preview | 1,572.8 MiB | 907.0 MiB | 42% |
| Typst with grammar warm, interactive partial preview | 1,521.2 MiB | 885.8 MiB | 42% |
| LaTeX after a 25-second pause | 1,572.7 MiB | 224.4 MiB | 86% |
| Typst after a 25-second pause | 1,519.7 MiB | 216.8 MiB | 86% |

These are matched medians of five physical footprint readings on Apple M2
Max macOS 14.6.1, using the same optimized development profile, 1400 × 883 pt
viewport, theme, renderer and bundled tools. Totals sum the editor and its
descendant processes. Shared system services, including WebKit XPC helpers,
are outside the total. This run used the original 20-second idle timeout.
Warm samples start five seconds after the preview and
initial grammar result are ready. The first saved change after retirement took
7.3 seconds in LaTeX and 9.7 in Typst to become current in grammar, versus
about 1.1 seconds with the previous retained JVM. The grammar check runs
independently of editing and preview compilation. The
[app memory measurement receipt](performance-results/app-memory-2026-12-06.json)
records the binaries, fixture hashes, individual samples and recheck results.

## Unfocused document windows

By default, a document window releases its TeX language services, LTeX+
process and Harper checker after 60 seconds without focus. In **Settings →
Editor**, change **Reduce memory after** or turn off **Reduce memory in
inactive windows** to disable window-based parking. Visible source,
diagnostics and PDF pages stay in place while parked. The window
still handles saves, file changes and live preview updates. Inspection
builds expose `background_activity` to distinguish the delay from a parked
window.

A live inspection of the previous release on the same Mac measured
approximately 763 MiB of physical footprint across three open Retina
windows. Thirteen full-window native graphics surfaces accounted for
266 MiB. Six TeX helper processes accounted for about 155 MiB separately.
The Java process had already exited. The app was foreground during the
measurement.

A separate desktop test used one LaTeX fixture and the same process across
focus loss and recovery. TexLab and Badness were present at 48 seconds, and
both had exited at 65 seconds before inspection woke the window. The
visible PDF, source fingerprint and diagnostic counts were stable.
The editor measured 200.8 MiB focused and 206.4 MiB parked. The two helpers
used 15.4 MiB before retirement, giving a combined change from 216.2 MiB
to 206.4 MiB for this fixture. Refocusing restored both helpers and kept
the PDF ready.

Once parked, the source pane, local Explorer and terminal grid can replay
cropped native-resolution images. Lossless Zstandard storage preserves every
pixel, including the window's original alpha. The compressed image budget
is 2 MiB per pane and 8 MiB across all windows. A capture or repaint uses
at most 32 MiB of temporary raw pixels for one pane. Replay releases its
texture and framebuffer after the draw.

The source releases shaped text, syntax, coordinate and inline-hint caches.
One scroll anchor and the current source counts and caret position preserve
the layout. The terminal releases glyph, row and copied Find caches and
pauses grid publication. Its PTY and scrollback keep running. The visible
PDF stays live. Focus, input and geometry changes restore the live controls
directly from the local session, including unsaved source and Undo history.

A native `parked_panes` run used one LaTeX window at 1400 × 883 points and
2× scale on macOS 14.6.1. Both samples came from the same optimized
development build and process, with the editor, terminal and PDFium preview
open. The journey used a 0.5-second delay and sampled physical footprint
shortly after focus loss in each mode.

| Background mode | Editor | Editor and descendants |
| --- | ---: | ---: |
| Parking disabled | 290.9 MiB | 829.3 MiB |
| Parking enabled | 287.8 MiB | 289.4 MiB |

Java accounted for 517.9 MiB in the disabled sample, before its independent
idle timeout. The remaining savings include TexLab and Badness. This is a
single window and a single paired run. Shared system services and their
graphics resources are outside the totals. The same run verified that the
PDF retained its exact zoom and the first keystroke replaced the preserved
selection in the unsaved source.

## Source history and TeX staging (6 December 2026)

The source editor keeps its branching history in the document. Its egui
widget retains at most one settled undo snapshot. In three paired Apple
Silicon runs of the egui 0.36.2 Undoer, 60 settled edits to a 1.05 MiB source
buffer reduced median peak process footprint from 68.9 MiB to 5.0 MiB.
The standalone probe measures the widget's duplicate history.

Undo checkpoints stream into bounded compressed archives. One private
BibLaTeX package snapshot per open TeX document lets successive compiles
reuse about 2 MiB of package files in the tested TeX Live installation.

## Idle document caret (5 December 2026)

A focused egui 0.36.2 text field received one insertion, then no input. A
matched headless trace followed egui's requested wakeups over 61 seconds of
virtual time with a 16 ms minimum simulated refresh interval. The default
caret requested 369 passes and triggered the 60-second redraw notice. The
bounded caret requested 33 passes and painted its final steady caret at 5.015
seconds. Continued redraws from other sources still reach the monitor.

The trace uses an optimized Rust 1.98.1 test harness on Apple Silicon macOS
14.6.1. It measures repaint scheduling and excludes native composition and
CPU timings. Replay it with
`cargo test --bin tiptoptyp focused_text_edit_stops_repainting_after_the_caret_settles -- --nocapture`.

## Compressed edit history (5 December 2026)

An optimized standalone Rust probe on Apple Silicon macOS 14.6.1 used a
99 KB UTF-8 TeX buffer. After 500 standalone edits, the updated history
retained 210 checkpoints. The previous history retained 101.

| Core workload | Before median | After median |
| --- | ---: | ---: |
| Mid-document insertion, snapshot creation, and record | 4.66 µs | 8.22 µs |
| Warm alternating eight-step Undo/Redo | 1.77 µs | 1.65 µs |
| Eight-step Undo across distinct destinations | 5.37 µs | 5.45 µs |

The probe measured core history storage and restoration. The
[measurement receipt](performance-results/compressed-edit-history-2026-12-05.json)
records the exact source, compiled revisions, and interleaved samples.

## TeX number hints (4 December 2026)

The editor reuses measured TeX numbers for the same document, compiled
artifact, index and font. It paints hints only in visible source rows and
uses the normal text layout cache for their spacing.

Cloning and laying out a warm 71 KB TeX input took a median of 461 µs without
spacing and 578 µs with 100 reserved hints. The paired median difference was
115 µs on Apple Silicon macOS. The
[number hint receipt](performance-results/tex-number-hints-2026-12-04.json)
records the matched layout workload. The measurement covers the warmed layout
path and excludes drawing, compilation and cold shaping.

The same fixture with a Unicode insertion retained all 100 badges in the
typing frame. The previous typing frame reserved zero badges. On Apple
Silicon, the warmed layout median rose from 302 µs to 507 µs, with a paired
median difference of 202 µs. The [typing-frame receipt](performance-results/tex-inline-hints-edit-2026-12-05.json)
records the projection and layout timings.

## Held Undo and Redo (4 December 2026)

The editor consumes every repeated key press and walks the existing history
tree in order. Each batch publishes one source snapshot and caret, with one
set of editor and preview updates.

An optimized core replay on Apple Silicon macOS 14.6.1 used a 99 KB UTF-8 TeX
buffer with 80 edits. It alternated eight Undo steps and eight Redo steps.
The median per eight-step batch fell from **15.27 µs to 1.90 µs**. The final
buffer length and caret matched. This measures history traversal and buffer
updates, excluding UI input, editor layout and PDF compilation. The
[history receipt](performance-results/history-repeat-2026-12-04.json) records
the samples and workload.

## Iterative TeX and PDFium (3 December 2026)

Tectonic can reuse the compiled preamble for documents with literal
`geometry` margins before BibLaTeX. A bounded early check skips the
speculative pass when it finds a known local bibliography change. The
launcher still checks the generated BCF and actual bibliography inputs before
reusing any Biber output.

| Tectonic CLI workload | Before median | After median |
| --- | ---: | ---: |
| Warm prose edit with Geometry and BibLaTeX | 1,153 ms | 278 ms |
| Bibliography data changed | 3,373 ms | 3,219 ms |

The warm-prose comparison ran 12 interleaved measured triples after two
warmups, with a minimal article control at 205 ms. The two bibliography lanes
replayed Biber output and produced identical word and page geometry, auxiliary
files and control data. The changed-data comparison ran real Biber and
confirmed the new bibliography text in the PDF. Both used Tectonic 0.17.0,
BibLaTeX 3.20 and Biber 2.20. The
[warm-prose receipt](performance-results/tectonic-geometry-2026-12-03.json) and
[changed-data receipt](performance-results/tectonic-changed-bibliography-2026-12-03.json)
retain individual samples and the timing boundaries.

The native replay measured the time from a Quartz keystroke to a resident
PDFium page for the edited revision. Both builds used the opt-level 1
development profile, Catppuccin Latte, and a 1400 × 884 viewport on the same
M2 Max. Each run had two warmup edits and five measured edits.

| Native edit-to-PDF workload | Before median | After median |
| --- | ---: | ---: |
| Minimal article | 336 ms | 327 ms |
| Geometry and BibLaTeX | 1,288 ms | 423 ms |

The bibliography replay launched Biber zero times during the measured edits.
The [native receipt](performance-results/tectonic-native-iterative-2026-12-03.json)
includes startup separately, with binary hashes, raw edit samples and the
inspection boundary.

An open TeX preview submits the immutable revision snapshots already held by
the editor. The entry and unsaved overlays can share their bytes with the
compiler without copying each buffer into a new request. The centered compile
spinner uses the toolbar gear's 33 ms repaint interval while visible. Its
painted geometry is unchanged, and compiler completion still wakes the view
immediately.

The PDFium worker renders into the final display image and applies the comfy
palette in place. Scrolling retains matching page textures when adjacent
viewports overlap. Pages are eligible for reuse only at the same artifact
revision, scale and palette.

| PDFium worker workload | Before median | After median |
| --- | ---: | ---: |
| Changed dense page, white, 2.50 physical px/pt | 8.07 ms | 6.60 ms |
| Changed dense page, comfy, 4.29 physical px/pt | 26.04 ms | 20.34 ms |
| Two visible pages with one resident, 2.50 physical px/pt | 18.77 ms | 7.65 ms |
| Two visible pages with one resident, 4.29 physical px/pt | 47.95 ms | 18.54 ms |

The optimized worker comparison used real Tectonic PDFs, PDFium 7881 and
matched output on Apple Silicon macOS 14.6.1. Each workload had four warmups
and 13 interleaved pairs. The compared output matched pixels, text, links and
page geometry. The [PDFium receipt](performance-results/pdfium-edit-scroll-2026-12-03.json)
records the raw samples. Worker timings exclude compilation and GPU presentation.

## Held Backspace and completion rebasing (3 December 2026)

The source editor handles queued plain Backspace repeats in one layout pass.
Each press still passes through the buffer's Unicode and delimiter-pair
handling. Mixed input, modified shortcuts and selections use the normal event
path. Editor features share the revision's immutable source and the Typst
syntax tree already produced by highlighting.

A headless source-editor replay sent six Backspace presses in one frame on a
95 KB Typst document. In the matched opt-level 1 test profile and 850 × 500
viewport, the median dropped from **56.69 ms to 19.34 ms**. Both paths produced
identical source, caret and layout text. The
[editor frame receipt](performance-results/editor-backspace-2026-12-03.json)
records the 11 interleaved pairs, settings and workload. This measures the
editor frame on the CPU, excluding native input and preview rendering.

A matched component probe rebased 128 completion candidates after a deletion
near EOF. Both versions ran with Rust 1.98.1 at opt-level 3 on Apple Silicon
macOS 14.6.1, with two warmup samples and 11 interleaved measured pairs.

| Completion fixture | Before median | After median |
| --- | ---: | ---: |
| 162 KB ASCII with LF | 114.576 ms | 0.604 ms |
| 174 KB Unicode with CRLF | 109.254 ms | 0.751 ms |

Rebasing validates candidate edits against one source index and uses one
destination index to map their coordinates. All 128 candidates matched in
each fixture. Both versions rejected stale text, invalid positions, split
surrogates and overlapping edits. These timings isolate editor-side
completion processing. The [measurement receipt](performance-results/completion-rebase-2026-12-03.json)
contains the individual samples, fixture details, compiler flags and hashes.

## Tectonic warm prose edits (2 December 2026)

The same native replay measured Quartz typing through a new resident PDFium
page on an Apple M2 Max with macOS 14.6.1. The app used the opt-level 1
development profile, Catppuccin Latte, and a 1400 × 885–886 viewport. Each fixture
opened in a fresh process and ran two warmup edits and five measured edits.
The bibliography fixture used Tectonic 0.17.0, BibLaTeX 3.20 and Biber 2.20.

| Run | Minimal article median | Bibliography article median |
| --- | ---: | ---: |
| Baseline | 324 ms | 1,246 ms |
| Updated, minimal article first | 377 ms | 527 ms |
| Updated, bibliography article first | 403 ms | 687 ms |

Median bibliography latency fell by 45–58%, with zero Biber launches on
measured edits. The updated median gaps were 150 ms and 284 ms. The
compiler trace identified repeated BibLaTeX initialization and repeated
launch of a newly written replay script. The tab prepares the supported
preamble after a successful build and keeps a stable launcher. Tectonic
still generates the control and auxiliary files and renders the current
document. Package overrides and unsupported preambles use the full build.

An exploratory cache-only run gave medians of 326 ms and 401 ms. The
shipped build preserves ordinary resource discovery, including optional
lookup of resources outside the cache. A separate alternating probe that
isolated bundle prefetch improved the median by 8 ms, with overlapping
sample ranges.

The [measurement receipt](performance-results/tectonic-warm-biber-2026-12-02.json)
records individual samples, build hashes, separate startup times, and
verification results.

## Tectonic live edit latency (1 December 2026)

The native replay measured from the Quartz keystroke to a fresh, resident
PDFium page. It used Tectonic 0.17.0, the opt-level 1 development build with
desktop inspection enabled, and the same Catppuccin Latte theme and
1400 × 885 viewport on an Apple M2 Max running macOS 14.6.1. Each run opened a
fresh app process, warmed with two edits, and timed five visible prose edits.
The Biber fixture ran Biber 2.20 with BibLaTeX 3.20 and a private extraction
cache.

| Workload | Before median | After median | Reduction |
| --- | ---: | ---: | ---: |
| One-line LaTeX article | 0.396 s | 0.281 s | 29% |
| LaTeX with Biber | 4.053 s | 1.015 s | 75% |

Tectonic renders a fresh PDF for every edit. It reuses eligible auxiliary
files, and Biber output is reused only when the generated control file and all
declared local bibliography inputs match. The Biber fixture launched Biber
once per baseline edit and zero times per updated edit. An autosave of a TeX
buffer already covered by the compiler no longer restarts that build.

The plain fixture fell short of the 50% target. Its seeded CLI build took
0.211 s before app and renderer overhead, against a 0.198 s target for the
whole edit. Native process samples identified eager font-map loading in
Tectonic's PDF conversion. A separate exploratory build with a larger
font-map hash table reduced that local CLI measurement by about 12%.

The [measurement receipt](performance-results/tectonic-edit-preview-2026-12-01.json)
records all samples, first-open times, build hashes, and the real Biber and
native journey results.

## Tectonic bibliography edits (1 December 2026)

A native edit replay used the bibliography fixture on an Apple M2 Max with
macOS 14.6.1, Rust 1.98.1, and the same opt-level 1 development profile,
Catppuccin Latte theme, 1400 × 885 viewport, and PDFium renderer in both runs.
The fixture launcher reproduces the Biber startup error on the default cache
and runs real Tectonic 0.17.0 and Biber 2.20 with the private cache.

After one warmup edit, median edit-to-ready time over three edits fell from
**28.94 s to 8.05 s**. Each baseline edit started Biber three times and created
a fresh extraction directory. Each fixed edit started Biber once and reused
the directory from the initial successful build. The timings include debounce
and preview readiness. Startup samples and build hashes are in the
[measurement receipt](performance-results/tectonic-biber-open-document-2026-12-01.json).

## Tagged TeX blocks and Git hunks (1 December 2026)

The tagged-block probe used Rust 1.98.1 on Apple Silicon macOS 14.6.1
with the optimized dev profile, dark built-in syntax theme and a 28,350-byte
TeX payload. Both paths appended the same highlighted sections to an editor
layout job. After three warmups per path, 21 interleaved samples gave median
times of **558.8 ms** for Syntect reparsing and **0.40 ms** for reusing the
payload layout. The probe isolates syntax layout work. Cold highlighting and
the full editor frame have separate costs. Large fences retain their exact
text and use the raw style beyond the bounded prefix.

The Git diff probe used the same profile and a 4,000-line file with 24 edits
and one warmup. The former Git subprocess comparison took **353.8 ms** total.
The shared in-process alignment and hunk generation took **7.7 ms** total.
Run the opt-in probes with `cargo test --bin tiptoptyp -- --ignored --nocapture
--test-threads=1 tagged_tex_payload_measurement document_diff_measurement`.

## Build invalidation and TeX table lookup (19 November 2026)

The build script no longer watches the Git index or unrelated loose refs, and
its Git queries leave the index untouched. It watches the active revision and actual
build inputs instead. A non-inlined version getter limits propagation of the
changing build identity into UI code. See [build identity](build-identity.md).
On macOS, ordinary Cargo runs and tests automatically prune older finalized
incremental caches after the child exits, retaining the newest session per crate
and protecting active caches with compiler-compatible locks and anchored
directory handles. This is a required disk-space constraint. Cleanup uses bounded
target-directory discovery; see the controls and dry run in the [README](../README.md).

Controlled local build measurements used the same Rust 1.98.1 compiler,
`cargo build --locked --bin tiptoptyp --timings`, dev profile (opt-level 1,
debug 2, incremental), and two build jobs on an M2 Max / 32 GiB / macOS 14.6.1.
Only the indicated input's modification time changed between prepared builds.

| Prepared build operation | Before | After |
| --- | ---: | ---: |
| Git index modification time only | 42.23 s | 0.50 s |
| Build-script modification time only, refreshing identity | 40.78 s | 22.88 s |
| Unchanged build immediately after that identity refresh | 39.67 s | 1.00 s |

The index-only after run retained the exact executable hash; the identity run
changed its compiled version. These are single controlled samples, not
cold-build or arbitrary source-edit speedups. An initial dependency-feature
cache miss (134.62 s) and the changed-source preparation (116.20 s) are excluded
from the comparison. True no-op builds already existed before this change
(1.22 s); the fix removes spurious invalidation rather than claiming every
previous build recompiled.

TeX table selection now builds an index once per document revision and retains
the selected table model while the caret stays in it. A balanced interval query
finds the innermost candidate without scanning the whole source again. Package
metadata is collected lazily once per revision. Edits, document-owner changes
and language transitions invalidate the relevant state; unsupported inner
tables still reject selection rather than falling back to an outer table.

The optimized component probe uses the actual production scanner, index and
parser, with identical synthetic documents and caret sequences before/after.
It runs three rounds in AB / BA / AB order, with three warmup batches and nine
measured batches per process. Each batch has 32 queries. The table below reports
medians of process medians; cold index construction plus first selection is
separate from repeated caret queries.

| Workload | Warm before | Warm after | Cold before | Cold after |
| --- | ---: | ---: | ---: | ---: |
| 1 MiB, no tables | 1.16 ms | <1 µs | 0.83 ms | 0.75 ms |
| 1 MiB, caret moves within one table | 2.53 ms | <1 µs | 2.51 ms | 1.67 ms |
| 5,000 sibling tables, changing selection | 1.25 ms | 1.55 µs | 1.14 ms | 1.15 ms |
| Unsupported inner table | 0.33 ms | <1 µs | 0.33 ms | 0.16 ms |

The stable-caret control is unchanged and near measurement overhead. Very small
warm measurements are also near that floor; no nanosecond speedup ratio is
claimed. Dense-table cold construction is effectively comparable, not faster.
All 960 complete table-model comparisons against the historical parser passed
outside timing. Deterministic tests protect bounded query work, model reuse,
package freshness and ownership/revision invalidation.

Reproduce the component measurement without compiling the full GUI:

```sh
python3 scripts/bench_tex_table_lookup.py --before-ref 585b42d --after-ref 98b90c0
```

The script checks the pinned compiler, builds both probes at opt-level 3 and
retains sources, hashes, fixtures, carets, binaries and raw batches in a fresh
`.tiptoptyp/profiles/tex-table-lookup-*/` directory. Do not run builds or another
profiler concurrently. Viewport and theme do not apply to this pure operation.
The probe excludes editor layout, drawing, providers, startup and native input;
it does not establish whole-app typing latency or a cross-platform guarantee.

The committed [measurement receipt](performance-results/build-and-tex-table-cache-2026-11-19.json)
records the environment, exact summaries and local raw-artifact locations.
Those ignored artifacts retain the original Cargo timing reports and probe
samples. Whole-app profiling remains a separate workflow below.

A separate build experiment could isolate Detypify's Tract model loading and
execution from `src/handwriting.rs` in an opaque library crate, so unchanged
inference code can be reused across app/test builds and ordinary UI edits.
There is no measured gain for that proposal yet. First distinguish application
code generation, monomorphization, linking and peak memory with Cargo timings
and compiler self-profiles; keep compiler, optimization, jobs, features and
dependency cache state identical. Normal/test feature unification matters:
`tiptoptyp-core/test-support` can cause a plain build after tests to rebuild
dependencies. Preserve inference outputs and worker lifecycle tests if pursuing
the experiment, rather than exposing Tract types across the new boundary.

## Historical PDF thumbnail probe (23 September 2026)

Hayro was subsequently removed; see [the PDFium thumbnail consolidation](hayro-removal.md)
for the current implementation and its validation.

On macOS 14.6.1 arm64, the same three-page `manual-tests/typst-preview.typ`
PDF was rendered at a 720-pixel long edge, white background, four consecutive
runs with warm filesystem caches. The old external Poppler executable plus PNG
output took 79.75, 55.69, 55.62 and 56.16 ms. The in-process Hayro path in an
optimized Rust release test took 3.96, 2.24, 2.13 and 2.04 ms. Both produce
508 × 720 pixels; the new path returns RGBA and avoids process/PNG transport.
Thus these are timings of the respective utility operations, not isolated
renderer benchmarks or whole-app latency measurements. The first Hayro run
is cold within the process; later runs warm code/data caches but create a new
PDF and render cache. No desktop viewport/theme applies to this worker probe.

The fixture PDF/hash, baseline metadata, complete after log and bundled-library
audit are retained in `.tiptoptyp/profiles/pdf-utilities-followup/`; the rendered
PNG was inspected. Repeat with `TIPTOPTYP_PDF_PROBE=/absolute/file.pdf cargo test
--release --bin tiptoptyp pdf::probes::thumbnail_probe -- --ignored --nocapture`.
This small document establishes neither large-document throughput nor a
cross-platform performance guarantee. Cancellation remains between pages, not
within an active page render. No extra worker or idle repaint loop was added.

Performance is a continuing review requirement; see [the working agreement](../AGENTS.md#performance-working-agreement).
Measure before optimizing, preserve comparable evidence, and protect the cause
with deterministic tests. Completing the profiling setup does not mean every
subsystem has been optimized.

For failed tab gestures, use the bounded, opt-in [tab drag diagnostics](tab-drag-debugging.md).

## One-command native runs

Prerequisites: a desktop session, the normal Rust development dependencies,
the pinned sidecars installed by
`cargo xtask fetch-sidecars`. The runner checks prerequisites; it does not download
tools or silently switch to a different sampler when one fails.

```sh
cargo xtask profile --scenario settings
cargo xtask profile --scenario large --sampler none
cargo xtask profile --scenario find --warmup 5 --seconds 30 --skip-build
cargo xtask profile --scenario multi-window --warmup 8 --seconds 8
cargo xtask profile --scenario hover-scroll --warmup 0 --seconds 2 --sampler none
cargo xtask profile --scenario tabs-switch --warmup 0 --seconds 2 --sampler none --skip-build
cargo xtask profile --help
```

The runner builds `target/profiling/tiptoptyp` with release optimizations, debug
symbols, the `profiling` feature, and frame pointers. The first build can take
several minutes. `--skip-build` reuses the binary and records its hash, but cannot
prove that it matches the current source or was built with those flags. Omit it
after code changes. Normal release packaging is unchanged. The Cargo settings
follow the official [custom-profile documentation](https://doc.rust-lang.org/cargo/reference/profiles.html)
and rustc's [frame-pointer option](https://doc.rust-lang.org/rustc/codegen-options/index.html#force-frame-pointers).

`--binary PATH` profiles a preserved optimized binary without rebuilding it,
while retaining its actual path and hash in metadata. This allows interleaved
baseline/after repeats without modifying the working tree or overwriting the
current executable. As with `--skip-build`, record that binary's build provenance;
the runner cannot infer it from the current source. Do not run builds or other
profiling sessions concurrently with a measured workload.

Every run creates a fresh, Git-ignored `.tiptoptyp/profiles/<unique-run>/` with an
isolated document/workspace. The existing non-persistent UI QA scenes supply
fixed initial window sizes, Catppuccin Latte, and fixture state; your files and
saved Settings are not used as the workload. Profiling supplies eframe with a
fresh `app-state/` directory, isolating reads as well as writes. Do not resize,
type, or move the pointer over the app during an idle comparison. Record display
scale and any manual interactions alongside the artifacts.

A local `typst.toml` bounds app project discovery. The child process receives a
Git discovery ceiling and no inherited `GIT_*` overrides, so it cannot profile
the surrounding development checkout accidentally. These are non-Git fixtures;
repository status/indexing needs a separate, controlled repository workload.

| Scenario | Initial workload |
| --- | --- |
| `main` | Small document, split editor/preview |
| `settings` (default) | Same document with Settings open |
| `find` | Find/replace controls open |
| `fonts` | Settings font picker open, deterministic sample font |
| `hover` | Function-hover native popup above the editor |
| `hover-scroll` | Function-hover popup with bounded anchor, settle, wheel-scroll and pointer-away phases |
| `large` | 5,000 Unicode comment lines and 100 definitions, over 300 KB of source; short rendered PDF |
| `tabs` | Three deterministic tabs with the first tab retained as the designated preview |
| `tabs-switch` | Three-tab fixture with bounded pointer clicks on the second, third and first tab |
| `pdf` | A deterministic 40-page A6 PDF opened through the asset-preview path |
| `no-window` | Capture the small document, then close it through the retained-root lifecycle before warmup; no document windows remain |
| `multi-window` | The small isolated document opened in four independent document sessions; three secondary native windows are created once before warmup |

These are **steady-state starting points**, except for the two explicitly named
active scenarios. The idle scenes do not automate typing or scrolling. For an
active workload, choose a longer duration, wait for warmup, perform a repeatable
sequence in the disposable fixture, and record that sequence. Do not mix its
results with idle runs. The large-source case isolates source scaling; it does
not establish preview scaling.
QA helpers remain active (including deterministic font-picker fixture setup);
use the samples to distinguish fixture overhead and confirm suspected production
hot paths in an ordinary app launch before changing them.

For active interaction runs, use `hover-scroll` for hover-then-scroll dismissal
and `tabs-switch` for repeatable tab selection. These scenarios inject only
bounded egui pointer/wheel events after measurement begins; `summary.json`
records phase names, event counts and repaint locations without source contents.
The phase clock advances in fixed 64ms logical ticks per delivered root frame,
so a stall cannot create a burst of catch-up events; an incomplete phase remains
visible in the phase ledger instead of being mistaken for a completed workload.
Use `tabs` for manual tab reordering and `pdf` for manual scrolling through the
multi-page asset preview. The active scripts remain separate from idle runs, so
an unattended idle profile still protects idle repaint behavior.

The `no-window` scenario sets `TIPTOPTYP_PROFILE_NO_WINDOW=1` for the profiling
build. It performs one document-close transition after capture, not repeated
synthetic frames. The normal profiling deadline still quits the process.
Compare worker waiting stacks and retained service threads as well as UI spans:
eframe already suppresses editor painting when all native windows are hidden,
so an empty span report alone does not establish that document services stopped.
See [the dormant-host results](multi-window-audit.md#dormant-host-lifecycle-todo-160).

The app finishes its initial QA capture, signals readiness, warms up (default
3 seconds), measures for 10 seconds, and closes after a 2-second grace period.
Initial capture frames are excluded from the timing summary. Warmup is time-based,
not a guarantee that all background startup work has settled; increase it when
checking idle behavior. The sampler attaches after the runner observes readiness
and waits for warmup, so its window
can be slightly offset by polling/attachment overhead. No continuous repaint
or synthetic input is added to make an idle app look busy.
A single sleeping `profiling-deadline` thread wakes the native event loop to
close the run; it does not depend on further UI frames. Ignore that timer's
waiting stack when inspecting application hot paths.

## Artifacts and interpretation

Each run retains:

- `metadata.txt`: revision/dirty status, binary/fixture/sidecar/manifest hashes,
  compiler, build flags, platform, timing parameters and sampler. Skipped builds
  are explicitly labelled; metadata describes the current tree, not a guarantee
  of the reused binary's provenance.
- `summary.json`: bounded, inclusive **wall-time** summaries for instrumented
  UI, theme, highlighting, search, compile-result handling and worker scopes,
  plus bounded root repaint-request call-site counts.
- `cpu.sample.txt` on macOS, or `perf.data` when explicitly selecting Linux perf.
- `cpu-before.txt` / `cpu-after.txt`: supplementary `ps` readings on Unix, or an
  explicit unavailable message. These bracket sampling and its analysis, not an
  exact measurement window. `%CPU` is not a portable benchmark score.
- `app.log`, `sampler.log` when sampling, the `ready` marker, and
  `workspace/.tiptoptyp/screenshots/` containing the initial viewport capture.

Logs and source fixtures stay local. Review them before sharing: native samples
and metadata may contain machine paths. The timing recorder itself accepts only
static scope labels and never logs document contents. Captures are viewport
framebuffers, not composed desktop images; see [UI QA](ui-qa-screenshots.md).

`summary.json` has a schema version, `complete`, measured duration, dropped-scope
count, and per-scope calls, total milliseconds, mean/max microseconds, and
`p50_upper_us` / `p95_upper_us`. Percentiles are **upper bounds from power-of-two
nanosecond buckets**, not exact quantiles. Storage is bounded to 64 distinct scope
labels with 65 counters each, independent of frame count; unknown labels beyond
the cap increment `dropped_scopes`. A quiet idle app may have few or no calls for
a scope. Missing work is not a measured zero-duration operation.

Spans crossing measurement boundaries are excluded. Nested scopes overlap:
never sum them as independent costs. `highlight.total` / `highlight.rebuild` and
`search.total` / `search.rebuild` distinguish calls from cache misses.
`worker.job` aggregates different jobs, including blocking waits; it is not a
CPU-time breakdown. The recorder uses a small mutex-protected in-memory
aggregation and writes once on exit. This adds measurement overhead when enabled;
compare like builds and corroborate hot paths with a native sampler. In ordinary
builds spans/ticks compile to no-ops; a profiling build without
`TIPTOPTYP_PROFILE_DIR` does not start a session or take timing samples.

`counters` records bounded event counts such as highlight and tooltip cache hits
and misses. Counter labels share the same 64-label bound as spans; excess labels
are reported in `dropped_counters`. These counts describe recorder-admitted
events, not allocations or GPU work.

`root_repaint_requests` counts the source file/line locations reported by egui
on measured root passes. It includes delayed requests, not just requests for an
immediate frame; it does not identify every OS-triggered paint. At most 64 call
sites are retained, with excess occurrences counted in
`dropped_repaint_locations`. Free-form repaint reasons are not recorded because
they can contain application text. This helped distinguish an indefinite
preview spinner from normal workspace/file polling while Settings was open.

`secondary_repaint_requests` records the same information across secondary
document passes. Root and secondary counters share the same 64-location bound;
there are no per-window unbounded maps or per-frame log writes. These include
delayed requests, not just immediate redraws. Deferred documents repaint on
their own input, timers and worker notifications; registration in a root pass
does not execute their editor layout. The native event loop and native webviews
remain on the UI thread. See [multi-window results](multi-window-audit.md#independent-document-repaints-todo-174).

Settings uses an independently repainted native viewport. Scroll, search, hints,
and font-preview completion stay local; preference edits, app commands, native
close and focus ownership notify the editor. Parent snapshots invalidate Settings
only on actual presentation changes, and font catalogs are copied only when
their revision changes or the window reopens. Rapid preference edits coalesce
and merge only changed fields, preserving newer history and sibling preferences.
Requested Tinymist previews initialize and render while their document window is
inactive, including behind Settings or another application. Embedded Wry child
creation preserves application activation and the parent's first responder; it
never waits for focus or polls for activation. Paused previews remain static;
actual loading retains its progress indicator. This removes deferred requested
work without adding an idle repaint loop or changing active rendering cadence.

```sh
cargo test settings_window
cargo test paused_preview_is_static_but_loading_animates
cargo test -p tiptoptyp --test contracts -- webview_activation::
```

These tests exercise independent child/parent passes and wheel input, semantic
search/edit controls, preference delivery, static pause feedback, and child creation without activation.
The `inactive_preview` desktop journey verifies completed full and partial
Tinymist pages in inactive root and secondary document windows, with Finder
remaining foreground throughout startup and repeated settled observations.
Native idle samples measure eliminated coupled work; they are not end-to-end
scroll-FPS benchmarks.

Find/Replace, the workspace chooser and Status History now paint in their own
native viewport. The editor receives explicit navigation, editing and close
actions. Changes in source revision alone do not invalidate the Find viewport
when its result count and controls stay the same. The workspace chooser checks
recent paths when it opens or when the recent list changes. Settings reuses
unchanged preferences and collects spelling suggestions only on its Grammar
& spelling page.

On Apple Silicon macOS 14.6.1, four runs of 25 pointer moves within the native
Find field reduced the median count of root editor frames from 113 to 23.5.
Both settled samples on the updated build had two root frames, including
inspection requests. The two early samples still included background activity.
Both binaries used the same optimized development profile, test document and
1400 × 885 pt viewport. This measures editor repaint coupling. [Samples and
build metadata](performance-results/auxiliary-window-repaints-2026-12-13.json)

The subsequent audit moved the remaining app-owned native tools to deferred
painting, including the detached preview, menus, file and review dialogs,
package manager, Overleaf and appearance tools. Presentation changes and worker
results target their own viewport. The document handles explicit actions that
need to edit its state or return its focus.

With the same eight-second warmup and 25 pointer moves in the Command Palette,
the owning editor's repaint counts went from 87 and 89 to 2 and 2. The palette
painted 91 frames in both updated samples. Settled TeX Documentation and
Citation Import samples each used two editor frames. In a secondary window, the
palette went from 92–94 owning-editor frames to four. Inspection itself
contributes to those counts. The runs used Apple Silicon macOS 14.6.1, the
optimized development profile and a 1400 × 885 pt editor. [Raw samples and
metadata](performance-results/native-tool-window-repaints-2026-12-13.json)

### Scrolling with Find open (13 December 2026)

A blinking Find caret painted a second native viewport. Each such pass aged
the shared text cache, evicting the document and its paragraph layouts. The
next editor frame repeatedly paid for full layout. Layouts now age per live
window, sharing one font atlas. A wheel event leaves the caret steady until
direct input. Unchanged editor frames reuse syntax and search highlights and
skip hover lookups while scrolling. Edits can still reuse unchanged paragraphs.

The table reports the largest gap between editor frame starts across two
scrolls per case, plus the total number of gaps above 20 ms across both.
The baseline was `87e7309`. Find retained keyboard focus in both open cases.

| Document | Find | Longest gap before | After | Over 20 ms before | After |
| --- | --- | ---: | ---: | ---: | ---: |
| Plain text | Closed | 16.0 ms | 15.2 ms | 0 | 0 |
| Plain text | Empty | 31.6 ms | 17.2 ms | 21 | 0 |
| Plain text | 2,000 matches | 44.9 ms | 17.7 ms | 21 | 0 |
| TeX | Closed | 15.9 ms | 16.0 ms | 0 | 0 |
| TeX | Empty | 148.0 ms | 17.9 ms | 22 | 0 |
| TeX | 2,000 matches | 161.3 ms | 16.7 ms | 20 | 0 |

Both builds used the optimized development profile with `desktop-ui-tests` on
an Apple M2 Max, macOS 14.6.1, Tiptop Light and a 1400 × 886 pt window.
Each document had 2,000 distinct numbered lines containing `shifted` once.
The TeX article included math and emphasis on every line. After a 3 s plain
text or 5 s TeX warmup, each scroll sent 288 pixel wheel events at 120 Hz
and moved the editor 2,592 points. macOS can coalesce wheel events.

Temporary timing probes recorded the intervals between document paints,
including presentation waits and intervening tool paints. With 2,000 TeX
matches the two 99th percentiles fell from 159.1 and 157.6 ms to 14.5 and
14.8 ms. These measurements describe native frame pacing on this machine.
They do not measure display latency. Deterministic tests check cache reuse,
invalidation and caret state without depending on timing thresholds.
[Per-run measurements and build metadata](performance-results/find-scroll-2026-12-13.json)

### Native CPU and memory investigation

On macOS `--sampler auto` uses `/usr/bin/sample` at a 1 ms interval. Inspect the
call tree for hot Rust/system stacks, distinguishing event waits from runnable
CPU work. The generated `.dSYM` is kept beside the executable; keep it with that
exact binary for later symbolication. Instruments can attach to the same
symbolized executable for Time Profiler or Allocations investigations.

On Linux, `--sampler perf` runs `perf record -F 99 -g --call-graph fp` against
the owned app PID. Install perf and arrange the host's profiling permissions
yourself; the runner never changes kernel security settings. Inspect results
with `perf report -i <run>/perf.data`; see the
[perf record manual](https://man7.org/linux/man-pages/man1/perf-record.1.html).
On Linux/Windows `auto` selects `none`; `--sampler none` works without a native
CPU sampler and produces wall-time summaries only. Native attachment has been
validated locally on macOS, not Linux/Windows.

App CPU samples do **not** include the separate Typst, Tinymist or WebKit
processes. Attach a suitable profiler to those processes when investigating
compiler, server or preview costs. The runner is not a GPU, allocation, memory
leak, or end-to-end compile-latency profiler.

Failures are nonzero and artifacts are retained. Read `app.log` for missing GUI
access/startup failures, `sampler.log` for attachment failures. Readiness and exit
have watchdogs. During a handled error/timeout the runner stops only its owned
app/sampler tree (a dedicated process group on Unix). No existing user app is
terminated and previous evidence is never overwritten or pruned. Abruptly
killing the runner is not a handled shutdown; retain its printed PID to inspect
and stop that run if needed. Profiling sessions close themselves on their normal
deadline.

For a custom fixture or scene, build as above, make a fresh output directory,
and launch the profiling binary with `TIPTOPTYP_PROFILE_DIR` pointing there,
`TIPTOPTYP_PROFILE_WARMUP` (0–300 whole seconds), and
`TIPTOPTYP_PROFILE_SECONDS` (1–300). This enables automatic closing; use a copy of
your document and a `--ui-snapshot-scene` with non-persistent QA settings. Timed
runs use QA close semantics: an ordinary macOS launch hides its last window on
close instead of quitting. For ordinary interactive launches, attach a native
sampler separately and quit manually. The directory must already exist;
existing `ready` or `summary.json` files are rejected. A non-profiling binary
rejects the profiling directory instead of silently producing no data.
An existing `app-state/` directory is also rejected, so earlier preferences
cannot leak into a new profiling session.

## Preview memory while editing (6 December 2026)

PDFium now opens the existing immutable PDF bytes through an owned reader.
On Apple Silicon macOS 14.6.1, five paired optimized component runs with the
same 33.8 MiB illustrated PDF reduced settled physical footprint from 69.6 MiB
to 35.8 MiB and median open plus first-page access from 6.62 ms to 3.53 ms.
A 30 KiB PDF showed no material footprint change. This isolates document open
and excludes raster, presentation, startup and the rest of the app.
The worker also closes the parsed document after ten seconds of quiet while
the view keeps the visible textures. A subsequent render or search reopens the
same bytes using the retained catalog. After a document window parks, PDF
views hidden by its layout release their raster textures and cancel obsolete
raster requests. Visible inline and detached PDFs keep their current textures.
Hidden views retain PDF bytes, page geometry, search and navigation for the
next reveal.

The offscreen WebKit view for buffered zoom releases its process after ten
seconds without another capture. The sharp preview and admitted zoom pixels
remain usable. Matched offscreen tests kept an otherwise idle mirror process at
10.8 MiB median after parking. The retired mirror exited within the three-second
settling window in both runs. See the [component measurements](performance-results/preview-residency-2026-12-06.json).

## Fold and Git decoration repaints (3 December 2026)

Fold controls use the resident caret index to find visible headers and
collapsed markers. An expanded document skips collapsed-marker lookup.
The Git gutter and scrollbar marks fetch changed line endpoints directly
from the logical row index, removing the full-document rectangle allocation
on each frame. Both paths use the laid-out rows for wrapped and folded text.

Matched fold-header projection measured **53.39 µs → 0.93 µs** per query on
5,000 regions and 15,001 visual rows. The 850 × 500 point clip moved through a
128,890-byte Typst fixture. Both lanes returned identical source lines and
rectangles. The standalone probe used the production projection helpers and
the same cached egui galley on Apple Silicon macOS 14.6.1, with Rust 1.98.1
at opt-level 1. It measures CPU geometry lookup before painting, input or preview
rendering. The [measurement receipt](performance-results/visible-fold-controls-2026-12-03.json)
records the three interleaved rounds and exact build information.

The app-level component replay uses its own parsed fixture with the same
workload:

```sh
cargo test --bin tiptoptyp source_decoration_frame_probe -- --ignored --nocapture --test-threads=1
```

## Editor action effects CPU probe

```sh
cargo test --release --bin tiptoptyp editor_effect_cpu_cost_probe -- --ignored --nocapture --test-threads=1
```

This bounded probe measures the production effects submission path with cached
1,000- and 20,000-line editor galleys. It reports Off, enabled idle, particles,
shake, flash, glow and all effects together. Fixtures use an 800 × 640 point
viewport, a 760 × 600 effects clip, default egui dark visuals, monospace 14,
scale 1, High particle density, 20 warmup frames and 180 measured frames. Start
and near-EOF positions are separate cases; smoke and cursor-afterburner workloads
are included. The logical clock runs at 120 Hz with one accepted typing action every three frames;
particle styles cycle through all five choices. Exact emission counts and the
256-particle bound are checked without wall-time assertions.

Only effects marker creation/finish and `editor_particles::paint` are timed.
The source buffer, cached galley and editor widget are prepared outside those
scopes. Results include CPU state bookkeeping and paint/callback submission;
they exclude text layout, CPU tessellation, graphics-driver calls, GPU execution,
native compositing and end-to-end input latency. This headless probe does not
establish a separate render thread or GPU timing. Report p50/p95 distributions
rather than subtracting tiny independently measured means.

Preserve the test executable and its source/build provenance for each revision,
then run three or more interleaved before/after rounds with the same optimized
profile and no concurrent builds. Retain complete output, fixture metadata,
compiler and host details under the ignored `.tiptoptyp/profiles/` directory.
The `typing_particles` desktop journey separately exercises actual keyboard
inputs, per-action choices, particles-Off feedback, focus isolation and expiry.
For a native CPU profile, attach the sampler to that journey's owned app PID
and retain its binary hash, settings and workload phases; do not mix idle samples
with the active burst phases or infer GPU cost from application CPU samples.

## Editor effects audit (18 October 2026)

Particle motion, drag, rotation and ageing run analytically in GPU shaders.
The UI admits actions, expires bounded state and submits graphics commands;
shake, flash and glow make small paint-only updates on egui's owner thread.
Moving that paint data or its current GL context to an arbitrary worker would
require synchronization or copies. No simulation worker, extra timer or idle
repaint loop was added.

The resident particle batch remains capped at 256 particles / 8 KiB. Each quad
now shares four vertices instead of six (1,024 versus 1,536 vertex invocations
at the cap), and resident frames update only time instead of all four uniforms.
Viewport, accent and appearance changes invalidate their uniforms independently.
CPU-only feedback and all-Off actions avoid particle initialization; live bursts
retain their renderer. Glow shares cached directions and indices, eliminating
per-frame trigonometry. Its vertex and index buffers reserve their exact capacities.

The audit also found that the whole-document diff changed spacing between its
two layout calls, invalidating the entire text layout twice per repaint. Both
calls now use the same style. Changed backgrounds and line numbers visit visible
rows with four points of shake overscan. Empty clips remain safe, font-atlas
recreation retires cached galleys, and a captured shake finishes when preferences
change.

Three interleaved optimized before/after rounds on Apple M2 Max, macOS 14.6.1,
Rust 1.98.1, with the same fixtures, profile, warmup and no concurrent builds:

| Component, 20,000 lines | Before | After |
| --- | ---: | ---: |
| All effects CPU submission, median | 2.710 µs | 1.207 µs |
| Glow CPU submission, median | 2.209 µs | 0.708 µs |
| Cached whole-diff paint, top | 120.126 ms | 1.172 ms |
| Cached whole-diff paint, middle | 120.093 ms | 1.174 ms |

The diff generated 40,000 changed backgrounds per frame before; it now generates
54 at the top or 58 in the middle. These are component timings: effects exclude
text layout, tessellation, GL execution and presentation; diff paint excludes
edit-triggered relayout, tessellation and GPU work. Shake's measured 40 ns
increase is near one timer tick; no every-case CPU improvement is claimed.

Additional opt-in probes:

```sh
cargo test --release --bin tiptoptyp full_diff_visible_paint_cost_probe -- --ignored --nocapture --test-threads=1
cargo test --release --bin tiptoptyp gpu_resident_batch_measurement -- --ignored --nocapture --test-threads=1
```

The GPU probe submits warmed resident 256-particle batches, 2,000 draws per
sample, for all five styles and both appearances. It records CPU submission
and inclusive batch completion separately; completion includes submission and
the final wait, and is not isolated GPU execution time. Primary submission
medians improved in all cases. Nine completion cases improved; light Explosion
was slower (18.444 → 21.017 ms). Additional paired runs with an identical complete
baseline GPU warmup before each target reversed that case (24.923 → 21.403 ms).
Both datasets are retained: start/context variation is an inference, and the
vertex reduction does not establish an FPS gain.

Formatting, strict Clippy (default, profiling and desktop-test features),
2,311 default tests, 2,319 profiling tests and 32 xtask tests passed. Actual CGL
uniform-invalidation and framebuffer checks passed. All 20 particle PNGs and
both feedback PNGs match the baseline pixel-for-pixel; the fresh light/dark
feedback and five-style contact sheet were inspected. These private framebuffers
do not establish native window composition. After the Mac was unlocked, both
`typing_particles` and `git_hunks` native journeys passed against the preserved
current debug build (`719c8f6784811da434a83e120826093c1bd803f6144f1d51400cc52b1eb111e7`).
The effects journey exercised all ten actions and five styles: 21 bursts and
21 uploads supported 389 GPU draws. Particle-Off Shake, Flash and Glow added no
GPU draws/uploads; expiry, focus isolation, master-Off and restoration passed.
The diff journey passed editing, scrolling, navigation, Find/popups and divider
checks with actual ready PDFium and Tinymist backends. Fresh captures from both
journeys were inspected. These debug interaction checks do not establish
optimized latency, idle repaint cadence or composed native-child pixels; effects
inside the diff editor remain deterministic-test coverage. The earlier locked
preflight attempts remain recorded separately.

[Recorded measurements and validation](performance-results/editor-effects-performance-2026-10-18.json)
include raw samples, source/binary hashes, exact commands and limitations. Full
logs, preserved optimized test binaries and supplemental comparisons remain in
`.tiptoptyp/editor-effects-perf-2026-10-18/`. Cold shader startup, whole-app input
latency and cross-platform performance are not established by these probes.

## Native effects pacing (19 October 2026)

```sh
python3 scripts/test-desktop-ui.py --journey effects_pacing --release
```

This [native journey](desktop-ui-journeys.md#observer-free-effects-pacing) uses
saved large plain-text/Typst files, Low Explosion effects and a verified live
Tinymist partial preview. One first burst and six warmed bursts per Typing/Copy
case remain separate. After each native action it waits 0.9 seconds without
inspection or screenshots, then fetches the bounded ledger once. Unlike ordinary
inspection polling, this adds no observation-driven repaints during the effect.

The macOS `desktop-ui-tests` build records timings only when
`TIPTOPTYP_UI_TEST_FX_TIMING=1`, set by this lane. Its 256-entry in-memory ring has
sequence/drop counters, one record per actual GL callback, no per-frame disk I/O
and no artificial repaint loop. Reports reject lost samples and retain raw
callback/shader times, queue/submission spans and upload counts. Early/late gaps
are classified by the later sample's shader age, below/above 320 ms. The shader
and callback clocks sample the same `Instant`; offset variation must remain
within 1 ms to allow f32 conversion. This protects clock identity without a
flaky frame-rate assertion. Driver submission includes upload time; those spans
must not be added together. These observations do not measure GPU completion,
compositor presentation/FPS, font-cache coldness or input-to-pixel latency.

The matched baseline/intermediate release builds used `desktop-ui-tests`,
optimization level 3, macOS 14.6.1 arm64, a 1400 × 883 point light window on a
2× display, and the same fixtures/preferences. Replaying the clock-consistency
invariant rejects **25/28 baseline bursts**; the intermediate fix passes
**28/28**, removing the recurring ~13 ms initial Typst animation-clock jump.
Callback cadence did not materially improve in that comparison: warm Typst
late p95 was **36.68 → 38.92 ms**. The first GPU submission still cost about
32 ms, separately from warmed behavior. Full provenance and every burst summary
are in the [primary measurement receipt](performance-results/editor-effects-pacing-2026-10-19.json).

A subsequent diagnostic control reused that identical intermediate binary,
changing only `preview_zoom_snapshot` through real Settings JSON. Native state
confirmed the setting before/after every measured Typst burst. With snapshots
on/off, warm Typst typing late p95 was **38.92 → 17.64 ms**, maximum
**48.48 → 18.78 ms**; all six recurring late gaps above 33.334 ms disappeared.
The [separate control receipt](performance-results/editor-effects-snapshot-control-2026-10-19.json)
preserves paths/hashes, verified settings and pooled warm metrics. This strongly
implicates the snapshot path for that workload; one sequential on/off pair does
not isolate its individual capture/mirror operations or establish a portable
speedup. Copy leaves source unchanged but uses 12 particles versus Typing's 24.

The final optimized snapshots-on run passed all 28 clock/action checks. Compared
with the intermediate snapshots-on build using the same clock semantics, warm
Typst typing early p95/max was **22.35/49.67 → 20.14/22.82 ms** and late p95/max
**38.92/48.48 → 18.17/19.92 ms**. The recurring six late gaps above 33.334 ms
were absent; no warmed Typst typing interval exceeded 25 ms in this run. Median
cadence remained about 16.65 ms. The
[final receipt](performance-results/editor-effects-final-2026-10-19.json) preserves
each stage, all final burst summaries, settings and actual optimized build
provenance. These callback observations establish neither presentation FPS nor a
cross-platform smoothness guarantee.

Priming also moved the driver's first-draw work before measured input. Maximum
submission in the first plain-text Typing burst fell from **32.805 to 0.0159 ms**;
startup/prewarm latency and total process-global cold work were not measured.
The separate [row-index component receipt](performance-results/editor-row-index-2026-10-19.json)
records three alternating path rounds on the same 2005-line/3605-row galley:
median-of-round p50 **13.633 µs** for rebuilding logical/sticky indexes versus
**0.013 µs** for a cache hit. This removes microseconds of repeated preparation,
not milliseconds of whole-editor rendering. The tiny cache reading includes
batch timer/loop/Arc overhead; no empty-loop calibration was subtracted.

Screenshot capture remains asynchronous WebKit work with a main-thread
callback. Eager BGRA/display-profile preparation now runs on one persistent
`tiptoptyp-preview-raster` worker with one latest request/result slot and a
16 MB padded-output cap. Only immutable Core Graphics objects cross threads;
AppKit lookup and layer installation stay on the UI thread. Optional capture
warming/admission waits through finite editor feedback, retaining accepted zoom
pixels; it does not pause the live Tinymist renderer. Changed source still
invalidates obsolete pixels. The pacing run alone does not establish capture
readiness: Typing observations still had captures in progress, while subsequent
Copy observations had a reusable image.

The separate [CPU sample receipt](performance-results/editor-effects-cpu-2026-10-19.json)
records 12-second diagnostic runs. Earlier, the main-thread Core Animation
image-preparation branch had 297 samples, including a nested 208-sample color
conversion branch. Neither branch was observed on main in the final sample;
the named raster worker had 125 bitmap-draw samples with a nested 92-sample
color conversion branch. These inclusive counts are not added, normalized,
interpreted as CPU percentages, or compared as milliseconds. Core Animation can
still copy/convert on main under other conditions; the required native lookup
also remains there. The receipt retains the framework diagnostic marker and
its limitations, without inferring an application buffer error.

These are single sequential native runs with six warmed bursts per case.
Local raw evidence remains under `.tiptoptyp/editor-effects-pacing-2026-10-19/`
and the native run directories referenced by the receipts.

Follow-up checks exposed a separate serial resize race: a flight fitted at
560 px could wait indefinitely after the real DOM reached 480 px. The production
navigation and snapshot controllers now coalesce a same-owner geometry refresh;
failing full/partial regressions, resize storms and stale-owner guards cover it.
The new lightweight `scripts/fixtures/tinymist-zoom-serial.typ` retains fractional,
unequal page widths and passes native full-mode handoff/gutter checks. It is a
separate isolation lane; the default dense fixture remains unchanged. Dense
partial-mode transitions pass, while dense full mode still fails its existing
mid-document idle-image check, also reproduced with the preserved older build.
The final composed-editor rerun lost foreground to Brave and failed to publish a
fresh frame; its result remains interrupted/unverified, and the later pacing
rerun was not started at the user's request. Earlier effects, diff and composed
zoom passes retain their own build receipts. See the
[validation record](performance-results/editor-effects-validation-2026-10-19.json)
for exact checks, inspected native PNGs and remaining limitations.

## Headless scaling probes

```sh
cargo bench -p tiptoptyp-core --bench document
```

This dependency-free optimized benchmark prints CSV for clean/dirty status
queries, shared snapshots, no-op edits and edit/undo cycles at approximately
16 KiB, 256 KiB and 1 MiB. The dirty case changes the final character without
changing byte length, so an uncached comparison must scan the whole buffer. Each probe
has warmup iterations; source generation is outside the measured interval.
`edit_and_undo` reports one complete cycle, not one keystroke. Each case also
checks basic state invariants. This isolates core document operations and does
not measure native UI responsiveness, highlighting, compiling, or painting.

Save output alongside `rustc -vV`, revision, build flags and hardware details;
repeat 3–5 times on a quiet machine and compare medians and scaling trends.
Do not use shared-CI wall-time thresholds as correctness tests. The full test
suite contains cache-reuse and document identity tests; the focused child-window
regression protects idle repaint behavior:

```sh
cargo test persistent_child_settles_and_reapplies_native_theme_after_change_or_reopen
cargo test --features profiling performance::
cargo test --manifest-path xtask/Cargo.toml
```

CI checks both ordinary and profiling-feature code, including deterministic
recorder/runner tests. It does not pretend headless tests replace desktop
measurements. When fixing a performance bug, add a focused invariant test and
record before/after evidence using this workflow. Investigating individual hot
paths remains ongoing work, not an unchecked part of the profiling setup.

For the editor's diagnostic refresh path:

```sh
cargo test --release --bin tiptoptyp diagnostic_refresh_cost_probe -- --ignored --nocapture
```

This uses 1, 100 and 1,000 synthetic warnings for one existing temporary file.
Each case has ten warmups and five batches of 100 changed-revision refreshes;
fixture generation is outside timing. It measures file targeting and inline
diagnostic aggregation, including filesystem lookups, not provider execution or
painting. Path matching is cached only within a refresh, so later refreshes
still resolve symlinks and missing files afresh. Tests enforce one check per
distinct diagnostic file across both provider lists, including negative matches.

### Editor state and diagnostic refresh — 30 September 2026

On Apple M2 Max / macOS 14.6.1 / Rust 1.98.1, matched release probes compared
`fa80b0d` plus the new probes against the changes recorded in
[the measurement data](performance-results/editor-work-2026-09-30.json).
Preserved old/new executables were run in alternating order for three pairs,
without concurrent builds. The data retains all samples and binary hashes;
raw logs and binaries are in `.tiptoptyp/profiles/editor-work-2026-09-30/`.

| Warm operation | Before | After |
| --- | ---: | ---: |
| Diagnostic refresh, 1 warning | 32.38 µs | 33.13 µs |
| Diagnostic refresh, 100 warnings for one file | 1.575 ms | 0.075 ms |
| Diagnostic refresh, 1,000 warnings for one file | 15.513 ms | 0.430 ms |
| Repeated clean-state query, 1 MiB source | 25.13 µs | <0.001 µs |
| Repeated dirty-state query, same-length edit near EOF | 26.05 µs | <0.001 µs |

Diagnostic medians use the fifteen batch means; document medians use the three
process means. The dirty-state cache is lazy and invalidated on edits, history,
saved-copy changes and representation replacement. Its first read after a
mutation can still compare the full buffer; repeated reads are constant-time.
Read-only kinds still suppress the dirty indicator. There is no new polling,
worker, persistent filesystem cache, dependency, or per-frame log output.

These improvements do not remove the editor's no-op buffer comparison or speed
up every operation. At 1 MiB the control no-op edit was 24.59 → 25.39 µs and
edit/undo was 87.49 → 88.84 µs. The 256 KiB edit/undo control was slower,
10.82 → 12.50 µs, while the 16 KiB control was 0.728 → 0.768 µs. These short
allocation-heavy controls are retained rather than claiming a general typing
speedup. The substantial measured reduction is file targeting during diagnostic
refresh; provider execution, cold startup, painting and end-to-end keystroke
latency are outside these headless probes. Results are local, not cross-platform
guarantees.

Matched native `large` runs (5-second warmup, 5-second measurement, Catppuccin
Latte, 2800 × 1770 framebuffer, macOS CPU sampling) recorded no measured UI
spans or repaint requests in either build. The main-thread samples were event
waits; process CPU advanced 0.00 / 0.01 seconds. Both fresh viewport captures
were inspected. The subsequent native input preflight reported a locked desktop,
so these samples do not establish unlocked-desktop idle behavior or interaction
coverage. Framebuffer captures also do not verify composed native child views.

## Architecture regression probes

### Integrated endpoint evidence — 2026-09-20

The baseline rows below were collected on Apple arm64 macOS with the same
optimized profiling binary (`target/profiling/tiptoptyp`, SHA-256
`260b0ea36dd5763df5a5e4f774ab259027998c014473bb44327be5f4b24c7a0b`), the
Catppuccin Latte theme, isolated fixtures, and sampler `none` unless noted. The
repaired hover and tabs rows use the current optimized binary, SHA-256
`6c65927befcadfea2bc4aa557356babbeec40b8a655a7d2f867dc2bf104d8d7d`; they are
endpoint validation, not a before/after performance comparison.
The active input rows use the rebuilt optimized binary, SHA-256
`9b4ae2ba1c500c5c1c80a8cfb22e0c37858cc118ad167dbdbd7ddc77aecdd742`.
The retained directories are Git-ignored and contain the exact metadata,
summary, logs, CPU readings, and initial viewport framebuffer.

| Workload | Artifact | Warmup / measure | Result |
| --- | --- | ---: | --- |
| one-window idle | `.tiptoptyp/profiles/1789891323533-63744-main-0` | 5s / 5s | Complete; no instrumented spans or repaint requests |
| four-owner idle | `.tiptoptyp/profiles/1789891342485-64050-multi-window-0` | 5s / 5s | Complete; no secondary repaint requests or instrumented spans |
| Settings startup/interaction window | `.tiptoptyp/profiles/1789891263205-61209-settings-0` | 0s / 1s | Complete; 8 Settings/UI calls and 101 spinner repaint requests during active startup |
| Settings settled | `.tiptoptyp/profiles/1789891583728-65502-settings-0` | 5s / 5s | Complete; settled idle had no instrumented spans or repaint requests |
| Settings CPU sample | `.tiptoptyp/profiles/1789891627456-66109-settings-0` | 1s / 2s | Complete; `/usr/bin/sample` artifact retained, no wall-time scope calls |
| 40-page PDF residency | `.tiptoptyp/profiles/1789891570117-65164-pdf-0` | 0s / 1s | Complete; startup/raster admission captured `ui.editor.pass` and a bounded repaint |
| deterministic function tooltip | `.tiptoptyp/profiles/1789897889628-3518-hover-0` | 0s / 1s | Complete after items 229/259; four diagnostic child paints and bounded root repaint requests |
| deterministic three-tab workload | `.tiptoptyp/profiles/1789897920800-3976-tabs-0` | 0s / 1s | Complete after item 259; one bounded root repaint request and clean deadline shutdown |
| active hover then scroll | `.tiptoptyp/profiles/1789897269887-97329-hover-scroll-0` | 0s / 2s | Complete after items 257/260; four phases and 10 injected events; cache counters retained |
| active tab selection | `.tiptoptyp/profiles/1789897355143-97793-tabs-switch-0` | 0s / 2s | Complete after items 257/260; seven phases and 10 injected events; one bounded highlight miss |

Earlier attempts remain retained as invalid history: hover
(`1789891376923-64483-hover-0`) never reached readiness, while tabs
(`1789891511578-64829-tabs-0`) reached measurement but exceeded shutdown. Item
229/259 fixed both causes: deterministic tooltip scenes now survive child-view
lifecycle cleanup, and the profiler hands its deadline close back to the event
loop and outer screenshot wrapper. The current endpoint rows above are valid
captures. The active rows are deliberately not comparable to the idle rows:
they request frames during a bounded scripted interaction and should only be
compared with repeated runs using the same phase schedule.
Native sampling can perturb that schedule: a 0s-warmup/2s `hover-scroll` run
with `/usr/bin/sample` completed, but recorded only its initial anchor phase.
Use sampler-free runs when validating that every active phase executes; retain
sampler-backed runs for stack evidence and process-resource snapshots.

The `cpu-before.txt`/`cpu-after.txt` values are process snapshots around the
measurement window, not a portable CPU score; the successful runs used different
startup/cache phases and must not be ranked by those values. Unix runs also keep
`resources-before.txt`/`resources-after.txt`, listing the profiler-owned process
group's PID, RSS, VSZ, CPU and elapsed time; these are residency clues, not
allocator or GPU measurements. No GPU memory or texture-residency accounting is
claimed. Future before/after work must preserve the same binary provenance,
fixture, warmup, interaction sequence and sampler. The remaining architecture
work is therefore documented as evidence collection with known gates, not a
claim that the refactor improved runtime performance.

The [background-save review](background-saves.md) records matched optimized
synchronous/background dispatch measurements and the opt-in slow-storage probe.
It separates foreground submission latency from total persistence time.

## TeX editing syntax work

The opt-in `tex_edit_cost_probe` measures 25 single-character edits in the
middle of the same 423,890-byte, 5,000-line TeX document, after one initial
highlight. On this macOS arm64 Apple M2 Max, with the release test profile and
the same target directory, the full-document Syntect pass took 14,502 ms total
(580.090 ms/edit) at `5fcd572`. The incremental line-state cache took 150 ms
total (6.013 ms/edit) on this branch. Run it with
`cargo test --release --bin tiptoptyp tex_edit_cost_probe -- --ignored --nocapture`.
The test has no wall-time assertion; deterministic tests cover reparsing only
until the syntax state rejoins unchanged lines. This isolates highlighting, not
the whole editor frame, font layout, PDF compilation, or cross-machine typing
latency.

See [the architecture performance review](architecture-performance.md) for
matched baseline/fixed measurements, retained evidence, limitations, and the
opt-in `architecture_cost_probe` command. Normal test runs skip its timing loop;
deterministic tests protect bounded normalization work and borrowed wire payloads.

The [next architecture batch](architecture-followup.md) records the completion
popup payload allocation comparison and its opt-in reproduction command. It
isolates item-list copying, not whole-frame or GPU costs.

## Hover popup probes

```sh
cargo xtask profile --scenario hover --warmup 6 --seconds 6
RUSTFLAGS=-Cforce-frame-pointers=yes cargo test --profile profiling --features profiling --bin tiptoptyp tooltip_document_render_cost_probe -- --nocapture
cargo test tooltip
```

The headless probe compares a complete 121-byte function hover, a short preview
of synthetic 17,470-byte documentation, and that entire document with/without
offscreen-block culling. It reports the first layout and the mean of 20 warm
layouts after three warmups. Fonts and shared syntax databases are initialized
before timing; visible glyph preparation remains part of first-layout cost.
Repeat on a quiet machine. These are CPU-side UI costs, not server latency,
native buffer swaps, or an end-to-end scroll benchmark. No timing threshold is
used in CI; separate tests protect cache reuse, bounded previews, scroll
geometry, and independent native repainting.

Long hover responses are received once from Tinymist, shared without repeated
string copies, and initially measured/rendered only through a UTF-8-safe
600-character preview. Entering or keyboard-focusing the popup reveals the
entire response automatically, with no button, pagination, or viewport resize.
That first full layout still scales with document length. Subsequent paints
skip offscreen Markdown blocks before highlighting/widget creation; content,
width, style, and font changes invalidate cached geometry.

Wheel/trackpad input in the owning viewport dismisses its hover; source offset
changes cover scrollbar and keyboard scrolling too. A stationary pointer stays
disarmed until it moves, preventing immediate reappearance over newly scrolled
text. Scrolling *inside* a native tooltip neither dismisses it nor repaints the
editor. Pointer movement away from the source-to-popup route, leaving the popup,
Escape, and defocus also dismiss it. Hovers retain their configured delay but
have no fade animation or fade setting.

## Offline handwriting expansion (27 September 2026)

On macOS 14.6.1, Apple M2 Max, rustc 1.98.1, the same release test executable
compared Detypify alone with Detypify plus full Detexify and its calligraphic
shortlist. The fixed input was the two-stroke dagger from the drawing fixture;
no viewport or theme is involved in this worker-only measurement. The isolated
probe ran after builds finished, with one test thread. Initial cold calls took
44.73 ms for Detypify and another 12.52 ms to load/run Detexify. After those warmups,
20 calls each averaged 5.99 ms (baseline) and 7.96 ms (combined), about 1.97 ms extra.
These numbers do not measure end-to-end GUI latency or guarantee other hardware.

Run `cargo test --release --bin tiptoptyp worker_cost_probe -- --ignored --nocapture
--test-threads=1` to reproduce. Logs, fixture metadata and asset hashes are retained
in `.tiptoptyp/profiles/handwriting-full`. All inference stays on the existing
background worker; only one job per window runs, no idle work is added, and
inputs are capped at 4,096 points. The coarse pass uses every accepted sample;
the general fine pass is bounded to 64 classes × 3 templates. Calligraphic
ranking uses the fixed calligraphic subset separately.

The release executable grew from 52,946,272 to 58,296,272 bytes (+5.35 MB), mostly
from the embedded quantized sample set. No new runtime dependency was added.

## Mathematical dictionary (30 September 2026)

The 467-spelling Harper supplement is built once on first use by the background
writing worker, then shared by document parsing and linting. Its word data takes
5,260 bytes. It adds no per-frame work, file reads, worker jobs or idle repaints.

An optimized macOS 14.6.1 arm64 test executable compared the curated dictionary
with the merged dictionary on the same 1,800-byte Typst fixture, parser and
British dialect. After three warmups, five samples per dictionary had medians
of 13.073 ms and 13.080 ms, respectively, measured after other builds/tests
finished. That difference is within local timing noise. Cold dictionary
initialization and end-to-end GUI latency were not measured. The
[run metadata](performance-results/math-dictionary-2026-09-30.json) records the
command, workload, optimized profile and executable/dictionary hashes.

### Editor decorations (2026-09-30)

Decorations now run inside the existing syntax layout cache. The optimized
600-row fixture measured 6,806 us without decorations and 6,939 us with the
default rules over 100 cached calls (about 68–69 us/call); a repeat was
6,831 / 6,925 us. This is no material local cache-hit difference. Matching and
definition extraction happen only on source/configuration changes; guide
painting visits visible rows and visible indentation columns only. This
measurement excludes painting and cold/cache-miss work. Metadata is in
`performance-results/editor-decorations-2026-09-30.json`.


## Live document diff (2026-09-30)

The combined editor compares source in memory rather than starting Git and
writing comparison files for each edit. A same-release-profile macOS 14.6.1
ARM64 probe used 4,000 lines and 24 warmed comparison requests: the existing
Git-process comparison took 354.8 ms total, versus 9.16 ms for the live model
(14.8 vs 0.38 ms per request). The first live request reuses its warmed source;
subsequent requests each change the document. One thousand unchanged model
requests took 87.3 ms and triggered no rebuilds.

This measures the comparison utilities, not rendered typing latency, cold
startup or whole-app CPU use; viewport/theme do not apply. Run metadata,
fixture hash and raw output are retained in
`.tiptoptyp/profiles/full-document-diff/measurement.log`. Repeat with
`cargo test --release --bin tiptoptyp document_diff_measurement -- --ignored --nocapture`.

Regression tests protect bounded comparison work, preservation of every line,
layout reuse on unchanged source and unrelated settings, wrapped alignment,
Unicode source/cursor identity, and invalidation on resized columns. Both
laid-out columns and their logical row groups are cached; geometric gaps do not
insert synthetic text into the document. No extra idle repaint loop was added.
This local result does not establish a cross-platform performance guarantee.

## Resize presentation correction (2026-10-02)

An optimized deterministic UI probe compares forced single-pass presentation
(which models the old unaligned resize paint) with two-pass presentation of the
same anchoring algorithm. Both use the same 100-line wrapped fixture, default
test style/fonts, one-point scale, 700/360-point widths, 420-point height and
20-frame warmup on macOS ARM64. No startup or native compositor latency is
included. Run with:

```sh
cargo test --release measure_resize_presentation -- --ignored --nocapture
```

| Warm workload | Forced single pass | Corrected presentation |
| --- | ---: | ---: |
| 40 alternating resizes | 55.559 ms / 40 passes | 56.998 ms / 80 passes |
| Maximum presented caret jump | 1,440 points | 0 points |
| 100 settled frames | 3.574 ms / 100 passes | 3.427 ms / 100 passes |

The correction adds a bounded second pass only when reflow moves the anchor by
more than half a point; idle frames do not request discard. This local probe
compares presentation policies, not two historical binaries, CPU samples or
cross-platform input latency. Its metadata and complete log are retained in
`.tiptoptyp/profiles/panel-resize/measurement.log`.

## Sparse hunk formatting audit (2026-10-03)

The formatter used to count the full prefix twice for each separated hunk. It
now advances line offsets only through the gap since the previous hunk, retaining
identical unified-diff output. This removes the quadratic prefix-counting step.

An isolated probe compiles the actual production `make_hunks` and unified-diff
codec bodies with `rustc --edition=2024 -O`, comparing `c32e076` with the fixed
implementation on macOS 14.6.1 ARM64, Rust 1.98.1. Both use 10,000 lines and 33
separated replacements, five warmup calls, then 100 calls per sample. Three
alternating before/after process pairs provide 15 samples per implementation,
with other builds and native journeys finished before the matched run.

| Active component workload | Before | After |
| --- | ---: | ---: |
| Median of 100 hunk-generation calls | 53.460 ms | 37.782 ms |

This is a 29.3% reduction for the measured component, not whole-editor latency.
It excludes alignment, startup, GUI rendering and idle/cache-hit behavior; none
of those workloads is compared to these timings. The algorithm adds no idle work.
The probe generator, compiler metadata, implementation hashes and complete logs
are retained under `.tiptoptyp/profiles/recent-commit-audit/`; the generator reads
production sources from its current checkout and builds the isolated probe.

## Editor typing frames (2026-10-06)

A new opt-in `editor_typing_frame_cost_probe` commits one character per
headless editor frame through the real Typst editor (highlighting, folding,
completion, diagnostics plumbing included) on a 2,000-line fixture, plus
subsystem micro samples with one edit per sample so revision caches rebuild.
Run with
`cargo test --release --bin tiptoptyp editor_typing_frame_cost_probe -- --ignored --nocapture --test-threads=1`.
`TIPTOPTYP_PROBE_LINES` rescales the fixture, `TIPTOPTYP_PROBE_MICRO`
adds the subsystem samples, and `TIPTOPTYP_PROBE_REPEAT` stretches the run
for native sampling. `TIPTOPTYP_PROBE_NO_RAINBOW` and
`TIPTOPTYP_PROBE_NO_GUIDES` toggle those passes for differential runs.

Native sampling of the probe attributed the frame to several full-document
passes per keystroke rather than one hotspot: our syntax tree was walked
separately for highlighting, rainbow brackets, indentation guides, scope
regions and the completion index, on top of egui layout. Three fixes roughly
halved the frame, measured back-to-back on a quiet Apple M2 Max machine
(medians; full data in
`performance-results/editor-typing-2026-10-06.json`):

| Typing frame, 174 KB Typst | Before | After |
| --- | ---: | ---: |
| Frame median | 32.572 ms | 17.749 ms |
| Frame p95 | 39.991 ms | 18.880 ms |
| Highlight rebuild micro | 14.047 ms | 7.293 ms |
| Completion micro | 2.594 ms | 0.573 ms |

A 17 KB fixture types at 1.749 ms, so the cost scales with the document and
fixed per-frame overhead is small. The fixes: `TextFormat` is cached per
syntax role instead of built (including a formatted font-family `Arc`) per
leaf, which also restores `LayoutJob`'s merge fast path; the guide block
walk is skipped when no line is indented and no math marker exists; the TeX
completion index walk is skipped when the source has no backslash, `mi`, or
`tex` marker. Deterministic tests pin the skip conditions and the direct
Typst convert behavior is unchanged.

This is CPU-side editor cost only, not preview compilation, LSP servers,
painting, or end-to-end latency, and not a cross-platform guarantee.
Remaining per-keystroke work is still linear in the document (highlight walk
plus egui shaping); incremental region highlighting would be a larger
follow-up.

## Native startup audit (2026-10-03)

Startup now defers the generic Syntect grammar and default-theme databases until
first use. Typst retains its own parser, and a supplied syntax theme no longer
causes default themes to be decoded. Fixed platform CJK fallback bytes are held
in one bounded process cache and registered as borrowed font data. This removes
egui's full collection copy when creating a font engine and repeated reads for
later windows/font changes. The font, face index, fallback order and glyph bytes
are unchanged; user-selected fonts retain their existing loading behavior.

`scripts/measure-startup.py` measures **process spawn to the first fresh workspace
or document snapshot**, including native window initialization and document loading.
It does not measure compositor presentation or preview readiness. It uses a
fresh private settings store/workspace and the ordinary interactive app, without
QA scenes or screenshots. CPU sampling is optional and belongs in separate runs.
The `empty` workload requires zero tabs and zero source bytes, with no editor
target or implicit demo. The `typ` and `tex` workloads explicitly write and open
their named fixtures and still require an editor target. Measurements of the
former automatic-demo startup are a different workload and cannot serve as a
matched baseline for the empty-workspace startup.
The runner saves metadata and completed observations after every launch, builds
its native driver directory on fresh checkouts, and cleans up the app even if
sampling or native quit input fails. Comparison launch order reverses each round
to counterbalance systematic order effects. Failure-path regressions run with
`python3 -m unittest discover -s scripts -p test_measure_startup.py`.
Build both binaries with `cargo build --release --features desktop-ui-tests`,
preserve them, then run:

```sh
python3 scripts/measure-startup.py --binary /absolute/before --compare /absolute/after \
  --fixture empty --runs 7 --output .tiptoptyp/profiles/startup-comparison
```

The two binaries were built with the same release profile (thin LTO, one codegen
unit, stripped), Rust 1.98.1 on macOS 14.6.1 ARM64. Each run used a fresh process;
filesystem caches were not flushed. Before/after launches alternated, with one
initial launch per binary retained separately and excluded from the medians.
No builds or other profiling workloads ran during the matched measurements.
Both used the same 1400×900 window, dark default interface, 100% UI scale and
1512×982-point display at 2× backing scale. All observed source sizes matched.

| Launch workload | Measured pairs | Before median | After median |
| --- | ---: | ---: | ---: |
| No document argument, fresh history/default initial buffer | 7 | 646.447 ms | 598.117 ms |
| Small Typst document | 5 | 627.674 ms | 620.179 ms |
| Small TeX document | 5 | 556.521 ms | 557.358 ms |

The no-argument median improved 7.5%. Typst/TeX differences are small relative to
run-to-run variation; these samples do not establish a gain or regression for
those workloads, packaged applications, large documents, cold filesystem caches
or other platforms. Native OS/window setup still dominates much of startup.
Preview/compiler readiness is a separate future measurement.

Binary hashes, versions, compiler/display metadata and every sample are retained
in `.tiptoptyp/profiles/startup-matched-{empty,typ,tex}/measurement.json`, with
per-launch logs. The preserved binaries are in `startup-binaries/`. A separate
bounded native CPU sample is in `startup-cpu-before/`; it mainly caught idle
run-loop stacks after initialization, so it is not evidence ranking startup CPU
hotspots. The optimized component probe (`startup_components_probe`, ignored by
default) recorded the baseline font setup and first text-frame costs separately;
its wall times are not CPU times or end-to-end window latency.

Deterministic regressions verify that construction does not force databases,
custom themes do not decode default themes, grammar data is shared after first
use, and two actual font engines retain borrowed pointers to the same CJK bytes.
Existing highlighting and glyph-coverage tests still pass. No worker, idle
repaint loop, production profiling hook or per-frame I/O was added.

### Startup runner audit (2026-10-03)

Reproduced three cleanup failures deterministically before fixing them: sampler
launch failure, sampler timeout, and native quit-driver failure could leave the
measured app alive. Cleanup now surrounds sampler launch and has a separate app
finally block; bounded waits escalate to termination and kill. A fresh-checkout
output-directory omission and loss of earlier observations after a later failed
launch are also fixed. Eight Python regressions cover those paths and comparison
order. Lazy syntax loading and borrowed platform font storage were reviewed;
no further production change was required.

A native sampled smoke run (one warmup plus one measured launch) completed in
`.tiptoptyp/profiles/startup-audit-smoke/`, including automatic shutdown and CPU
sample files. Its timings are diagnostic only: sampling and concurrent checks
make it unsuitable for comparison with the earlier optimized measurements.
There is no production performance change in this audit.


## Terminal/editor rendering isolation (7 October 2026)

Ghostty VT parsing and PTY I/O already run outside the UI thread. The remaining
shared cost was constructing terminal text on every document frame, including
frames caused solely by typing in the code editor. The failing reproduction
recorded 80 repeated text layouts for an unchanged small terminal and 16 text
shapes for one plain ASCII row.

The terminal now retains layouts for immutable visible Ghostty rows. Unchanged
rows do not rebuild text. Plain ASCII cells with matching style/color become
runs, adjacent backgrounds merge, and non-ASCII glyphs retain the existing cell
fitting and clipping. Cursor, selection, link and find overlays remain dynamic.
The cache pins row allocations, emoji textures and text galleys, retains only
visible rows, and invalidates on font-atlas, scale, cell-size or palette changes.
It submits ordinary text shapes rather than meshes with frozen atlas coordinates.

Output publication is paced at 60 Hz with a timed final-burst flush; hidden output
continues to parse without building visible grids. Keyboard/control traffic and
PTY output use separate bounded queues. Visible snapshots use a nonblocking read
and keep the last frame when contended; old grids are reclaimed outside the
publication lock. Bell polling and search availability use atomics. Showing a
pane requests a fresh snapshot. None of this adds an idle repaint loop.

This reduces work charged to the editor frame; eframe still submits the terminal
and editor through one GPU frame. It does not guarantee independent GPU rendering
or a particular input latency for arbitrary programs or document sizes.

Run the opt-in matched CPU probe with an optimized binary:

```sh
cargo test --release --bin tiptoptyp editor_terminal_frame_cost_probe -- --ignored --nocapture --test-threads=1
TIPTOPTYP_PROBE_LINES=2000 cargo test --release --bin tiptoptyp editor_terminal_frame_cost_probe -- --ignored --nocapture --test-threads=1
```

The fixtures contain 200 or 2,000 sections, each five physical lines. Each case
uses 1,280 × 800 points, a 300-point bottom region, scale 1, default test style,
20 warmup frames and 120 measured single-character edits. Code-only keeps the
same empty bottom region. The other cases use an idle terminal, one dirty row per
frame or a full ANSI grid redraw per frame. The probe separately measures UI
construction and CPU tessellation. Dirty VT parsing/publication happens before
timing; one clean fixture snapshot remains within UI timing. External tools and
native previews are disabled. GPU upload/presentation and worker contention are
excluded; real concurrent output is covered separately by the native journey.

The `terminal_load` desktop journey uses isolated, bounded Python producers at
requested 30/60 Hz. It posts one character per native input call and verifies
exact editor source, caret, keyboard ownership, terminal worker advancement,
producer completion and pane/process cleanup. Its observations are interaction
evidence, not sub-frame key-to-pixel latency measurements.


On an Apple M2 Max, macOS 14.6.1 arm64 and Rust 1.98.1, three interleaved
before/after rounds using preserved release test binaries produced the following
medians of the runs' p50 samples. Rows below use the 16,980-byte fixture and a
156 × 15 terminal. UI and tessellation are separate scopes; the terminal column
is nested inside document UI and must not be added to it again.

| Workload | Terminal UI ms, before → after | Document UI ms, before → after | Tessellation ms, before → after |
| --- | --- | --- | --- |
| Code only | 0 → 0 | 3.280 → 3.318 | 0.035 → 0.035 |
| Idle terminal | 0.817 → 0.015 | 4.143 → 3.255 | 0.580 → 0.064 |
| One dirty row | 0.821 → 0.043 | 4.138 → 3.383 | 0.578 → 0.065 |
| Full terminal redraw | 0.822 → 0.160 | 4.170 → 3.537 | 0.568 → 0.069 |

Frame shapes fell from 4,757 to 107, including the unchanged editor/control
shapes; vertices fell from roughly 29,834 to 11,234 for full redraw. Full-redraw
terminal UI construction fell about 81%. These are CPU frame preparation costs,
not terminal parser throughput or key-to-pixel timings.

The 173,780-byte fixture gave terminal UI costs of 0.850 → 0.189 ms for full
redraw and 0.846 → 0.035 ms when idle. Its code-only UI remained about 33.6 ms in
both binaries, so this work does not remove large-document editing costs. The
initial baseline run was faster than the later matched rounds even for code-only;
only the interleaved rounds above are used for the comparison. Local numbers do
not establish a cross-platform guarantee.

The source patches, compiler/hardware/workload metadata, failing reproductions,
complete logs, comparison JSON and both binary hashes are retained in the ignored
`.tiptoptyp/profiles/terminal-isolation-2026-10-07/` directory. Every round verifies
that each typed character reaches the editor and that its keyboard focus stays
there. No concurrent builds or other profiling workloads ran during these rounds.

Find queries are capped at 4,096 Unicode characters. Find still performs a bounded
512 KiB/4,096-row scan synchronously at at most five refreshes per second when its
query is nonempty, and visible match geometry is computed on the UI thread.
Moving that work into latest-wins worker results remains a separate optimization;
the measurements above have Find closed.


Real macOS input journeys `terminal_load`, `panels` and `terminal_find` passed on
one verified desktop feature binary (`678f8b0eb81f…`), with Accessibility and
input-posting permission available. Their evidence folders are respectively
`.tiptoptyp/desktop-ui-tests/run-ec5fv2cx/`, `run-up1b51ax/` and `run-t8os8owj/`.
The bounded producers completed 217 and 399 full redraws in about eight seconds
at requested 30/60 Hz; actual rates were about 27/50 Hz. Both 24-character editing
sequences kept exact source/caret/focus while worker output advanced, and both
producer processes were reaped. Those debug-build observations validate input
ownership/concurrent progress, not latency or optimized throughput.


Required formatting/lint checks, 1,561 default-suite tests, 1,569 profiling-suite
tests and all 17 xtask tests passed. Feature linting covered profiling and desktop
inspection together. The atlas-reset test uses the shared font adapter; the
architecture boundary guard remains intact. A fresh Catppuccin Latte terminal
viewport (`.tiptoptyp/screenshots/agent-review/terminal-isolation/1791384844507-0001-main-terminal-panel.png`)
was inspected for regular/bold/italic column spacing, Unicode/emoji visibility
and clipping. This is viewport pixel evidence, not a native preview composition
claim. The font-owner correction only moved test setup after the measurements;
production rendering and the measured probe were unchanged.

## Incremental Harper paragraphs (14 October 2026)

The writing worker still parses the complete document to establish TeX/Typst
syntax boundaries, then reuses Harper results for unchanged semantic paragraphs.
A changed line can alter later math/code eligibility, so raw changed-line checks
would be unsafe. Cache identity includes exact text, relative admitted tokens,
file kind and dialect; diagnostics are rebased to current source coordinates and
name evidence is evaluated against the current whole document. The cache retains
at most 1,024 blocks within an 8 MiB content budget. It adds no idle work or file
I/O and stays on the existing writing worker.

An optimized component probe on an Apple M2 Max, macOS 14.6.1 arm64 and Rust
1.98.1 compares the previous full-document pipeline with the cached checker in
one executable. Both paths use the same adapters, dictionary, automatic language
selection/effective British dialect and diagnostics filtering. The fixtures have
160 unique prose paragraphs, display equations bridging sentences, one repeated
word and a later misspelling: 50,650 bytes for Typst and 51,618 bytes for TeX.
Every cold, unchanged and edited result is checked against the full reference.

| Worker workload, median | Full reference | Paragraph cache |
| --- | ---: | ---: |
| Typst, novel single-paragraph edit | 479.64 ms | 26.36 ms |
| TeX, novel single-paragraph edit | 472.26 ms | 17.18 ms |
| Typst, unchanged document | 479.82 ms | 12.92 ms |
| TeX, unchanged document | 472.45 ms | 4.33 ms |
| Typst, initially empty paragraph cache | 479.82 ms | 531.88 ms |
| TeX, initially empty paragraph cache | 472.45 ms | 518.76 ms |

Novel edits are about 18×/27× faster in these fixtures; initially populating the
cache costs roughly 10% more than the full reference. The comparison retains
four fresh-process runs, with 28 samples per language for full/cold/unchanged
work and eight novel-edit samples. Each novel edit has 160 block hits and one
miss; edits also correct the repeated word and alternately insert a newline to
verify diagnostic retirement and later line-number remapping.

The measured executable's first harness alternated two edit states. Only the
first two edit samples in each process are included as novel edits; later
revisits correctly hit cached results and are excluded from that figure. The
checked-in harness now generates unique edit states. The frozen measured source,
executable hash, original logs, source hashes, complete timings and this sample
selection are recorded in the
[measurement receipt](performance-results/harper-incremental-2026-10-14.json).
The first Typst reference check includes process-first dictionary/model setup;
TeX runs afterward and shares warmed initialization. Those first checks are
retained separately rather than mixed into the warm comparisons.

Repeat with:

```sh
cargo test --release --bin tiptoptyp writing::perf::incremental_writing_measurement -- --ignored --nocapture --test-threads=1
```

The probe excludes the app's edit debounce, GUI rendering, native preview,
filesystem-cold startup and key-to-pixel latency. No other builds or native
journeys ran during the timed processes, although ordinary macOS desktop
services remained active. These local results are not a cross-platform
performance guarantee. The app's debounce is separately reduced from 600 to
200 ms; that scheduling improvement is not included in the worker timings.

## PDFium resize publication (16 October 2026)

PDFium rasterization already used a worker, but each visible-page reply still
cloned the full bitmap, recolored it and converted it into an egui image on the
UI thread. That pixel preparation now runs on the same worker. During divider
drags the preview scales its existing GPU textures; only the batch matching the
current geometry is admitted after release. Other resize/zoom changes use a
90 ms quiet deadline. New documents, palettes and missing visible pages bypass
that delay. There is no additional screenshot cache, and the UI no longer
retains separate raw RGBA pages for recoloring. Unchanged idle frames add no
render work or repaint timer.

A matched optimized component probe on macOS 14.6.1 arm64, Rust 1.98.1 measures
`PdfiumView::accept()` and its texture queue. Both release binaries use the same
1,400 × 900 point viewport, synthetic alternating-color page payloads, three
warmup publications and 15 measured publications per case. Each publication
changes scale to exercise image replacement.

| CPU publication, median | Before | After |
| --- | ---: | ---: |
| 1,200 × 1,697 pixels, plain palette | 5.869 ms | 0.0017 ms |
| 1,200 × 1,697 pixels, custom palette | 5.816 ms | 0.0017 ms |
| 2,000 × 2,828 pixels, plain palette | 14.250 ms | 0.0019 ms |
| 2,000 × 2,828 pixels, custom palette | 14.378 ms | 0.0016 ms |

The after timings measure only queuing a prepared shared image. Pixel
preparation moved to the worker, and GPU texture transfer is still required
when the sharp image changes. These numbers exclude worker preparation,
PDFium rasterization, compilation, GPU upload, presentation, startup and
input-to-pixel latency; they do not measure a whole-app speedup. Runs were
sequential on one Mac and do not establish a cross-platform guarantee.
The [measurement receipt](performance-results/pdfium-resize-2026-10-16.json)
retains all samples, percentiles, workload/compiler metadata and hashes of both
binaries and their frozen source. Complete local logs and frozen artifacts are
in `.tiptoptyp/profiles/pdfium-resize-2026-10-16/`.

Repeat the publication probe with:

```sh
cargo test --release --bin tiptoptyp pdfium_publication_probe -- --ignored --nocapture --test-threads=1
```

Deterministic coverage checks 100 held divider widths without a texture upload,
one final request after release, stale-result rejection, retained pending
replies, immediate work for missing pages/new revisions/new palettes, exact
readiness and unchanged palette/alpha output. These checks and the component
probe are separate from native desktop interaction evidence.


The separate real macOS `pdfium_resize` journey passed in debug build
`tiptoptyp Dev 0.1.0 (ae1f7ae5ce77-dirty.1792170420)` (binary SHA-256
`449fa6292c4b8fd743822687640dc7e15914379123efc8aa890471b668fb61c8`).
Accessibility/input checks passed on an unlocked 1,512 × 982 point display at
2× scale. The journey compiled a three-page TeX fixture with `geometry` page dimensions
`400pt` × `1600pt` and verified the effective PDFium viewer, preserving the Typst backend
preference. Four native divider drags kept the resident batch and counters
unchanged while held, including a 150 ms stationary hold. Request/admission
counts advanced from 2/1 to 6/5: exactly one final batch per release.

Evidence is retained in `.tiptoptyp/desktop-ui-tests/run-f7iip6r0/` and summarized
separately in the receipt. Fresh held-drag `1792171207833-0002-main.png` and
settled `1792171215880-0003-main.png` root framebuffers were inspected: content
remained visible within aligned/clipped panel boundaries. Those PNGs are not
whole-desktop compositor evidence. The debug native interaction pass and driver
roundtrip observations do not establish optimized CPU latency, presentation
rate or end-to-end resize latency.

## Startup, Explorer filtering and packaged resources (18 October 2026)

Fixed platform fonts now share retained immutable bytes across weights and font
engines. Custom font selections still take reloadable file snapshots. Explorer
search classifies each filesystem snapshot once per normalized query, then reuses
its matching paths; collapsed Files sections skip classification, and closing or
replacing a workspace releases the retained snapshot immediately.

On macOS 14.6.1 arm64, Rust 1.98.1, matched release builds with
`desktop-ui-tests`, one warmup and seven counterbalanced fresh-process pairs:
font setup fell from **13.85 to 12.20 ms**, the first headless text frame from
**4.95 to 3.26 ms**, and median process peak RSS from **130.4 to 105.0 MiB**.
These are warm-filesystem component measurements; the RSS includes the whole
test process. Fonts, face indices and weight coordinates remain byte-identical.
The unchanged `theme::tests::startup_components_probe` reproduces this workload.

The optimized Explorer probe uses 4,232 nodes, 136 visible rows and one matching
leaf in each of eight deep branches. After seven warmups, 40 counterbalanced
samples measured **12.78 ms** for the original recursive filtering/tree traversal,
**1.14 ms** for a fresh classification and **0.43 ms** for cached traversal.
This measures filtering and row traversal rather than painting or whole-app FPS.
Run it with:

```sh
cargo test --release --bin tiptoptyp explorer_filter_cost_measurement -- --ignored --nocapture --test-threads=1
```

Bundled helpers, PDFium, fonts and handwriting models now use Zstandard level 19.
The actual universal packer produced **150,561,488 bytes**, versus
**193,835,842 bytes** for the corresponding gzip resources: **41.27 MiB / 22.33%**
less. All 27 decoded payload sizes and SHA-256 hashes match the originals; no
functionality or font/model data was removed. This is resource size, excluding
the app executable, notices and filesystem allocation. Packaging does more
compression work; first-use expansion remains lazy and cache hits reuse the same
content-addressed files.

Seven matched optimized decode-and-hash trials after equal warmup showed
**15–44%** lower medians on the seven representative payloads. For example,
PDFium fell from **28.69 to 24.34 ms**, Typst from **210.33 to 176.92 ms**, and
Tinymist from **275.77 to 228.29 ms**. These resident-input measurements exclude
filesystem publication and process startup. The initially evaluated pure Rust
decoder was slower and was rejected; the shipped decoder is statically linked,
limits its window to 8 MiB, and verifies output limits, frame completion and SHA.

The explicit `staged_universal_payload_probe` exercises the actual packer and
verifier. It verified every resource and both native architectures/signatures,
ran ARM and Intel tool versions (Intel through Rosetta), and matched all shared
fonts/models to their sources. It does not prove that a final universal app
bundle was launched on an Intel Mac.

Whole native startup was measured separately, without concurrent builds, with
fresh settings/workspaces, a 1,400-point requested window, the default light
theme, 100% UI scale on a 2× display, equal release flags, and counterbalanced
launch order. The metric is process spawn to the first fresh editor-state
snapshot, excluding preview readiness and screen presentation. After one warmup,
seven empty-session pairs measured **428.27 → 428.65 ms**; five Typst pairs
**416.02 → 411.25 ms**; five TeX pairs **405.39 → 391.85 ms**. These observations
show no clear startup regression, but their variability does **not** establish
a reliable whole-app startup improvement. Filesystem caches were not flushed.
Editor state reported Tinymist partial for Typst and PDFium for TeX;
preview-ready latency was not measured.

The matched thin ARM development app grew **82,832 bytes**
(63,872,272 → 63,955,104) with the native decoder and other changes. This is
separate from the resource savings above; no universal executable-size or
whole-bundle total is inferred from a thin development build.

Final verification passed 2,283 Rust tests, 32 xtask tests, formatting and strict
Clippy (including profiling). The profiling suite also passed before the final
Files visibility relocation, which was then covered by a new semantic test and
the complete default suite. Native `explorer_scroll`, `explorer_toggle` and
`settings_search` journeys passed against the preserved final development build.
Fresh Explorer and Settings framebuffers were inspected for text, layout and
clipping; these do not composite native child previews. The actual ARM production
binary passed empty-cache and cache-hit tool/runtime initialization, verified all
18 expanded files and their private permissions, retained both models lazily,
and left the executable and all 27 archives unchanged. Its decoder has no extra
dynamic-library dependency.

[Recorded measurements and validation](performance-results/startup-explorer-package-2026-10-18.json)
include raw samples, binary/source hashes and environment metadata. Full local
logs and preserved binaries are under
`.tiptoptyp/profiles/optimisation-2026-10-18/`. The measurement adds no runtime
profiling overhead, workers, timers or idle repaints.

## Typst inline-formatting context (20 October 2026)

Known inline Typst formatters (`#emph`, `#strong`, `#text` and their inline
variants) now retain their surrounding sentence context. A parser-only mirror
omits wrapper syntax while keeping original Unicode scalar coordinates; real
paragraphs, headings, lists, unknown containers and opaque math remain separate.
The original AST still supplies language and math boundaries. The mirror replaces
Harper's existing parse input, without adding another syntax parse; sources with
no eligible wrapper avoid the mirror allocation. Parsing and cache work remain on
the existing writing worker, with no new main-thread work or idle repaints.

A matched optimized before/after probe uses three 160-paragraph Typst fixtures
on an Apple M2 Max, macOS 14.6.1 arm64 and Rust 1.98.1. Each has 1,920 admitted
words; inline and multiline fixtures wrap one word per paragraph in `#emph`.
Four single-worker processes run before/after/after/before, with one initial
check and seven timed samples per workload/process. No builds, tests or native
journeys run concurrently with these measurements.

| Worker workload, median | Before | After |
| --- | ---: | ---: |
| Plain prose, unchanged paragraph cache | 1.97 ms | 1.93 ms |
| Inline formatting, unchanged paragraph cache | 13.21 ms | 8.40 ms |
| Multiline formatting, unchanged paragraph cache | 17.00 ms | 7.54 ms |
| Plain prose, initially empty paragraph cache | 238.28 ms | 239.39 ms |
| Inline formatting, initially empty paragraph cache | 245.23 ms | 246.23 ms |
| Multiline formatting, initially empty paragraph cache | 249.61 ms | 240.14 ms |

Formatted fixtures previously produced 481 semantic cache blocks and 160 false
capitalization diagnostics. They now produce 161 blocks, matching the plain
control, and no diagnostics. Every admitted word and global original-source
scalar span is identical before and after; the improvement does not discard
visible prose. Repeated-word regressions separately check both sides of a wrapper,
real paragraph boundaries, Unicode location rebasing, and one-paragraph cache
invalidation after an edit.

The [measurement receipt](performance-results/harper-formatting-2026-10-20.json)
retains all samples, source and executable hashes, the exact fixture recipe and
execution metadata. First checks, including process-first dictionary setup, are
recorded separately. These component timings exclude GUI rendering, edit debounce,
key-to-pixel latency, filesystem-cold startup and ML inference; they are local
results, not a cross-platform guarantee. The final `harper_math_prose` native
journey also passed for Typst and TeX against the current debug build, including
real typing across an emphasis boundary and stale/fresh diagnostic replacement
(evidence: `.tiptoptyp/desktop-ui-tests/run-87icvdxd/result.json`).

## Optional Liquid selection worker — historical Python baseline (20 October 2026)

These measurements describe the earlier Python integration, retained as a
historical baseline. The app now uses the native deployment below.

A matched offline CPU probe compares the pinned direct adapter with the actual
JSONL worker, using Python 3.12.14, FP32, four CPU threads on macOS 14.6.1 arm64
(Apple M2 Max). Four fresh processes run reference/worker/worker/reference; each
has two warmup rounds and five measured rounds over three synthetic sentences.
No builds, tests or native journeys ran concurrently. Outputs match exactly.

| Warm request median | Direct reference + transport | App worker + transport |
| --- | ---: | ---: |
| Subject/verb agreement | 601.60 ms | 592.83 ms |
| Repeated word | 596.95 ms | 600.32 ms |
| Unchanged mathematical prose | 299.02 ms | 308.76 ms |

The worker's first correction takes 5.55–5.57 s including process start, pinned
artifact checks, import, model load and inference; OS file caches were warm.
Subsequent selections reuse that process/model. This is an integration-cost
comparison, not evidence of a model speedup. These component timings exclude Rust
supervision, source projection, document application, UI rendering and installation.
They do not establish GUI latency or performance on other platforms.

The [receipt](performance-results/liquid-selection-2026-10-20.json) retains raw
samples, exact commands, model/runtime pins and source hashes. The bounded probe
runner is retained locally under
`.tiptoptyp/profiles/liquid-selection-2026-10-20/benchmark-liquid-worker.py`.
Inference and full-selection diff preparation run on the existing tracked
application worker; the optional service does no Python/model work at startup
and adds no idle repaint loop. The immutable review caches its layout and bounds changed-row background
generation to visible rows.


## Native Liquid ONNX experiment — historical Tract backend (20 October 2026)

This was a rejected Tract experiment. The app now uses native ONNX Runtime,
described below; these measurements document the earlier decision and do not
describe the current backend.

The experimental native Client, tokenizer and Tract runtime were compared with the
pinned Python JSONL worker on Apple M2 Max, macOS 14.6.1 arm64, Python 3.12.14 and
Rust 1.98.1. Both used CPU FP32, four threads, batch size one, the same unquantized
weights and up to three correction passes. The optimized native probe runs the
production modules, with Python removed from its PATH. Four fresh processes ran
Python/native/native/Python (ABBA), each with two warmup rounds and five measured
rounds over the same four fixtures: agreement, a repeated word, unchanged
mathematical prose, and a longer arXiv sentence (8, 7, 13 and 77 input tokens).
Work was serial, with no concurrent builds or GUI workloads.

| Measurement | Python reference worker | Native Tract worker |
| --- | ---: | ---: |
| Pooled warm request median | 565.21 ms | 1,074.75 ms |
| Fresh-process first result, two runs | 5.13–5.83 s | 8.78–9.29 s |
| Peak process RSS, two runs | 2.37–2.38 GiB | 2.29–2.35 GiB |

**Native Tract was about 1.9 times slower in this workload.** It was replaced
because its steady-state latency did not meet the goal. It provided portability
but neither a speedup nor a meaningful inference-memory reduction. The native model was already
expanded and filesystem caches were warm. Fresh-process timings include loading,
verification and the first correction; they do not measure storage-cold startup
or first-time decompression. Warm timings measure JSONL request round trips,
including text preparation and iterative correction on one persistent JSONL
caller thread. They exclude application job dispatch, per-selection caller-thread
creation, source extraction, diff preparation, Apply, GUI rendering and
input-to-pixel latency. The app shares the loaded graph and inference pool, but
its existing job runner may recreate caller-thread-local kernel scratch between
selections; the warm probe does not measure that overhead.
No physical Intel Mac performance was measured.

The architecture-independent model and tokenizer occupy about **625 MiB
compressed** in the app and **685 MiB expanded** in the prepared cache. Both
copies remain on disk after preparation. The previous local setup occupied about
**912 MiB for its Python environment plus 685 MiB for model files** (`du` sizes).
The native app contains no Python/PyTorch runtime. Original trained weights are
stored losslessly as FP16 and cast to FP32 for computation; this is not INT8
quantization, and compression does not reduce inference RAM. One model payload
serves both universal-app executable slices; the optional reranker is excluded.

All **268 native corrections matched** the pinned reference on Apple Silicon
and in the x86_64 build running under Rosetta. The original ONNX conversion also
matched all 427 reference refinement passes' best tag IDs and applied edits,
with a maximum detection-probability difference of 0.00000593; sequence lengths
1, 2, 8, 32, 127 and 128 were checked. Rosetta verifies Intel-binary execution
and correction behavior on this Mac, not speed on physical Intel hardware.
Matching reference outputs does not establish grammatical correctness or improve
the model's quality.

The [deployment and measurement receipt](performance-results/liquid-onnx-2026-10-20.json)
retains raw samples, model/tokenizer and source/binary hashes, worker metadata,
parity results, exact commands and limitations. Its measured sources are retained in the
[Tract source archive](performance-results/liquid-tract-2026-10-20-source.tar.gz).
The live developer probe now exercises ONNX Runtime; use the archived probe
and its lockfile to reproduce these historical Tract measurements.
Native model work stays on the tracked application worker and is lazy; it adds
no model loading at app startup or idle repaint loop.


## Native Liquid ONNX Runtime deployment (20 October 2026)

The current integration uses the official native ONNX Runtime CPU library through
an isolated helper process. The application requires no Python and has no Install
action: the first selection check verifies and expands its bundled compressed
assets automatically on the application worker. Later checks reuse the tokenizer,
helper and model. No model loads at application startup, and helper inference
threads sleep between requests rather than spin. Apple Silicon uses ONNX Runtime
1.31.0 with a macOS 14 minimum; Intel uses 1.19.2 with the app's macOS 12 minimum.
The original trained weights are stored losslessly as FP16 and restored to FP32
for computation; this is not INT8 quantization.

A matched optimized probe ran the production Rust Client, text processor and
native helper against the pinned Python reference worker on Apple M2 Max,
macOS 14.6.1 arm64, Rust 1.98.1 and Python 3.12.14. Both used four CPU threads,
inter-op one, batch size one, identical weights and at most three correction
passes. Four fresh processes ran Python/native/native/Python (ABBA), with two
warmup rounds and five measured rounds over the same four fixtures (8, 7, 13 and
77 input tokens). The native release profile used thin LTO, one codegen unit,
stripped binaries and hardware-accelerated SHA-256 (`sha2/asm`); exact compiler,
source, binary, model and runtime hashes are retained. No other builds, tests or
GUI workloads ran during this timing window. Native workers had no Python on PATH.

| Measurement | Python reference | Native ONNX Runtime |
| --- | ---: | ---: |
| Agreement, warm request median | 451.50 ms | 61.98 ms |
| Repeated word, warm request median | 450.10 ms | 70.63 ms |
| Unchanged mathematical prose, warm request median | 228.75 ms | 51.70 ms |
| Longer arXiv sentence, warm request median | 475.77 ms | 449.80 ms |
| Mean across equally repeated fixtures | 402.98 ms | 157.83 ms |
| Pooled warm request median | 451.26 ms | 66.85 ms |
| Fresh-process first result, two runs | 4.14–4.62 s | 2.36–2.59 s |
| Reported peak RSS, two runs | 2.37–2.39 GiB | 4.21–4.23 GiB |

The complete measured workload was **2.55 times faster** by total request time.
The pooled median improves by 6.75 times, largely reflecting the three short
fixtures; the longer fixture improves by only 1.06 times. Native ONNX Runtime's
higher peak memory is a material cost. These are macOS `time -l` peak readings,
not idle residency or simultaneous whole-application memory measurements; the
full correction replays reached 4.26 GiB on ARM and 4.35 GiB under Rosetta.

Warm measurements include the JSONL round trip, actual Rust text preparation,
iterative corrections and native helper inference. Process-first results include
artifact verification, model loading and the first correction with an already
expanded cache and warm filesystem. They exclude automatic first-time extraction,
application job dispatch, source projection, diff preparation, Apply, GUI rendering
and input-to-pixel latency. Python is used only as a developer reference here.
These local measurements do not establish physical Intel or cross-platform speed.

The universal Liquid resource tree occupies **640.06 MiB** (671,148,053 bytes),
including one shared compressed model/tokenizer, both thin native runtimes and
notices. Each process automatically expands only the shared assets and its own
architecture's helper/library. Separate fresh-cache functional checks completed
the first correction without Python or an explicit setup action: 5.79 seconds
on ARM and 14.15 seconds under Rosetta. Those checks ran during builds and are
not controlled startup benchmarks. Compression saves disk space, not inference RAM.

Both final production Rust probes matched **268 of 268 corrections**, with zero
mismatches and Python absent from their PATH. Each native engine also matched all
427 reference refinement passes' tag IDs and applied edits. Maximum detection
probability deltas were 0.00000593 on ARM and 0.00000558 under Rosetta. Every length
from 1 through 128, eight repeated size transitions, and eight malformed-request
and recovery checks passed on both targets. Rosetta proves Intel-binary execution
and correction behavior on this Mac; physical Intel performance remains unmeasured.
Matching the pinned reference does not establish grammatical correctness.

The separate native `liquid_selection` journey passed Typst and TeX selections in
both Unified and SideBySide review modes, including automatic first-use setup,
Cancel/Apply, single Undo, modal shortcut ownership, wrapper/outside preservation
and Settings input round trips. Its preserved debug binary and compact event
ledger are recorded separately from the optimized CPU probe. This is native input
and read-only state evidence; no screenshot or native visual composition was
verified.

The [complete measurement and validation receipt](performance-results/liquid-onnxruntime-2026-10-20.json)
retains all benchmark samples and metadata, source/binary/runtime/model hashes,
compact full-corpus parity summaries, first-use and packaging receipts, and the
native interaction ledger. It references the maintained corpus by hash instead
of duplicating its sentences. The earlier Tract and Python measurements above
remain historical records rather than comparisons of unlike runs.


## Bundled Temurin 25 startup (8 December 2026)

On an Apple M2 Max with macOS 14.6.1, the existing LTeX+ benchmark ran
24 fresh server processes across six synthetic TeX and Typst workloads.
The runs used the same LTeX+ 18.7.0 launcher and JARs, warm filesystem
caches, the bundled 640 MiB heap ceiling, and a balanced candidate order.
The benchmark compared raw diagnostics and same-file suggestions for
each source revision. All results matched.

| Median workload | Bundled Temurin 21.0.10+7 | Temurin 25.0.5.1+2 |
| --- | ---: | ---: |
| Initialize, all 12 processes per candidate | 6.09 s | 6.16 s |
| First suggestions, short TeX | 8.80 s | 8.13 s |
| First suggestions, short Typst | 8.67 s | 9.26 s |
| First suggestions, long TeX | 11.05 s | 10.41 s |
| First suggestions, long Typst | 10.40 s | 11.91 s |

Each first-suggestion row has two fresh-process samples per runtime.
Median warm check times were within 4% across all six workloads. These
timings exclude the app’s debounce and resource extraction. They measure
Apple Silicon. Both Java binaries declare a macOS 11 deployment target.

The universal LTeX+ resource bundle fell from 346.09 MiB to 323.21 MiB
compressed. After expansion, the Java tar increased from 68.86 to
181.22 MiB on Apple Silicon and from 70.75 to 126.31 MiB on Intel.
The new runtime retains the official Java Home, including the default
class-sharing archives present in the Apple Silicon distribution.

### Java 25 startup-cache prototype

A rehearsal used synthetic TeX and Typst to create a 40.4 MiB Java 25
AOT cache. In a separate balanced run under the same compact heap profile,
the median first-suggestion time was 9.58 → 6.86 s for short TeX and
8.02 → 7.04 s for short Typst. Each cell has two fresh JVMs. The uncached
TeX runs varied from 7.91 to 11.25 s. All runs agreed on diagnostics and
suggestions. The prototype forced cache use to verify that the JVM loaded it.
The test used a stable classpath on Apple Silicon. A release cache needs
invalidation for Java or classpath changes and validation per CPU architecture.
[Java startup-cache options](https://docs.oracle.com/en/java/javase/25/docs/specs/man/java.html)

## LTeX+ Temurin versus GraalVM (21 October 2026)

Oracle GraalVM reduced warm long-document grammar-check latency by **13–28%**
on this Mac, with no useful improvement on the short fixtures. It initialized
more slowly and increased the compressed Java payload by about **25 MB**.
The app continues to use Temurin; this experiment changes no runtime defaults.

Both candidates ran the same LTeX+ 18.7.0 launcher and 171 JARs on an Apple M2 Max
with 32 GiB RAM, macOS 14.6.1 ARM64 and Python 3.14.7. The baseline is bundled
Eclipse Temurin 21.0.10+7 HotSpot. The candidate is Oracle GraalVM 21.0.10+8.1,
trimmed with `jlink` to retain all 48 baseline modules plus four compiler
dependencies. Its Graal native JIT compiler was verified active. Neither image
contains a CDS archive; both use their default heap/GC settings. This tests
[GraalVM's JVM compiler](https://www.graalvm.org/jdk21/docs/getting-started/),
not an ahead-of-time native LTeX executable.

These are **median grammar-response times**, excluding the subsequent correction
request. Each warm row contains 16 measured checks across two independent JVMs
per candidate, following four warmups. Long fixtures contain 384 paragraphs of
synthetic mathematical prose, inline/display math and formatting. A local edit
changes one paragraph; a bulk edit changes all 384. The corpus is controlled and
repetitive, rather than a collection of real manuscripts.

| Edited workload | Temurin | GraalVM | Graal latency change |
| --- | ---: | ---: | ---: |
| Short TeX, about 0.5 KB | 19.96 ms | 20.41 ms | +2.3% |
| Long TeX, one paragraph changed | 314.45 ms | 227.37 ms | −27.7% |
| Long TeX, all paragraphs changed | 1,490.16 ms | 1,290.90 ms | −13.4% |
| Short Typst, about 0.5 KB | 26.43 ms | 27.09 ms | +2.5% |
| Long Typst, one paragraph changed | 1,267.22 ms | 1,081.56 ms | −14.7% |
| Long Typst, all paragraphs changed | 1,263.59 ms | 1,082.55 ms | −14.3% |

Including the actual code-action request, median time through suggestions after
one local edit is **623.41 → 451.51 ms** for TeX and **1,373.09 → 1,147.41 ms** for
Typst. These totals are computed from each paired request, rather than by adding
independently calculated medians. Default LTeX caches are retained. Unchanged
checks are recorded separately in the receipt and are not presented as edit
throughput. Upstream Typst extraction consumes blank paragraph separators; the
cache slicer requires at least two consecutive newlines. This fixture therefore
becomes a large cache slice, explaining why local and bulk edits invalidate much
the same text. The receipt retains source and static bytecode evidence. Timing
attribution still requires profiling; no cache optimization is implemented here.

Startup means a fresh server/JVM with **warm filesystem caches**, not a cold Mac
or a first download/extraction. Initialization is measured from process launch;
the first-suggestion measurement includes initialization, the first grammar
request and its corrections. Every first-result row has two samples per runtime.

| Fresh-process measurement | Temurin | GraalVM |
| --- | ---: | ---: |
| Initialize, pooled across 12 processes per candidate | 5.71 s | 6.19 s |
| First suggestions, short TeX | 7.92 s | 8.69 s |
| First suggestions, long TeX bulk fixture | 10.45 s | 11.13 s |
| First suggestions, short Typst | 8.37 s | 8.79 s |
| First suggestions, long Typst bulk fixture | 10.01 s | 11.10 s |

Size compares identically ordered deterministic tar archives, Zstandard level 19,
8 MiB window, checksum enabled and one compression thread. Expanded size counts
regular-file bytes, not filesystem allocation. The full development JDK is
excluded from the primary comparison.

| ARM64 Java payload | Temurin | Trimmed GraalVM |
| --- | ---: | ---: |
| Expanded regular files | 72.02 MB | 132.05 MB |
| Compressed payload | 47.46 MB | 72.88 MB |

The compressed difference is **25,423,053 bytes** (25.42 MB / 24.25 MiB). Production
archive ordering differs, so this is a like-for-like payload measurement and an
approximate total-app increase, not a rebuilt Graal app size. No matching Oracle
21.0.10 Intel archive was available; a universal app would retain Temurin on Intel.
Physical Intel speed remains unmeasured. All native files in the trimmed ARM
runtime target macOS 11 or later, below the app's existing minimum. Source URLs,
checksums, module closures, exact linking command and
[redistribution terms](https://www.oracle.com/downloads/licenses/graal-free-license.html)
are retained; shipping Oracle GraalVM would require a separate distribution decision.

### Coverage failure discovered during the comparison

The initial Typst fixture used `#emph[...]` followed by `$norm(...)$`. LTeX+
18.7.0's [Typst parser](https://github.com/ltex-plus/ltex-ls-plus/blob/18.7.0/src/main/kotlin/org/bsplines/ltexls/parsing/typst/TypstAnnotatedTextBuilder.kt)
consumes part of that combination as code, then treats later prose as math.
Only one of 384 paragraph prefixes survived extraction. A late deliberately
incorrect sentence produced no diagnostic. Those original Typst timings are
**invalid for full-document throughput** and are retained only as failure evidence.

Replacing the fixture's `#emph[uniform bound]` with `_uniform bound_` preserves all
384 paragraphs. The corrected fixtures also require a diagnostic at the front,
middle and end on **every request**. Both JVMs pass these gates and produce the
same diagnostic bags, admitted corrections and replacement ordering. This is a
benchmark workaround, not a fix to the app or upstream parser. The original
minimal reproduction and independent parser/server probes are retained.

The final comparison selects 300 valid TeX checks from the original run plus
300 corrected Typst checks, for **600 checks in 24 fresh JVMs**. All 39 retained
TeX variants match their original bytes and recorded hashes. Between runs, the
harness gained only an optional diagnostic-line coverage gate and receipt fields;
validation is outside the timed regions. Both exact harness versions are retained.

### Reproduction and limits

Generate the same six workloads, then supply the installed LTeX distribution and
the prepared Graal runtime described in the receipt. The benchmark itself does
not download tools or change the app:

```sh
python3 scripts/make-ltex-jvm-fixtures.py \
  --output .tiptoptyp/benchmarks/ltex-jvm-repeat/fixtures --edits 12
python3 scripts/benchmark-ltex-jvm.py \
  --server "$LTEX_SERVER" \
  --candidate "temurin=$LTEX_SERVER/jdk-21.0.10+7" \
  --candidate "graal=$GRAAL_RUNTIME" \
  --fixtures .tiptoptyp/benchmarks/ltex-jvm-repeat/fixtures/fixtures.json \
  --warmups 4 --rounds 8 --repetitions 1 \
  --output .tiptoptyp/benchmarks/ltex-jvm-repeat/results.json
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover \
  -s scripts -p test_benchmark_ltex_jvm.py
```

Each fixture runs Temurin/Graal/Graal/Temurin sequentially. First-document,
unchanged and edited checks are separate; edits never recycle source text.
The script follows the app's manual LSP check/correction protocol, including
configuration, and rejects missing diagnostics, missing real replacements or
cross-runtime result differences. It sanitizes inherited Java flags, uses the
same HOME and en-GB settings, bounds requests/cleanup, and records hashes rather
than document text or diagnostic messages. The 17 deterministic harness tests
cover framing, request ordering, quality gates, output parity and orphan cleanup.
Required Rust formatting, lint, test and packaging-task checks also passed before
timing; this task changes no app rendering or UI behavior.

No builds, tests, downloads or compression ran concurrently with the measured
workloads. Ordinary desktop activity was present: CPU snapshots are retained,
including Storage at 35.9% before the Typst rerun and other background processes
afterward. Two processes per candidate/fixture and samples clustered within them
make these exploratory local measurements, not tight confidence intervals or a
cross-platform guarantee. The timings exclude app debounce/polling, source mapping,
job scheduling and UI painting. Matching results do not establish grammatical
correctness or correct editor-source projection.

The [complete measurement receipt](performance-results/ltex-jvm-2026-10-21.json)
contains both raw runs, explicitly rejected Typst results, selected summaries,
host/runtime/JAR/input hashes, run contexts, compressed-size provenance, original
harness/generator source and parser coverage evidence. Temporary local runtimes
and expanded fixtures live under `.tiptoptyp/benchmarks/ltex-jvm-2026-10-21/`.


## Optional Liquid distribution (2026-10-21)

Liquid no longer ships in the default universal app. The model and current-CPU
ONNX helper/runtime download on the first selected-text check or through
**Download Liquid** in Settings. Verified caches work offline. Temurin and LTeX+
remain bundled. The [resource release](https://github.com/clvnkhr/tiptoptyp/releases/tag/liquid-onnxruntime-v1)
is marked as a prerelease so it does not replace an app release in GitHub's
latest-release selection. All 11 public assets were downloaded anonymously and
checked against their pinned sizes and SHA256 hashes.

The same local production universal bundle measured **1,292,978,551 bytes before**
and **621,158,383 bytes after**, counting regular-file bytes. Removing Liquid's
671,148,053-byte payload accounts for almost all of this reduction. Both ARM64
and Intel slices passed package verification. Initial downloads transfer
664,856,083 bytes on ARM64 or 661,631,695 bytes on Intel; other-architecture
assets are not installed.

A fresh production-runtime probe downloaded the published ARM64 assets and
corrected an agreement error without Python in its executable path. A separate
process repeated that correction with downloads blocked by an invalid HTTPS
proxy, proving verified offline reuse. The native app's `liquid_selection`
journey passed TeX and Typst checks in both diff layouts, first-use setup,
Apply/Cancel/Undo, protected source preservation, streamed partial suggestions,
and Settings round trips. These are functional checks rather than inference
latency measurements; no GUI screenshot was required or claimed.

The [verification receipt](performance-results/liquid-optional-download-2026-10-21.json)
retains asset hashes, bundle measurements, exact package commands, source hashes,
required-check results and native journey phases. The app in `/Applications` was
not replaced. Physical Intel inference remains unmeasured.


## Editor and search audit (2026-10-23)

Folding reveal no longer scans every region for every collapsed heading on
each editor frame. Its production-code harness measured a median **8.64 ms →
3.76 µs** for 4,000 sibling regions; the nested fixture measured **804 µs →
1.39 µs**. Empty collapsed sets return immediately and unchanged reveals retain
the layout cache. The [folding receipt](performance-results/folding-reveal-2026-10-23.json)
includes the harness, matched optimized flags, fixtures and raw samples.

Terminal Find now avoids per-character coordinate tables for ASCII rows while
retaining Unicode expansion/column mapping. On the same 512 KB scrollback fixture,
the warmed median fell from **3.91 ms to 0.50 ms per query**; measured allocations
for the first query fell from **8,846,248 to 523,176 bytes**. The unchanged Unicode
path remains about 2.4 ms on its separate 256 KB fixture. Snippet completion also
reuses the trigger's LSP positions: 128 candidates need two coordinate queries
instead of 256 (three for mixed TeX slash ownership), with no work for ineligible
candidates.

PDFium Find now has independent document/query identity on the existing worker.
Viewport rendering takes priority, and a long search yields between pages and
resumes without rescanning completed pages. Changing/clearing Find preserves
resident textures instead of rasterizing and uploading the visible page again.
Across the retained 12-page native-worker fixture, nonempty queries measured
**22.65 ms → 13.07 ms** and clearing measured **9.54 ms → 0.157 ms**. Every query
previously rasterized 1,920,000 pixels; the new path rasterizes zero. Matching-page
results are identical. The [search receipt](performance-results/search-audit-2026-10-23.json)
retains build identity, fixture hashes, raw runs, quality checks and limitations.

These are local Apple Silicon component measurements with matched optimized
profiles and warmups. They do not establish whole-app frame rate, input latency
or physical Intel performance. Initial-render values are retained separately
and are not compared as warmed-operation speedups. No new timers, workers, idle
repaints, per-frame logging or unbounded caches were introduced.


## Editor main-thread audit (25 October 2026)

Status and current-line queries now reuse scalar line starts prepared with the
source revision. Visible line numbers use binary searches and skip collapsed
zero-height runs. Caret geometry uses the final galley's cached scalar row ends,
including Unicode, soft-wrap affinity and folded geometry. Diff views request
only cursor geometry, without building unused sticky or logical-line indexes.
Finite effects retain their bounded pool without adding idle repaints; enabling
GPU effects after a CPU-only burst still prewarms their pipeline.

Unsaved Typst backing refreshes and writes run on the existing Tinymist worker,
ordered before the associated LSP change and formatting. Adjacent newer changes
coalesce in bounded batches, preserving formatting, lifecycle, URI, version and
mirror-ownership barriers. Temporary backing files no longer request disk
persistence; atomic user saves retain their durability guarantees. Initial
mirror creation and external-file observation remain separate audit targets.

Matched optimized component probes on Apple M2 Max, macOS 14.6.1, Rust 1.98.1,
release profile, with no concurrent build:

| Cached component, 20,000 Unicode lines | Linear/reference | Indexed |
| --- | ---: | ---: |
| Status and current-line queries, median | 2,709.568 µs | 0.029 µs |
| Caret rectangle near EOF, unwrapped, median | 17.034 µs | 0.030 µs |
| Caret rectangle near EOF, wrapped, median | 34.020 µs | 0.033 µs |

Source-coordinate results interleave three rounds; geometry results interleave
five rounds and test both cursor affinities. These exclude index construction,
layout, widgets, tessellation, GPU work and native presentation. They are not
whole-app speedup or frame-rate measurements. The temporary-backing probe
separately reconstructs the previous blocking mirror-refresh/durability path
and compares queue admission, excluding worker completion; it does not measure
compile completion latency. Complete samples, hashes and build metadata are in
`.tiptoptyp/perf-audit-2026-10-25/`.

```sh
cargo test --release --bin tiptoptyp cursor_coordinate_repaint_cost_probe -- --ignored --nocapture --test-threads=1
cargo test --release --bin tiptoptyp editor_effect_cursor_lookup_cost_probe -- --ignored --nocapture --test-threads=1
cargo test --release --bin tiptoptyp backing_update_admission_cost_probe -- --ignored --nocapture --test-threads=1
```

Remaining candidates include whole-document highlighting/layout-job cloning,
fold-marker indexing, external-file reads, and settings snapshot cloning.
Nonempty text selections can clone egui's galley, so selection-heavy cache
behavior needs its own measurement. GL commands and small paint transforms
remain on their context owner; particle physics already runs in shaders.

### Retained Overleaf sessions

Session restore reads journals on a worker, with a 128 MiB aggregate read budget
and bounded per-document records. Only changed documents rewrite source journals.
The UI opens at most four retained pages per egui frame, once per frame, and
defers compilation until the restored preview target is selected. Missing online
downloads wake restoration through the existing worker/browser callbacks; they
do not add an idle repaint timer. Small page-ID metadata changes use an exclusive
worker; repeated idle polls preserve its inode/mtime and admit no extra job.

Deterministic tests cover these work bounds, checkpoint reuse, and stale-writer
rejection. This adds a new offline workflow, so no before/after speed claim is
made against the former online-only reopening path.

## Blood local save responsiveness, 2026-12-28

On Apple M2 Max, macOS 27.3.1 arm64, Xcode 27.3 and Blood 0.0.25, a separate
process held a coordinated read of the same short local Typst file for
2,000 ms per trial. Each optimized build ran five trials in a private
PDFium window. The timer started before the driver sent Command-S and
ended when the editor returned the current source. The driver verified
the source and waited for matching disk bytes and a clean tab after each
trial. Run `python3 -B blood/tests/save_io.py --binary blood/out/ttt --measure 5`
with each saved release binary.

| Build (SHA-256 prefix) | Command-S to editor reply in ms | Median |
| --- | --- | --- |
| d14f0c6 (`f2174d58b004`) | 2040.09, 2026.54, 2026.63, 2030.22, 2023.27 | 2026.63 ms |
| Background writes (`86ec88cd0a5e`) | 2.84, 3.00, 3.62, 2.84, 2.45 | 2.84 ms |

This measures responsiveness under forced contention, including driver
transport and JSON. It says little about large documents, disk throughput
or time to durable storage. Each document and destination may have only
one write in flight per window. The same test without `--measure` checks
duplicate submissions, cancellation, concurrent tabs, staging invisibility,
Save As, stale close and quit requests and preservation of newer edits.

### Blood source highlighting

On an Apple M2 Max running macOS 27.3.1 arm64 with Xcode 27.3 and Blood
0.0.25, the source benchmark alternated two optimized builds over five
fresh processes each. Both used a private 1152 by 640 Blood UI host,
Forest Dark, PDFium for the initial Typst document, and the same
5,000-line Python file with wrapping, automatic saving and language
checking off. Each trial checked ten edits with undo, a 2,050-line jump
and twenty one-line scrolls. The baseline displayed Python as plain text.
Run `python3 -B blood/tests/source_speed.py --binary blood/out/ttt --baseline PATH`
with a saved release. Medians in milliseconds follow.

| Build (SHA-256 prefix) | Open first script | Edit and read selection | Jump and read position | Jump through syntax completion | One-line scroll |
| --- | ---: | ---: | ---: | ---: | ---: |
| Prior Blood `3eb7d78895a3` | 10.27 | 3.73 | 3.52 | 3.53 | 2.18 |
| With syntax `c9de7e3cfca5` | 43.76 | 3.69 | 7.36 | 329.35 | 2.52 |

The first open includes grammar loading. The first position read includes
CLI transport and state reporting. A second check captured the correct
lines with coloring pending and then with syntax complete. Completion here
includes 2 ms polling intervals. A jump to previously unseen text must
reconstruct the lexical state of preceding lines. Adjacent scrolls parsed
at most one new physical line each. These numbers describe the driver
workload. They do not measure physical display latency or compare against
the Rust app.

On 29 December 2026 the same M2 Max and macOS version ran the same
alternating probe with the optimized Blood 0.0.26 build. The baseline
was measured again in the same session. All timings are medians in ms.

| Build (SHA-256 prefix) | Open first script | Edit and read selection | Jump and read position | Jump through syntax completion | One-line scroll |
| --- | ---: | ---: | ---: | ---: | ---: |
| Plain text `3eb7d78895a3` | 9.63 | 2.89 | 3.44 | 3.44 | 1.71 |
| With syntax `192f5cad6268` | 42.64 | 3.79 | 6.79 | 314.13 | 2.30 |

The long jump still has a visible wait for fully settled colors. The
first reported position arrived within 7.71 ms in all five runs. See
[editor measurements](../blood/PERFORMANCE.md) for matched Rust and
Blood undo timings and separate launch, memory and preview results.

## Blood cursor refraction (29 December 2026)

Run `make -C blood all`, then `python3 -B blood/tests/water_pacing.py
--binary blood/out/ttt` with and without `--interactive`. On an Apple M2
Max, macOS 27.3.1, Blood 0.0.26 arm64 release, the private 1280 × 720
Forest Dark window displayed a saved 2,000-row Typst file. Each mode had
one warmup and three measured runs of 18 Right and 18 Left events, 18 ms
apart after each CLI reply. One more Right event and 1.05 s without
requests measured the decay. No PNG encoding was timed. Build
`41fe1ee05eee` re-laid out the editor for every tick. Build
`17b39763df19` resubmitted a clean frame when only the height plane changed,
and anchored small timer delays to the previous deadline.

| Preview | Trail | Original interval median / p95 ms | Reuse interval median / p95 ms | Original key median / p95 ms | Reuse key median / p95 ms |
| --- | --- | --- | --- | --- | --- |
| PDFium | Off | idle | idle | 0.19 / 0.33 | 0.15 / 0.22 |
| PDFium | Ribbon | 18.92 / 20.29 | 16.68 / 18.55 | 0.18 / 5.51 | 0.17 / 9.55 |
| PDFium | Wake | 18.81 / 20.30 | 16.67 / 18.58 | 0.23 / 6.71 | 0.17 / 10.46 |
| PDFium | Ripple | 18.63 / 20.17 | 16.65 / 19.65 | 0.19 / 6.95 | 0.19 / 11.30 |
| Tinymist | Off | idle | idle | 0.18 / 0.78 | 0.16 / 0.24 |
| Tinymist | Ribbon | 18.76 / 20.40 | 16.67 / 19.66 | 0.19 / 7.27 | 0.17 / 8.75 |
| Tinymist | Wake | 18.79 / 20.37 | 16.66 / 18.87 | 0.21 / 5.40 | 0.19 / 10.27 |
| Tinymist | Ripple | 18.96 / 20.35 | 16.65 / 19.67 | 0.19 / 4.24 | 0.22 / 10.19 |

Intervals measure frame preparation in a private window. Key times measure
CLI round trips including queue contention. Neither measures display
scanout. The faster cadence improved frame spacing and increased p95
command latency across all three moving modes at this submission rate.
The test verifies idle retirement, use of the post-pass and reuse of most
decay frames. Raw samples are in `.tiptoptyp/blood/water-pacing-*.json`.

The CPU solver advances an 88 × 52 tile with at most six ticks per frame.
The Metal pass samples the original scene in the affected area, so the
next step has no feedback from the previous distorted image. The
`water.py` pixel checks compare resting, moving and recovered editor rows
and check the preview and gutter independently.

## Blood held keys and helper memory (29 December 2026)

Apple M2 Max, arm64 macOS 27.3.1, Xcode 27.3, Blood 0.0.26 release.
Run `python3 -B blood/tests/key_repeat.py --binary blood/out/ttt` with
and without `--interactive`. The private 1512 × 877 Metal window receives
48 Backspaces at 60 Hz with no reply barrier. The 960,527-byte Typst
fixture includes combining marks and non-BMP text. One Undo must restore
the exact text and selection. Use `--keys-only` for comparisons to builds
that predate the native repeat flag.

With Wake on, three matched fresh-process runs per build per engine
used that common key path, reversing build order in the middle pair.
Each cell is the median of three per-run measurements in milliseconds.
Frame time measures dispatch through offscreen submission including
the GPU wait. Drain measures posting the last key through all replies
and a timing query. It includes queueing and CLI overhead. The OS repeat
delay, physical keyboard and display scanout are outside the measurement.

| Renderer | Build SHA-256 prefix | Frame median | Frame p95 | Drain |
| --- | --- | ---: | ---: | ---: |
| PDFium | 8535d4b6c4c9 | 28.65 | 34.93 | 669.75 |
| PDFium | 561b1e5fb5a9 | 8.05 | 12.88 | 9.76 |
| Tinymist | 8535d4b6c4c9 | 28.67 | 34.81 | 671.34 |
| Tinymist | 561b1e5fb5a9 | 8.87 | 13.65 | 7.94 |

A separate native repeat run with effects off, defaults, Wake and the
high-density combination on each engine gave 6.15–12.04 ms drain.
`input_latency.py` exercises first-frame text and retained particles
and refraction while the caret changes. The opt-in timer keeps only 128
samples. These tests assert state and work bounds independently of timing.

`python3 -B blood/tests/feature_memory.py --binary blood/out/ttt`
samples physical footprint for the editor and its live descendants
every 200 ms, five times after readiness at 1400 × 883. This uses the
same 16-section fixture as `footprint.py`. The grammar columns enable
one checker at a time. Figures below are medians in MiB for 561b1e5fb5a9.

| Document and renderer | Checkers off | With LTeX+ | Java alone | With Harper | Node alone |
| --- | ---: | ---: | ---: | ---: | ---: |
| TeX, PDFium | 108.7 | 825.8 | 716.6 | — | — |
| Typst, Tinymist | 143.3 | 847.0 | 705.5 | 1009.9 | 866.0 |
| Typst, PDFium | 121.2 | — | — | — | — |

Plain text used 46.0 MiB. On the same 12 caret moves with Wake off and
on, Tinymist totals were 150.7 and 147.6 MiB, PDFium 127.3 and 126.8 MiB.
The direction of these small differences changed on a second build.
The optional Harper helper dominated this workload. LTeX+ is enabled
by default and the bundled process retires after 60 idle seconds.
These totals depend on document and helper state. Short compiler peaks,
system-wide resources and unrelated processes are outside the samples.

### Harper module memory

The pinned full Harper.js 3.2.0 engine also ships as a standalone
WebAssembly file. Loading that file through a short-lived file-backed
blob avoids the base64 data URL and its intermediate copies. The helper
keeps the initialized module for the lifetime of the process. A service
change can leave the Blood executable unchanged, so the memory harness
records a separate digest for the helper scripts and package lock.

On the same Mac with Node 26.15.1, the optimized Blood executable
`29f5989df7af` ran the 16-section Typst and Tinymist workload above in
three fresh private windows per adapter. Each cell is the median of the
three runs, each sampled five times at 200 ms after readiness. The test
enabled Harper alone and left the mathematical dictionary in place.

| Harper adapter | Node alone, MiB | App and descendants, MiB |
| --- | ---: | ---: |
| Inlined module `5594c56f631c` | 865.7 | 1007.5 |
| File-backed module `77f4a81e9c1f` | 326.9 | 464.7 |

The app total fell by 542.8 MiB. The measurements describe steady state
on this fixture, not startup peaks. Separate checks compared the same
four findings and suggestions across both adapters and exercised a
dictionary change, a failed rule change, UTF-8 offsets and a bundle
path with spaces and Unicode. LTeX+ was the largest measured helper
after this change.

## Blood preview and grammar memory (30 December 2026)

On an Apple M2 Max with 32 GiB, macOS 27.3.1 and Blood 0.0.26, compare
arm64 release builds `38863b394e7c` and `3c793445602f` before upgrading
the tools. Both use PDFium 7881, LTeX+ 19.0.0 and Temurin 25.0.5.1+2.
Each entry is the median of three fresh, private 1400 × 883 point Metal
windows at 2×. Measurements use macOS physical footprint. These are
settled samples, so transient peaks and compressed archive sizes can differ.

| 100-page PDF, editor alone | Before (MiB) | After (MiB) |
| --- | ---: | ---: |
| Text before opening | 54.0 | 54.4 |
| Page 1 at fit | 145.9 | 87.9 |
| Page 100 at fit | 183.9 | 118.5 |
| Page 100 at 132.25% | 387.2 | 142.2 |
| Reset to fit | 364.1 | 118.9 |
| Back in text after closing PDF | 303.0 | 57.7 |

Run `python3 -B blood/tests/preview_memory.py --binary blood/out/ttt`.
The test builds a fixed-date Typst 0.15.1 fixture (PDF digest prefix
`835a2cd2613c` here), waits for the requested page to settle, then
samples five times at 60 ms intervals. Captures are separate. Five
2336 × 1650 page regions in the links, image, short and long PDF cases
matched byte for byte with the earlier build. The improvement comes from
returning native scratch mappings promptly and uploading their rows to
Blood UI directly. Metal still owns a copy of each retained texture.

| Writing workload | Java before → after, MiB | Editor and descendants, MiB | Launch to checked, seconds |
| --- | ---: | ---: | ---: |
| Typst with Tinymist | 717.8 → 356.6 | 856.7 → 488.8 | 6.6 → 3.8 |
| TeX with PDFium | 713.4 → 342.6 | 814.1 → 425.0 | 6.7 → 3.8 |

The 16-section fixtures in `blood/tests/footprint.py` used the default
fixed English language with LTeX+ enabled, Harper and effects disabled.
Sample each process five times at 200 ms after the first writing result,
before idle shutdown. The total includes the editor and all its children.
The new launcher loads multilingual detection only on demand. The results
do not predict savings for automatic language detection. The direct server
test exercises automatic language selection and completions in one JVM
with a 1024 MiB heap, since that combined case exhausted a 640 MiB heap.
Normal app checks start with the usual 640 MiB limit.

### Updated macOS helpers and page colors

Blood release `8480dfc5ca78` repeats the same workloads with PDFium 8244,
Badness 1.0.0, tex-fmt 0.6.0 and Node 26.15.1. The 100-page document used
142.0 MiB after zoom and 57.6 MiB after close. With LTeX+, Typst used
493.3 MiB total (361.0 MiB Java) and TeX used 438.8 MiB (356.2 MiB Java).
Both checks took a median 3.82 seconds from launch. A separate automatic
language test detected the language, applied the correction, rechecked
and restored the original diagnostic in the same JVM.

Plain white pages with black text bypass the color transform. Other pages
use the same lookup tables in place through Accelerate. On 2328 × 3292 RGBA
pixels, the isolated median fell from 6.28 to 1.04 ms with 17 timed passes
per implementation after three warmups (Apple Clang `-O3`). These are
transform times only. With the same new helpers and a 16-section Typst
paper, the first dark zoom settled in 98.1 ms before and 91.5 ms after,
and light zoom stayed close to 92 ms. The five light page crops matched
the original baseline and the five dark crops matched the pre-Accelerate
build `828d2197a70e` byte for byte, including the raster and link fixtures.

For Harper, a synthetic 2 MiB JSON request split into 16 KiB chunks
previously required about 129 MiB of cumulative buffer copies. The new
reader copies a fragmented body once, or parses it in its original chunk.
The median across 11 timed runs on Node 26.15.1 after three warmups went
from 6.58 to 1.13 ms. On 2 MiB of ASCII with 64 reported spans, mapping
positions went from 8.69 to 0.09 ms. This exercise isolates framing, JSON
decoding and span conversion from WebAssembly and grammar checks.

### Final release and helper shutdown

Repeating the three-launch tests with release `4025f86defc3` on the same
Mac gave 489.6 MiB for Typst with Tinymist (351.7 MiB Java) and 450.3 MiB
for TeX with PDFium (367.5 MiB Java). The 100-page PDF used 142.4 MiB at
132.25% zoom and 57.9 MiB after closing. The process-tree totals cover
only the measured editor and its descendants. Background load varied
between runs, so launch times are indicative.

Run `python3 -B blood/tests/helper_shutdown.py --binary blood/out/ttt`
with and without `--interactive`. The test checks that the actual language
servers have exited. It also starts two temporary helpers that ignore
SIGTERM and self-expire at five seconds. Quitting with the helpers still
attached, switching files and closing a second window all exercise the
same bounded shutdown. Earlier builds could exit before the 600 ms fallback.
With the final build, four ordinary quits per document type took 9–18 ms
including the control request and process exit. This measures clean quits.
Forcibly killing an editor bypasses its cleanup.
