# Help and editor decorations

Open **Help → Help & Tips** or **Settings → Help** to browse help topics. Use
**Search help** to open matching topics. Shortcut tables show the effective
platform bindings including custom overrides. Closing Settings closes Help, and
Find returns to settings search. The JSON button returns to the JSON editor.

**Commands** in the title bar searches actions and settings together. Choose a
setting result to open its category and reveal the control. Choose a document
action to run it in the current editor context.

Under **Settings → Tools → TeX tools**, citation summaries show author and year
from resolved project bibliography entries. Label usage counts show indexed
references across the project and open those references in Explorer on click.
Resolved file paths show the workspace-relative target of literal inputs and
supported graphics when it adds information beyond the spelling in source.
These three hints work from the project index without a compiled PDF, and
each has its own toggle. Number display has a separate Inline or On hover choice.

Under **Settings → Editor**:

- **Auto-close delimiters** is on by default. In TeX it also closes
  `\[` with `\]` and `\(` with `\)`. Return after `\begin{env}` creates an
  indented body and a closing `\end{env}` at the opener's indentation; an
  existing matching end is reused. The `document` environment keeps its
  unindented body convention. Paste remains literal.
- The nearest enclosing matched pair has a background highlight while its
  contents are edited, in both TeX and Typst. Nested pairs take precedence.
  TeX environment commands also participate in matching and rainbow colors;
  bracket-like text inside comments and literal payloads stays excluded.
- **Wrap lines** toggles soft wrapping without rewriting source. The existing
  Toggle line wrapping action is available in View and Keyboard shortcuts.
- **Indentation guides** is on by default. **Guide character** accepts one
  visible character, such as `│` or `┆`. Guides follow the current block: its own indentation and enclosing indentation
  levels only, including arbitrary alignment columns. Dedenting drops deeper
  guides; levels from unrelated blocks do not carry over. In multiline Typst math
  and standard TeX math environments containing genuine `&` markers, row padding is treated as equation
  alignment rather than nesting. Alignment guides sit after genuine `&` markers,
  carry through continuation rows and never cut through other text. Escaped
  markers, comments and verbatim text are ignored; nested TeX environments restore
  their parent's alignment on exit. Blocks without markers use ordinary
  indentation guides, including unaligned children of aligned environments.
  Custom TeX macro expansion is not evaluated. Tabs use the configured space indent,
  or four columns when Tab inserts tab characters. Wrapped continuations,
  folded rows and non-leading whitespace are not decorated.
- **Highlight uses of local definitions** is optional. It emphasizes references
  and calls to names defined or changed in this document; declaration sites keep
  their normal syntax highlighting. Typst bindings follow lexical scope, including
  function parameters, loop variables and destructuring. TeX macro and custom
  environment uses are recognized from source declarations. Comments, strings,
  raw/verbatim text and unrelated field or argument names are excluded. This
  does not resolve imported definitions or evaluate dynamic TeX expansion.
- **Custom text highlights** contains literal, case-sensitive text matches and
  per-row foreground, background, weight, italic, underline and strike controls,
  with a live sample. TODO/FIXME have accent, bold, underlined defaults.
  Add a rule such as `#mycomment` or `// TODO:` to make your own constructs
  prominent. Disable or remove a row to stop matching it. Empty matches do
  nothing. Later matches take priority over earlier matches on overlap.

All options persist through the same settings update path and are editable in
validated JSON. Highlight rules are limited to 100 entries with 256 characters
per single-line match; guide characters and weight ranges are validated.
Source, character offsets, undo history, folding and search are unchanged.
Search highlighting is painted after custom highlighting so matches stay visible.

Decorations are applied when the existing syntax layout cache rebuilds; idle
frames reuse the decorated job. Match boundaries are swept in order rather
than comparing every syntax section with every match. Guide painting visits
only visible rows and bounds horizontal work to the clip rectangle.

# Tooltip sizing

Native text/Markdown hints now measure their visible contents, including code
fonts and headings, instead of enforcing a 280-point minimum width or reserving
an unused title row. Link targets do not contribute to width. Long documentation
still wraps and scrolls within the viewport cap, and the current size is cached
until content, fonts, style or available width changes. Settings-local hints and
ordinary egui hints already size to text; image/PDF hovers retain their fitted
image geometry.

# Checks

`editor_preferences` is the native journey for Help, settings search, guide,
local-use and wrap toggles, source preservation and close/focus routing.
`controls` additionally verifies short native tooltip width, captures its own
focused viewport when review is requested, and exercises preview navigation,
dragging and repeated Outline transitions for both preview backends.

```sh
python3 scripts/test-desktop-ui.py --journey editor_preferences --capture-review
python3 scripts/test-desktop-ui.py --journey controls --capture-review
```

The optimized layout-cache measurement is opt-in:

```sh
cargo test --release --bin tiptoptyp decoration_cost_measurement -- \
  --ignored --nocapture --test-threads=1
```

The source-change scanner comparison is recorded in
`docs/performance-results/local-use-highlights-2026-10-09.json`. On macOS arm64,
the same optimized binary compared the former declaration scanner with the new
use scanner over 500 definitions and 500 uses. Median costs per edit were
3.895 → 0.336 ms for Typst and 0.620 → 0.145 ms for TeX. Typst reuses the editor's
incremental syntax tree, eliminating the former second parse. These are scanner
measurements, excluding layout, shaping, native rendering and preview work;
cached highlighting is covered separately by deterministic cache-reuse tests.
