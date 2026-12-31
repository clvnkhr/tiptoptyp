# Blood editor performance

See [the 30 December preview and grammar measurements](../docs/performance.md#blood-preview-and-grammar-memory-30-december-2026)
for the direct Metal upload, page release and bundled LTeX+ results.

Measured on 27 December 2026 on an Apple M2 Max with 32 GiB of memory, macOS 27.3.1, Blood 0.0.23 and the existing Rust optimized test profile. These are local results on the same Mac. Use the commands below from the repository root.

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
