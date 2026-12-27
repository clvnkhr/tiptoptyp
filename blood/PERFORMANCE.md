# Blood editor performance

Measured on 27 December 2026 on an Apple M2 Max with 32 GiB of memory, macOS 27.3.1, Blood 0.0.23 and the existing Rust optimized test profile. These are local results on the same Mac. Use the commands below from the repository root.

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

## Blood launch and first preview

```sh
python3 -B blood/tests/runtime.py
```

The same optimized Blood executable opens a private copy of the 812-byte theme fixture at the default 1512 × 887 point size. The first state response verifies that an editor exists. The first preview response verifies the renderer and painted page. The five physical footprint readings per run start 200 ms after that preview and use macOS process usage counters for the app and its own children. The edit measurement includes CLI dispatch and a second round trip for the observed caret, on each of 48 single-character insertions.

| Renderer | First state | First preview | Editor | Including helpers | Edit round trip |
| --- | ---: | ---: | ---: | ---: | ---: |
| PDFium | 155 ms | 528 ms | 89.6 MiB | 122.3 MiB | 5.14 ms |
| Tinymist partial | 134 ms | 212 ms | 89.6 MiB | 148.6 MiB | 4.42 ms |

Each figure is the median of three launches or of their per-run medians. Filesystem caches were uncontrolled. The windows were hidden and grammar services were absent. These measurements omit external system services and do not establish comparative startup time or memory use for the Rust app.
