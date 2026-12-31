# Blood editor performance

See [the 30 December preview and grammar measurements](../docs/performance.md#blood-preview-and-grammar-memory-30-december-2026)
for the direct Metal upload, page release and bundled LTeX+ results.

The original comparisons used an Apple M2 Max with 32 GiB of memory,
macOS 27.3.1, Blood 0.0.23 and the existing optimized Rust test profile
on 27 December 2026. Later measurements list their own builds and dates.
Run commands from the repository root.

## Editing and navigation · 1 January 2027

These results compare commit `45b548c6` (release SHA-256 prefix
`89f6658a7343`) with the optimized editor (`5197537ce2f4`). Both
are arm64 Blood 0.0.28 (`43475fb3`) release builds on the same
Apple M2 Max, 32 GiB, macOS 27.3.1 (26C91). Tests used temporary
projects, private windows and the real Blood Metal renderer.

In the middle of a 960,752-byte Typst document, median time to the
first completed frame fell from 5.81 to 3.71 ms with PDFium and from
5.98 to 3.92 ms with Tinymist. The largest savings came from doing
less work on the input path. The editor reuses the exact history
change for counts, incremental language service updates and safe
miTeX checks. Wrapped rows supply both byte and UTF-16 origins for
selection. Nearby pinned headings share syntax coloring with the
editor. Editing effects and language features remain available.

Held Backspace also improved on both renderers. The results for short
files, arrow keys and Files were mixed. The small-file startup and
memory controls showed little change in the editor itself, and Java
still used the most memory with LTeX+ enabled.

### Edit latency

Each pair below is **baseline → updated**, in milliseconds. Model
time runs from the editor receiving input to the start of painting.
Paint measures preparation of the draw commands. Frame time includes
both plus submission through completion of the offscreen Metal frame.
The last column shows the 95th percentile, with each percentile
calculated from whole events. Stage medians need not sum to the frame
median. None of these figures include hardware input, display scanout,
macOS composition or the time to compile a replacement preview.

| Workload | Model median | Paint median | Frame median | Frame p95 |
| --- | ---: | ---: | ---: | ---: |
| Typst, PDFium, middle | 2.302 → 0.244 | 0.462 → 0.195 | 5.810 → 3.708 | 6.519 → 4.939 |
| Typst, PDFium, end | 2.044 → 0.161 | 0.282 → 0.131 | 4.071 → 1.626 | 5.900 → 2.419 |
| Typst, Tinymist, middle | 2.167 → 0.258 | 0.443 → 0.215 | 5.984 → 3.921 | 6.247 → 4.090 |
| Typst, Tinymist, end | 2.139 → 0.260 | 0.287 → 0.222 | 5.807 → 3.984 | 6.205 → 4.358 |
| LaTeX, PDFium, middle | 0.972 → 0.243 | 0.259 → 0.064 | 4.577 → 3.425 | 4.678 → 3.712 |
| LaTeX, PDFium, end | 0.976 → 0.201 | 0.133 → 0.053 | 4.431 → 2.650 | 4.601 → 3.470 |
| LaTeX, CRLF, middle | 1.060 → 0.246 | 0.255 → 0.064 | 4.690 → 3.521 | 5.079 → 3.742 |
| Definitions and equations, middle | 0.304 → 0.090 | 1.411 → 0.353 | 3.475 → 2.903 | 6.219 → 4.924 |
| Mixed scripts and emoji, middle | 2.603 → 0.281 | 0.473 → 0.369 | 6.553 → 3.467 | 6.714 → 5.221 |
| Fenced code examples, middle | 3.100 → 0.320 | 0.435 → 0.309 | 5.970 → 3.787 | 7.426 → 4.980 |
| 256 labels, PDFium, middle | 0.154 → 0.116 | 1.121 → 0.251 | 3.042 → 3.101 | 5.821 → 4.439 |
| 256 labels, Tinymist, middle | 0.183 → 0.139 | 1.202 → 0.244 | 4.845 → 3.779 | 5.723 → 3.911 |
| 1,024 labels, PDFium, middle | 0.436 → 0.232 | 0.624 → 0.239 | 2.816 → 2.296 | 4.412 → 3.855 |
| Undo and redo, middle | 2.282 → 0.245 | 0.416 → 0.179 | 4.612 → 2.609 | 6.485 → 4.183 |
| Undo and redo, end | 2.270 → 0.195 | 0.269 → 0.140 | 4.287 → 1.956 | 5.455 → 4.010 |
| Held Left and Right, middle | 0.031 → 0.009 | 0.037 → 0.038 | 2.212 → 1.979 | 2.770 → 3.103 |
| Held Left and Right, end | 0.036 → 0.002 | 0.032 → 0.035 | 1.764 → 1.962 | 2.077 → 3.905 |

The 256-label PDFium case illustrates the limit of the improvement.
In the middle of the paper, preparing the draw commands took 0.25 ms
instead of 1.12 ms, but the frame median was essentially flat. Metal
completion varied from run to run. Treat small changes in those timings
as noise.

`tests/edit_bench.py` alternated four processes per build in ABBA ABBA
order. Each opened the same document at 1512 × 877 with a ready preview.
The profile disabled autosave, LTeX+, English grammar checks and
floating status history. Editing effects remained on. At each position,
the driver inserted and deleted one character 40 times, discarded eight
warm-up pairs and kept 256 frames per build. Each run checked the
source, caret, file on disk and effect scheduling. The held-arrow case
sent five sets of eight Left and eight Right events with the caret wake.
The undo case alternated redo and undo of a single paste.

The large Typst fixture repeats the pacing fixture four times with
multibyte headings. Variants include four code fences (960,852 bytes),
mixed scripts (1,031,152 bytes) and a LaTeX version with comments
and a final equation (1,024,430 bytes or 1,032,447 with CRLF). The
94,933-byte fixture includes definitions and inline math. The articles
use numbered headings and two references per heading, with 60,370 or
242,457 bytes of source. The benchmark waits for current labels and
visible hints before timing. PDFium is the default renderer in the
table unless specified.

### Short documents with grammar enabled

With the 812-byte theme fixture the editor already spent about
0.1 ms on the model. Each grammar run waited for a finished LTeX+
result and a ready server. Harper was off. The control used PDFium
with LTeX+ disabled. Positions were inside “semantic” and “highlighted”
with 256 warmed frames per location and build, as in the large edit
test. Times are for the first frame after input. Completion of the
next grammar check is outside the timing.

| Renderer and service | Position | Baseline median / p95 (ms) | Updated median / p95 (ms) |
| --- | --- | ---: | ---: |
| PDFium with LTeX+ | Middle | 2.26 / 4.04 | 2.16 / 3.09 |
| PDFium with LTeX+ | Near end | 2.16 / 3.28 | 2.01 / 2.72 |
| Tinymist with LTeX+ | Middle | 3.15 / 3.62 | 2.21 / 3.64 |
| Tinymist with LTeX+ | Near end | 3.14 / 3.71 | 2.23 / 3.34 |
| PDFium control | Middle | 1.88 / 4.13 | 2.30 / 4.32 |
| PDFium control | Near end | 1.84 / 2.63 | 1.70 / 2.61 |

Middle-of-file model medians with LTeX+ went from 0.111 to 0.106 ms
on PDFium and 0.107 to 0.120 ms on Tinymist. Most of the variation
in completed frames occurred during Metal submission. The control
also moved in different directions at the two positions. These short
files show less consistent gains than the large editor fixtures.

### Work per edit and memory bounds

A single inserted letter in the large document test produces less
than 256 bytes of change parameters for a server that accepts ranges.
The full replacement is over 300,000 bytes. The server still receives
the entire text after a skipped revision or an unsafe splice.

One emoji that crosses a 128-byte boundary in an otherwise ASCII
1,048,578-byte syntax slice used to require an 8 MiB offset table.
The new index stores 8,193 pairs of 64-bit integers and 256 bytes of
local offsets, about 128 KiB of logical data. Pure ASCII needs neither
table. These are index sizes for a deliberately large test slice.
They exclude allocation slack and do not predict the editor's physical
footprint in ordinary viewports.

To check the incremental work against the old editor, a separate
driver replayed 220 edits each in Typst and LaTeX. The edits targeted
random positions and 8 KiB boundaries, including combining marks,
surrogate pairs, comments, delimiters, CRLF and lone CRs. The driver
checked both binaries against a separate text model. All 1,184 states
per build matched for selection, line, column, character counts and
miTeX eligibility. This held with either Typst renderer. LaTeX used
PDFium. Automatic compilation paused after the initial render.

The retention test also negotiates range updates with a local test
server. The server applies each edit to its own text and returns a
digest in a diagnostic. The editor must show the matching diagnostic
after insertion, deletion, multiline paste, undo, redo and recovery
from a full replacement.

### Physical memory during long edits

A second run on the large fixtures sampled the process tree before
editing and after 80 insertions and 80 deletions. The driver returned
to the start of the file, let the effects retire and waited for page
one to settle. Both builds used the same 1512 × 877 split view with
grammar disabled. Each cell is **baseline → updated** in MiB, using
the median across four fresh processes per build. Each process
contributed the median of five readings 200 ms apart.

| Workload | Editor at start | Editor after edits | Editor and helpers at start | Editor and helpers after edits |
| --- | ---: | ---: | ---: | ---: |
| Typst, PDFium | 86.5 → 86.5 | 95.2 → 94.4 | 124.9 → 122.9 | 136.7 → 132.3 |
| Typst, Tinymist | 94.1 → 93.9 | 132.4 → 123.1 | 340.1 → 341.7 | 396.8 → 382.7 |
| Mixed scripts, PDFium | 89.0 → 89.0 | 98.1 → 94.6 | 127.9 → 126.4 | 141.3 → 132.6 |

Starting editor memory changed little. All three post-edit medians were
lower, with the largest difference in the Tinymist run. The plain
PDFium editor ranged from 94.7 to 109.6 MiB before the optimization
and 93.3 to 104.0 MiB after. The 0.8 MiB median difference there is
small compared with run-to-run variation. The test measures settled
memory and does not sample peaks.

The edit improvement repeated with the extra settling time. Middle
frame medians in the three rows above went from 6.08 to 3.71 ms,
6.07 to 2.88 ms and 6.59 to 3.65 ms respectively.

### Launch, preview and grammar helpers

The separate `runtime.py` comparison used the same 812-byte Typst
file with default settings and again with LTeX+ disabled. Each renderer
and setting used four fresh processes per build in ABBA ABBA order.
The driver waited for a painted page and, when
enabled, a finished grammar result with a ready server. It took five
physical footprint readings 200 ms apart, then inserted 48 characters
and verified that undo restored the original text. No autosave or
editing preferences were changed for this test.

Each cell is **baseline → updated** in MiB. Totals are the median of
the summed process footprints at each reading, followed by the median
across launches. Columns summarize their own medians and need not add
up exactly. The measurements include child processes and exclude
shared system services. Tinymist also provides language services in
the PDFium configuration.

| Renderer | LTeX+ | Editor | Tinymist process | Java | Total |
| --- | --- | ---: | ---: | ---: | ---: |
| PDFium | On | 83.3 → 83.4 | 31.6 → 31.5 | 377.0 → 350.2 | 492.5 → 466.7 |
| Tinymist | On | 91.3 → 91.3 | 56.4 → 55.9 | 357.2 → 335.2 | 504.6 → 483.1 |
| PDFium | Off | 82.9 → 82.6 | 31.3 → 33.8 | — | 114.9 → 116.5 |
| Tinymist | Off | 90.7 → 90.9 | 56.3 → 56.3 | — | 147.0 → 147.2 |

For the updated build with PDFium, Java alone ranged from 340.0 to
400.9 MiB while the editor stayed at 83.4–83.5 MiB. The Java launch
configuration did not change. Its variability explains most of the
difference in total memory. This comparison does not establish a
reduction in baseline RAM use.

With grammar enabled, the median first painted preview went from
606 to 610 ms with PDFium and 254 to 256 ms with Tinymist. The
first grammar result was ready in 3.23–3.27 seconds across the four
build and renderer combinations. The input optimizations have little
effect on this startup path.

### Navigation

The same 960,752-byte file and four runs per build measured 256
warmed round trips for each operation and location. Effects were off.
The UTF-16 commands inspect the current state and set an external
selection. Vim alternates `l` and `h` through the editor input path.
These are CLI request and reply times including any associated frame.

| Operation | Baseline median / p95 (ms) | Updated median / p95 (ms) |
| --- | ---: | ---: |
| Read selection, middle | 0.792 / 1.048 | 0.173 / 0.197 |
| Read selection, near end | 1.302 / 1.727 | 0.254 / 0.351 |
| Set selection, middle | 3.777 / 5.125 | 2.283 / 2.937 |
| Set selection, near end | 5.569 / 5.903 | 2.120 / 4.523 |
| Vim, middle | 4.127 / 5.881 | 1.439 / 2.460 |
| Vim, near end | 6.521 / 8.237 | 1.400 / 2.706 |

### Held keys

The first arrow run had a slower frame p95 near the end of the file.
A follow-up reversed build order for six more runs per binary, also
testing Tinymist and PDFium with effects disabled. Across both PDFium
wake runs (640 samples per location and build), the median model time
near the end fell from 38 to 2 µs. The frame median improved from
2.20 to 1.97 ms in the middle and rose from 1.82 to 1.95 ms near the
end. The corresponding p95s rose from 3.68 to 4.10 ms and 3.79 to
4.08 ms. In the repeat alone, end-of-file medians went from 2.58 to
2.40 ms with Tinymist and from 2.40 to 1.98 ms with PDFium effects
off. Most of this path waits for the offscreen frame to finish.
The reduction in model work is consistent. Frame times remain mixed.

For held Backspace, each process received 48 deletes at 60 Hz in a
960,527-byte file. Input was sent on a schedule without waiting for a
reply. Two processes per build and renderer ran in ABBA order. Each
row below pools 96 first-frame times per build. Full enables the
caret wake, dense particles, lingering embers, glow, flash and shake.

| Renderer and effects | Baseline median / p95 (ms) | Updated median / p95 (ms) |
| --- | ---: | ---: |
| PDFium, off | 5.906 / 8.006 | 5.473 / 7.000 |
| PDFium, default | 7.229 / 8.285 | 5.918 / 7.237 |
| PDFium, wake | 7.496 / 8.846 | 5.876 / 7.328 |
| PDFium, full | 7.348 / 9.137 | 6.175 / 8.029 |
| Tinymist, off | 6.294 / 7.107 | 3.514 / 4.216 |
| Tinymist, default | 5.794 / 6.881 | 3.289 / 4.080 |
| Tinymist, wake | 6.058 / 7.049 | 3.252 / 4.329 |
| Tinymist, full | 5.954 / 7.500 | 3.830 / 4.849 |

All 32 sequences removed exactly 48 characters. Nothing was deleted
after the final check and one undo restored each run. All 768 updated
frames completed within the 16.67 ms input interval. This check does
not measure the physical screen's refresh rate.

### Scrolling and visual checks

The 1280 × 820 code view received 24 warm-up and 72 measured 38-point
wheel events per run, reversing every 12 updates. Four runs per build
gave 288 samples per area. The dense fixture mixes 1,600 lines of
definitions and equations. The simple fixture has 600 lines of prose.
Both include 140 sibling files. The Git case uses the 4,200-line fixture
with 155 changes described below and 132 measured eight-event bursts.

| CLI and frame | Baseline median / p95 (ms) | Updated median / p95 (ms) |
| --- | ---: | ---: |
| Dense editor, PDFium | 2.45 / 3.45 | 2.10 / 2.79 |
| Dense editor, Tinymist | 2.48 / 3.49 | 2.12 / 2.75 |
| Simple editor, PDFium | 1.49 / 2.38 | 1.20 / 2.13 |
| Simple editor, Tinymist | 1.76 / 2.45 | 1.62 / 2.17 |
| Files with dense editor, PDFium | 2.07 / 2.14 | 2.07 / 2.14 |
| Files with dense editor, Tinymist | 2.09 / 3.24 | 2.07 / 2.14 |
| Files with simple editor, PDFium | 1.02 / 1.22 | 1.12 / 2.27 |
| Files with simple editor, Tinymist | 1.16 / 2.10 | 1.01 / 2.16 |
| Git, PDFium | 1.17 / 1.44 | 1.11 / 1.19 |
| Git, Tinymist | 1.53 / 2.07 | 1.49 / 2.01 |

Editor scrolling improved most with dense syntax. File explorer timings
were mixed, including a higher p95 on the simple PDFium fixture.
The Git differences are small. Scrolling now reuses up to eight
additional rows within 2,048 bytes on either side. A deterministic
test needs ten style requests across 90 one-row advances and none
on the following eight reversals.

In split view, each renderer matched the original editor pixel buffers
at 13 positions, including fractional offsets, reversals and a return
to the top. Two further checks compared the pinned heading and adjacent
rows after typing and undo. All 30 comparisons also matched sticky row
geometry, fold markers, bracket matches and orphan spans. The pixel
comparisons exclude the asynchronous preview and native track. The
native scrollbar check exercised both styles in both appearances, with
wheel batching, dragging, reversal, isolation and retirement in two
hidden Blood windows.

With the dense fixture and split preview, four-sample wheel bursts
used one median pane rebuild before and after. Editor round trips
(median / p95 in ms, 64 samples each) were 2.68 / 3.19 → 2.63 / 3.61
with PDFium and 2.87 / 3.47 → 2.52 / 3.30 with Tinymist.

A second comparison started with the updated build, alternating eight
runs per build and renderer (576 samples per row and build). During
warm-up, the editor had to move exactly 456 points and Files had to
show different rows. Both had to return to their initial positions.

| Repeated test | Baseline median / p95 (ms) | Updated median / p95 (ms) |
| --- | ---: | ---: |
| Dense editor, PDFium | 2.41 / 2.83 | 2.10 / 2.65 |
| Dense editor, Tinymist | 2.41 / 2.78 | 2.36 / 3.43 |
| Simple editor, PDFium | 1.23 / 1.89 | 1.21 / 1.70 |
| Simple editor, Tinymist | 1.50 / 2.16 | 1.51 / 2.14 |
| Files with dense editor, PDFium | 2.08 / 2.11 | 2.08 / 2.15 |
| Files with dense editor, Tinymist | 2.08 / 2.12 | 2.09 / 3.17 |
| Files with simple editor, PDFium | 1.01 / 1.07 | 1.01 / 2.09 |
| Files with simple editor, Tinymist | 1.01 / 1.07 | 1.01 / 2.11 |

The dense PDFium editor improvement repeated across every launch.
With Tinymist, five of the eight updated runs had an editor median
of 2.10–2.13 ms and three took 3.06–3.15 ms. The slow Files samples
also clustered by process. In the simple view, one updated PDFium
run and two updated Tinymist runs had Files medians over 2 ms.
The rest were near 1 ms. These runs provide no consistent evidence
of faster scrolling in Files.

A Files-only control opened the same simple fixture and scrolled the
140-file list directly after switching to the code view. Each of ten
alternating launches per build and renderer did 24 warm-up updates
followed by four blocks of 72. The editor stayed at the top and the
first filename returned to its starting position. Across 2,880 events
per build and renderer, median / p95 times in ms were 1.008 / 2.036 →
1.002 / 1.560 with PDFium and 1.013 / 1.720 → 1.026 / 2.078 with
Tinymist. In the final three blocks the median editor process CPU
usage per event differed by less than 1% in both modes, using the sum
of user and system ticks from the same process at each block boundary.
The longer Tinymist tail also appeared without first scrolling the
editor. Allow for that variability when comparing completed frames.

### Repeat the comparison

Keep a copy of the original arm64 release executable in `blood/out`
before building the update. Use the same Blood version and toolchain
for both binaries. Run the following from the repository root.

```sh
before=blood/out/ttt-baseline-89f6658a7343
after=blood/out/ttt
python3 -B blood/tests/edit_bench.py --baseline "$before" --binary "$after" --output /tmp/ttt-edit.json
python3 -B blood/tests/edit_bench.py --baseline "$before" --binary "$after" --navigation --off
python3 -B blood/tests/edit_bench.py --baseline "$before" --binary "$after" --memory --output /tmp/ttt-memory.json
python3 -B blood/tests/scroll_bench.py --baseline "$before" --binary "$after" --syntax --capture
python3 -B blood/tests/scroll_bench.py --baseline "$after" --binary "$before" --rounds 8 --output /tmp/ttt-repeat.json
python3 -B blood/tests/key_repeat.py --binary "$after"
python3 -B blood/tests/runtime.py --binary "$after" --runs 1
python3 -B blood/tests/retention.py --binary "$after"
```

For the edit test, use `--document latex` with or without `--crlf`,
`--document examples`, `--document unicode`, `--document paper` or
`--document article`. For 1,024 headings use `--document article --scale 16`.
Use `--history` or `--motion` for the two alternate input sequences.
The second scroll command deliberately starts with the new build.
Use the SHA-256 values in the output to identify each executable.
For scrolling use `--git` or `--syntax --burst` separately. Add
`--interactive` to use Tinymist on the Typst edit, scroll and repeat
tests. Use `--document small --ltex` for warm grammar checks on the
theme fixture. The runtime check includes both renderers and accepts
`--no-grammar` for a control run. Keep the host idle
during measurements and retain the build hashes with the results.

## Scrolling · 31 December 2026

On an M2 Max with 32 GiB and macOS 27.3.1 (26C91), Blood 0.0.28
arm64 release builds ran in alternating order on the same Mac. The
baseline was `af01edd0` (`812cb7d92ce5`) and the updated build was
`d3935f778957`. Each process loaded the same 600 lines and 140 sibling
files, waited for PDFium, then switched to a 1280 × 820 code-only
viewport. Each area received 24 warm-up and 72 measured 38-point wheel
updates per run, reversing every 12 events. Four runs gave 288 samples
per build and area.

| CLI round trip | Baseline median / p95 | Typed tracks median / p95 |
| --- | ---: | ---: |
| Editor | 1.48 / 4.10 ms | 1.46 / 3.80 ms |
| Files | 1.56 / 3.91 ms | 1.38 / 3.47 ms |

These numbers include the CLI and offscreen render path. They exclude
physical input latency, the window server, and the live macOS controls.
Small differences are within the range seen across repeated runs. The
native probe checks event delivery, both scrollbar styles and retirement
separately. The unchanged-layout test covers skipping a host submission.

```sh
python3 -B blood/tests/scroll_bench.py --baseline blood/out/ttt-before-scrolling --binary blood/out/ttt
```

### Precision wheel bursts

The same machine and toolchain ran a split editor and preview with
both renderers. The baseline (`4da46b63f70a`) used the same test driver
as the optimized build (`08252fc06c1b`) with its injector replaying the
earlier move and wheel messages separately. This isolates the delivery
change. Four alternating runs measured 16 bursts after four warm-ups
per condition. Each burst below queues four 4.125-point samples. Time
runs from sending the command to the following inspection reply. Frame
counts are median pane rebuilds.

| Pane | Rebuilds before → after | PDFium median / p95 (ms) | Tinymist median / p95 (ms) |
| --- | ---: | ---: | ---: |
| Editor | 4 → 1 | 15.71 / 30.01 → 3.26 / 6.53 | 11.82 / 16.03 → 1.99 / 5.28 |
| Files | 8 → 1 | 31.87 / 52.40 → 3.40 / 7.72 | 26.22 / 41.76 → 2.36 / 5.92 |
| Preview | 4 → 1 | 13.59 / 17.95 → 3.08 / 7.31 | 14.00 / 22.74 → 2.37 / 5.80 |

Use `--burst` with the command above and two binaries that both support
`window wheel`. Add `--interactive` for Tinymist. The harness also tests
one, twelve and twenty-four samples. Only samples waiting in the same
queue are combined. No timer delays a solitary sample. These measurements
exclude the display and trackpad.

### Git change map

On the same Mac and toolchain, the release builds `4f998e77dc2f` and
`fb220dc7f5dd` ran in baseline, updated, updated, baseline order. Each
process waited for its renderer and Git markers, then scrolled a 1280 × 820
code-only window. The 4,200-line Typst file had a heading every 200 lines
and 155 replacements, starting at zero-based line 12 and repeating every
27 lines. Each burst contained eight 5.25-point wheel samples. Direction
reversed every 11 bursts. After 22 warm-ups per process, 66 timed bursts
gave 132 samples per build and renderer.

| Render path | Baseline median / p95 | With map median / p95 |
| --- | ---: | ---: |
| PDFium | 1.26 / 4.99 ms | 1.32 / 5.16 ms |
| Tinymist | 1.44 / 5.98 ms | 1.37 / 5.07 ms |

A second run under concurrent load compared the baseline to the final
capture build (`88e3764030ca`). PDFium measured 2.87 / 7.37 ms and
3.10 / 7.10 ms. Tinymist measured 2.54 / 6.75 ms and 2.22 / 5.71 ms.
The median was one pane rebuild per burst in each case. Measurements
include the CLI and the following inspection reply, and exclude physical
input, display and native scrollers. Other checks ran concurrently. The
median differences are too small to establish a speed change. Tests in
`git_ruler_tests.blood` bound the visible mark count and cover dense
changes, folding, minimum thumb size and large-file diff recovery.

```sh
python3 -B blood/tests/scroll_bench.py --git --baseline blood/out/ttt-before-git --binary blood/out/ttt
```

Add `--interactive` for Tinymist.

### Typst headings beside the map

The 4,200-line outline workload contains a heading every 200 lines and a
short inline formula on every fourth line starting at offset one. The
other lines are plain prose. A 1280 × 820 PDFium session repeats the
code-only command and waits for the next window inspection. This forces
the Contents list to refresh while the document and viewport stay fixed.
Each release runs twice, in baseline, candidate, candidate, baseline
order. Each process discards five warm-ups and times 20 refreshes.

| Release pair | Original median / p95 | Candidate median / p95 |
| --- | ---: | ---: |
| `88e3764030ca` → heading check `a91b9a4538a1` | 3.99 / 7.62 ms | 5.02 / 8.29 ms |
| `88e3764030ca` → borrowed lines `7cc7589d328e` | 7.38 / 12.56 ms | 5.77 / 9.73 ms |

The machine and toolchain were the same as in the scrolling runs. Other
UI tests were active, and the baseline varied across runs. The timings
do not establish a general speedup. The final pass borrows each trimmed
line, skips plain prose and only checks the lexical context through the
last candidate heading. The regression exercises a display equation whose
second line begins with an equals sign, then drags to a later change and
checks both pinned ancestors.

## Undo and redo

```sh
make -C blood
blood/out/ttt bench history
cargo test --locked --bin tiptoptyp -- editor_history_frames_probe --ignored --nocapture
```

Both probes create the same 1,600 lines of prose and inline math (92,180 ASCII bytes), append 48 individual characters, warm up four frames and time two passes of 48 undos and 48 redos. Each run checks 192 frames per language. The Blood probe checks the document, visible buffer, caret and final row after each frame, outside the clock. No build, language server or preview is active. The opt-in probe uses an isolated 850 × 500 point Blood UI window with 2× offscreen presentation. The existing Rust probe uses an 850 × 500 egui editor viewport with test fonts and a simulated clock. Both exclude native input delivery.

| Editor and document | Three frame medians in ms | Three frame p95s in ms |
| --- | --- | --- |
| Blood LaTeX | 1.957, 2.302, 2.240 | 4.502, 4.860, 4.500 |
| Rust LaTeX | 6.077, 6.152, 6.346 | 6.550, 6.752, 6.961 |
| Blood Typst | 2.209, 2.213, 2.255 | 5.161, 4.695, 4.741 |
| Rust Typst | 5.321, 5.447, 5.302 | 5.782, 6.216, 5.958 |

This compares two application paths with different visual features, UI libraries, fonts and optimization settings. It cannot isolate language speed. The Blood release probe was built during the miTeX work, SHA-256 `18e95f9bbc6ad1ba89a2c4c8fe6171db3e3182fc88bf3cf53c44534e3b28b8e9`. The Rust tree was unchanged from `676a1fd`.

### Branching history and saved checkpoints

Repeated on the same machine after the graph and persistent history work.
These are the same in-memory editor operations. The timed loop excludes
file loading and archive storage.

| Blood release and document | Three frame medians in ms | Three frame p95s in ms |
| --- | --- | --- |
| Graph, LaTeX | 2.245, 2.013, 2.012 | 5.269, 4.073, 4.165 |
| Graph, Typst | 1.979, 2.002, 1.994 | 3.942, 4.010, 4.162 |
| Checkpoints, LaTeX | 2.075, 2.229, 2.182 | 3.826, 4.477, 4.192 |
| Checkpoints, Typst | 2.011, 2.030, 1.974 | 3.761, 3.929, 3.982 |

The graph build was `aff52c3625a2cd7933499bb841c8ac57d7af2b5fb321ee49271ee49a49a85cc1`.
The checkpoint build was `53f1c3fa13f3f3a59a06ad441776f23d59a3c07123f8513848d3cd9185e1732d`.
The range across runs matters more than very small differences between these builds.

### Sticky context on Blood 0.0.25

Repeated the history probe on the same Mac and OS with Blood 0.0.25, three
alternating runs per release build. Each cell lists three times in ms.

| Build and document | Frame medians | Frame p95s |
| --- | --- | --- |
| Before, Typst | 2.299, 2.704, 2.579 | 5.599, 6.727, 6.620 |
| Stacked, Typst | 2.299, 2.836, 2.273 | 5.562, 6.788, 4.980 |
| Before, LaTeX | 2.350, 2.210, 2.510 | 5.451, 5.445, 5.738 |
| Stacked, LaTeX | 2.263, 3.148, 2.411 | 5.870, 7.359, 5.845 |

Builds are identified by SHA-256 prefixes `4f66df2aa1e1` and `fcfff9cb384b`.
The probe exercises edits in a scrolled document. Its prose and inline math
have no pinned sections. This measures the cost of maintaining the index
for ordinary edits. Structural edits and rendering a deep stack have
different costs. The ranges overlap and background load varied between runs.

### Font choices on Blood 0.0.25

On the same Mac and OS, three more alternating runs of the same release
history probe compared the build immediately before custom typefaces
(`69d7b64a9210`) with `c4abc3be1299`. Both used the default Hack font.

| Build and document | Frame medians in ms | Frame p95s in ms |
| --- | --- | --- |
| Before, Typst | 2.114, 2.638, 2.092 | 4.913, 5.859, 4.401 |
| With font choices, Typst | 2.175, 2.265, 2.145 | 4.868, 6.079, 4.927 |
| Before, LaTeX | 2.165, 2.281, 2.242 | 5.578, 5.446, 5.836 |
| With font choices, LaTeX | 2.137, 2.114, 2.145 | 4.818, 5.018, 5.008 |

These timings cover the fixed-width path only. Proportional fonts add
caret measurements in visible and pinned lines. Font lookup, dropdown
interaction, GPU presentation and other workloads require separate tests.

### Editor history on Blood 0.0.26

Measured again on 29 December 2026 on the same Apple M2 Max, 32 GiB,
macOS 27.3.1 arm64. Each trial ran the optimized Blood executable
`192f5cad6268` then the existing optimized Rust test above (Rust source
last changed in `c33d36b`). Each cell gives all three trials.

| Editor and document | Frame medians in ms | Frame p95s in ms |
| --- | --- | --- |
| Blood LaTeX | 1.963, 1.993, 2.080 | 4.100, 3.855, 4.810 |
| Rust LaTeX | 6.146, 6.433, 6.082 | 7.080, 7.107, 6.979 |
| Blood Typst | 1.972, 1.972, 1.980 | 3.849, 2.553, 4.662 |
| Rust Typst | 5.162, 5.487, 5.202 | 6.295, 6.276, 6.244 |

Median frame preparation for this undo and redo workload took about a
third as long for LaTeX and 38% as long for Typst in Blood. The timing
excludes a visible sidebar, background services and display presentation.
The difference covers the two editors and their rendering paths. It says
little about general compiler performance, startup or PDF generation.

## Blood launch and first preview

```sh
python3 -B blood/tests/runtime.py
python3 -B blood/tests/runtime.py --no-grammar
```

The optimized Blood executable at the first LTeX+ checkpoint (SHA-256 `8acb33edd7c26476cd37b8063a5e8b1621099a0f4ea2cb8a614455665ea5a474`) opens a private copy of the 812-byte theme fixture at the default 1512 × 887 point size. The first state response verifies that an editor exists. The first preview response verifies the renderer and painted page. The five physical footprint readings per run start 200 ms after both preview and any grammar check finish and use macOS process usage counters for the app and its own children. The edit measurement includes CLI dispatch and a second round trip for the observed caret, on each of 48 single-character insertions.

| Renderer | LTeX+ | First state | First preview | First grammar | Editor | Including helpers | Edit round trip |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| PDFium | On | 147 ms | 595 ms | 7.73 s | 89.7 MiB | 833.9 MiB | 2.63 ms |
| Tinymist partial | On | 134 ms | 213 ms | 7.54 s | 89.7 MiB | 844.7 MiB | 2.55 ms |
| PDFium | Off | 146 ms | 526 ms | – | 89.8 MiB | 122.0 MiB | 2.88 ms |
| Tinymist partial | Off | 142 ms | 222 ms | – | 89.7 MiB | 147.8 MiB | 2.37 ms |

Each figure is the median of three launches or of their per-run medians. Filesystem caches were uncontrolled. Windows were hidden. External system services are excluded. LTeX+ used the prepared server and launched a fresh JVM per session. No Rust startup or typing figures were collected.

### Launch and editing on Blood 0.0.26

Repeated on 29 December with `--binary blood/out/ttt --runs 3` for each
command above. Same machine, fixture and optimized `192f5cad6268` build
as the history comparison. The last column gives the median per-run p50
and p95 in milliseconds across three fresh processes per configuration.

| Renderer | LTeX+ | First state | First preview | First grammar | Editor | Including helpers | Edit p50 / p95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| PDFium | On | 134 ms | 632 ms | 6.74 s | 99.1 MiB | 821.0 MiB | 3.95 / 8.50 |
| Tinymist partial | On | 135 ms | 261 ms | 6.48 s | 98.6 MiB | 847.0 MiB | 4.17 / 8.57 |
| PDFium | Off | 138 ms | 636 ms | – | 98.8 MiB | 131.1 MiB | 4.70 / 8.38 |
| Tinymist partial | Off | 134 ms | 259 ms | – | 98.6 MiB | 156.1 MiB | 4.43 / 8.16 |

On this fixture, the first partial preview arrived about 370 ms sooner.
The active grammar service accounts for most of the process tree's
footprint. The editor process stayed near 99 MiB in each configuration.
The test includes two JSON exchanges per edit and checks all 48 undos.
The earlier LTeX+ checkpoint had a smaller editor footprint and faster
round trips. The feature set and driver have both changed since then.

## Repeating the Rust memory workload

```sh
python3 -B blood/tests/footprint.py --binary blood/out/ttt
```

The [6 December Rust measurements](../docs/performance-results/app-memory-2026-12-06.json) provide exact source hashes for a short note, the same 64 paragraphs in two formats and a change to each document. The Blood test verifies these hashes and uses the same 1400 × 883 point window, Catppuccin Latte theme, 20-second Java timeout and renderers. Both apps default to 60 seconds today. Warm samples start 5 seconds after grammar and preview are current. Idle samples start at 25 seconds. Each cell is the median of five physical footprints one second apart, including the editor and its children.

| Document | Rust warm | Blood warm | Rust idle | Blood idle |
| --- | ---: | ---: | ---: | ---: |
| Plain text | 186.0 MiB | 51.3 MiB | – | – |
| LaTeX with PDFium | 907.0 MiB | 798.7 MiB | 224.4 MiB | 91.9 MiB |
| Typst with Tinymist partial | 885.8 MiB | 843.5 MiB | 216.8 MiB | 130.6 MiB |

This is a historical comparison on the same hardware model. Rust used an optimized development build on macOS 14.6.1 with a native window. Blood used a release build on macOS 27.3.1 with a hidden Blood UI window (SHA-256 `155804d98ffc44c5f3dbc302f01491a70946549830be72685f169431e2a4e18a`). Window presentation, application features, tool versions and OS memory accounting can all affect the gap. Each app ran one session per document.

The Blood test verified that the grammar server exited while retaining the same findings. It wrote the saved edit, invoked Refresh Workspace, then checked the new source, preview and grammar request identity. Recovery took 7.57 seconds for LaTeX and 7.89 seconds for Typst. Rust recorded 7.31 and 9.70 seconds with automatic reload. The two reload paths have different triggers.

### Automatic reload

Repeated the same three sessions with the file watcher enabled on build
`df940f6ae8e2ab8a432ee09c5992ffac57671ed2b9922b58320d73119b78d6fd`.
The script now waits for the new text without requesting a refresh. After
the change both document types again reached current previews and grammar.
Per-run variation is visible across the two Blood builds.

| Document | Warm | Idle | External save to current preview and grammar |
| --- | ---: | ---: | ---: |
| Plain text | 51.3 MiB | – | – |
| LaTeX with PDFium | 806.9 MiB | 105.5 MiB | 7.47 s |
| Typst with Tinymist partial | 840.5 MiB | 138.0 MiB | 7.36 s |

### Memory after idle on Blood 0.0.26

On 29 December, the same three saved fixtures and timeout on build
`192f5cad6268` gave the following process tree footprints. Both typeset
documents kept their current findings when Java exited. After a saved edit,
the watcher loaded the changed text and the writing service produced a
new request for the new revision. The last column includes restarting Java.

| Document | Warm | Idle | External save to current preview and grammar |
| --- | ---: | ---: | ---: |
| Plain text | 45.7 MiB | – | – |
| LaTeX with PDFium | 800.0 MiB | 100.2 MiB | 7.14 s |
| Typst with Tinymist partial | 828.2 MiB | 132.2 MiB | 7.07 s |

These figures use one run per document. The December Rust numbers above
use a different operating system version and a foreground window.

## Divider and zoom work

On the same Mac, I used a three-page Typst file with 400 × 1600 point
pages and PDFium. I moved the divider in four 24-point steps, pausing
140 ms at each one. At `5ee05a2`, the release build requested four new
rasters while held. Build
`784bcb3e9a8a873910bd2196a0f8d09d8ad01d4ec5704b4fe23983f4710b6c08`
requested zero while held and admitted one new raster after release.
These counts measure submitted work. They do not measure presentation
latency or how fast a user can drag.

`tests/resize.py` repeats the interaction with three tall TeX pages in
PDFium and page 48 of a variable-size Typst document in both Tinymist
modes. Four PDFium drags and six per Tinymist mode held the top point
within 0.005 points. Off-center zoom drift stayed within 0.001 points.
Four quick keyboard zooms in partial mode produced one new raster.
Returning to fit immediately reused the original texture.

`tests/preview_pixels.py` separately measures ink in five app-only Metal
captures per renderer during scrolling, zoom and horizontal panning.
The largest observed discrepancy was 0.400 points in PDFium and 0.150
in partial mode. These measurements cover hidden Blood UI windows.

### Fine detail after zoom

The Tinymist test in `tests/preview_pixels.py --interactive` draws 80
black lines 0.4 points wide separated by 0.4-point gaps. In the release
build at `ecd80e8`, a central scan across the viewport resolved 48 lines
at fit and 48 after five quick zoom steps. Release build
`5fdfcc9af3c9f6af2aaccbb15ba6638ec9d3a26aa16998d5c30907bd74722d3f`
resolved 48 at fit and 80 at 2.01× with a single 360 ppi export and one
new texture in each Tinymist mode. Search still found the test text.
The partial-mode ink positioning check on this build measured a maximum
error of 0.224 points. These counts describe one synthetic pattern.
## Inactive panes under continuous terminal output

```sh
python3 -B blood/tests/parking.py --binary blood/out/ttt --capture
python3 -B blood/tests/parking.py --binary blood/out/ttt --interactive --capture
```

Both runs used TeX with PDFium in a hidden Blood UI window on the Mac
above, release SHA-256
`f28074b0374722477c3e567dbfe41239e2769c28e7618e472ce7c094fbd56913`.
This compares the same Blood build with and without parking. A real zsh
PTY ran a 75-line producer sleeping 40 ms between lines. The test disabled
grammar, automatic saving and floating messages. The sample lasted
1.2 seconds after the 500 ms parking deadline, or after waiting 650 ms
with parking off. The two paired runs used the same order.

| Setting | Editor CPU time in ms | New terminal texture uploads | Pane rebuilds |
| --- | --- | --- | --- |
| On | 10, 0 | 0, 0 | 0, 0 |
| Off | 60, 80 | 26, 26 | 26, 26 |

CPU time is from macOS `ps` at 10 ms resolution for the editor alone.
A zero reading is below measurement resolution. GPU time and child process
CPU are excluded. The test requires progress in terminal output during both
samples, unchanged PDF state, a fresh terminal frame on return and exact
replacement and restoration of the selected unsaved text. Both inactive
preview tests also required PDFium and full and partial Tinymist to paint
in two document windows while Settings was focused.
## Finite editor effects

```sh
make -C blood
python3 blood/tests/effects_pacing.py --binary blood/out/ttt --interactive
```

This uses the existing 2,000-row saved plain text and Typst fixtures.
The Typst case first waits for a live Tinymist preview. Each case sends
seven typed characters and then copies the last character seven times
using the private clipboard. Each request runs without inspection for
900 ms. The harness verifies exact source and focus, one Low Explosion
burst, 24 particles emitted for typing or 12 for copying, and retirement.
The first burst is reported separately. The table pools the six warm
bursts per action, in milliseconds, on the same machine as above.

| Source and action | Earlier median | Earlier p95 | Updated median | Updated p95 |
| --- | ---: | ---: | ---: | ---: |
| Plain text, typing | 24.504 | 27.952 | 18.659 | 20.311 |
| Plain text, copy | 22.619 | 25.809 | 18.832 | 20.322 |
| Typst, typing | 23.002 | 26.948 | 18.564 | 20.341 |
| Typst, copy | 24.610 | 28.731 | 18.882 | 20.352 |

Release builds `8cf206be49ff` and `d595255f7a5b` are identified by the
first 12 digits of their SHA-256 hashes. The earlier timer waited 16 ms
after submitting the frame. The revised timer accounts for time spent
preparing and submitting it. Both runs measured intervals between Blood
effect draws on the offscreen rendering path. They exclude display
presentation and do not time GPU execution or establish a monitor refresh
rate. Each result is one local run. No screenshot was taken during timing.

On 29 December, build `192f5cad6268` completed all 28 bursts on the same
Mac. Warm median / p95 preparation intervals in ms were 20.862 / 23.520
and 20.920 / 22.822 for plain text typing and copy, and 20.776 / 23.136
and 20.980 / 23.202 for the same two actions with live Typst preview.
Each burst retired by the next check. These were separate runs from the
history, launch and source highlighting probes.
