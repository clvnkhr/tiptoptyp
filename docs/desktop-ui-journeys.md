# Real desktop UI journeys

This lane launches the actual macOS editor, posts native mouse and keyboard
input, and checks observations from the running document window. It complements
`egui_kittest`; it does not replace focused deterministic tests or prove native
visual composition from state alone.

## Run

Use a logged-in macOS desktop with Rust, Swift and the repository's fetched
PDFium/toolchain dependencies. Grant Accessibility/input-posting permission to
the launching host (for example Terminal or Codex) in System Settings → Privacy
& Security. The runner checks permission without prompting or silently skipping.
Do not type or switch apps during a run: the driver refuses input when the
fixture process is not foreground.

```sh
python3 scripts/test-desktop-ui.py
python3 scripts/test-desktop-ui.py --journey panels
python3 scripts/test-desktop-ui.py --journey settings_links
python3 scripts/test-desktop-ui.py --journey tool_defaults --capture-review
python3 scripts/test-desktop-ui.py --journey indentation
python3 scripts/test-desktop-ui.py --journey problems_focus
python3 scripts/test-desktop-ui.py --journey activity --capture-review
python3 scripts/test-desktop-ui.py --journey preview_find
python3 scripts/test-desktop-ui.py --journey tables
python3 scripts/test-desktop-ui.py --journey arxiv_tables
python3 scripts/test-desktop-ui.py --journey math_grids --capture-review
python3 scripts/test-desktop-ui.py --journey terminal_find
python3 scripts/test-desktop-ui.py --journey command_palette --capture-review
python3 scripts/test-desktop-ui.py --journey overleaf --trace-preview
python3 scripts/test-desktop-ui.py --journey file_versions --release --capture-review --trace-preview
python3 scripts/test-desktop-ui.py --journey preview_jump --capture-review
python3 scripts/test-desktop-ui.py --journey pdf_link_preview --capture-review
python3 scripts/test-desktop-ui.py --journey typing_particles --capture-review
python3 scripts/test-desktop-ui.py --journey effects_pacing --release
python3 scripts/test-desktop-ui.py --journey terminal_load
python3 scripts/test-desktop-ui.py --journey parked_panes
python3 scripts/test-desktop-ui.py --journey terminal_theme
python3 scripts/test-desktop-ui.py --journey explorer_files --capture-review
python3 scripts/test-desktop-ui.py --journey explorer_toggle --release --capture-review
python3 scripts/test-desktop-ui.py --journey pdfium_resize --release --capture-review
python3 scripts/test-desktop-ui.py --journey background_fades --capture-review
python3 scripts/test-desktop-ui.py --journey images
python3 scripts/test-desktop-ui.py --journey find
python3 scripts/test-desktop-ui.py --journey empty
python3 scripts/test-desktop-ui.py --journey workspace_switch
python3 scripts/test-desktop-ui.py --journey git_setup --capture-review
python3 scripts/test-desktop-ui.py --journey git_github --capture-review
python3 scripts/test-desktop-ui.py --journey startup_preview
python3 scripts/test-desktop-ui.py --journey diagnostic_fix --diagnostic-fix-model-dir /absolute/prepared/liquid-cache
python3 scripts/test-desktop-ui.py --journey focus
python3 scripts/test-desktop-ui.py --journey undo_history --capture-review
python3 scripts/test-desktop-ui.py --journey preview
python3 scripts/test-desktop-ui.py --journey pdf_output
python3 scripts/test-desktop-ui.py --journey print_pdf
python3 scripts/test-desktop-ui.py --journey markdown_preview
python3 scripts/test-desktop-ui.py --journey tex
python3 scripts/test-desktop-ui.py --journey tex_magic
python3 scripts/test-desktop-ui.py --journey tex_documentation
python3 scripts/test-desktop-ui.py --journey citation_import
python3 scripts/test-desktop-ui.py --journey tex_editing
python3 scripts/test-desktop-ui.py --journey tex_backslash_closers
python3 scripts/test-desktop-ui.py --journey tex_intelligence
python3 scripts/test-desktop-ui.py --journey tex_save
python3 scripts/test-desktop-ui.py --journey tex_preview_scroll --capture-review
python3 scripts/test-desktop-ui.py --journey harper_math_prose --release
python3 scripts/test-desktop-ui.py --journey comment_controls --release
python3 scripts/test-desktop-ui.py --journey comment_controls_settings
```

The runner compiles a separate `desktop-ui-tests` feature build and copies it
into a uniquely identified temporary app bundle. It launches one editor window
with a disposable document, fresh settings and session storage.
The `startup_preview` journey launches with no document argument and requires an
empty workspace with zero tabs. It then opens the runner's explicitly written
`journey.typ` and checks its actual visible Tinymist preview. Ordinary startup,
new windows and empty workspaces do not receive an automatic demo. Snapshot and
QA scenes select their fixtures explicitly.

Use `--release` for the optimized production profile; the profile is recorded in `result.json`.
The focused `explorer_toggle` fixture adds 1,800 long comment rows to exercise
source reflow while preserving the three-page preview. It also closes, reopens,
and drags Explorer while Code/Preview-only views hide the split editor, then
checks that returning to Split preserves the independent divider. Its focus
checks cover explicit Code focus and Cmd+F after closing a focused Explorer.
The `images` journey also starts from a typesetting document to check that an
active image remains visible beside a popped-out designated source preview, with
no duplicate main-window preview divider, and restores correctly on closing it.
Preview/controls/tabs/layout/background/all runs
use a three-page Typst document and require working Tinymist, Typst and PDFium tools. The `panels`, `terminal_find`, `terminal_load` and `terminal_theme`
journeys currently require the system `/bin/zsh`; it isolates zsh startup files
and shell history with `ZDOTDIR`. No user document is opened. The fixture app
and its process group are terminated on success or failure.

Multiline fixture input uses an acknowledged native paste. The adapter holds the
previous clipboard representations in memory, waits for the runner to observe
the expected source fingerprint, then restores them unless another process has
changed the clipboard meanwhile. Native Copy checks likewise hold the prior
representations, acknowledge only whether the selected fixture text was copied,
and restore only that observed copy if no newer clipboard write occurred.
An unmatched write is left alone because it could belong to another process.
Copy/paste adapters are stopped and reaped on restoration timeouts; such a run
fails and does not claim that restoration succeeded. Clipboard contents are
never written to logs.

Normal builds contain no inspection endpoint. A feature build only starts one
when `TIPTOPTYP_DESKTOP_TEST_DIR` names a fresh private directory (mode 0700).
That directory owns both the settings file and a mode-0600 Unix socket.
The socket accepts `snapshot\n` or `snapshot <viewport>\n`; there is no command or state-mutation API.
The targeted form uses the exact observed document viewport identifier. It accepts
only that document frame and labels DOM observations with their renderer viewport;
callbacks from a previous owner are discarded. Multiwindow journeys must check
both owners, even when the pages and selected backend look identical.
It requests an egui repaint and one native redraw per existing viewport, then
waits for a fresh document UI pass with a deadline. The native wakeup avoids
losing an observation to repaint coalescing during a finishing theme-change pass.
Document state and hit targets are published atomically so a following frame
cannot overwrite half of an observation. It does not write per-frame files or
run a background repaint loop.

The input adapter uses AppKit to activate the fixture process and inspect native
windows, and CoreGraphics to post ordinary mouse/key events. The production
build currently does not expose all egui controls through macOS accessibility,
so clicks use named hit rectangles observed from the actual widget responses.
These are screen coordinates including interface zoom, not hard-coded offsets.
Foreground ownership is checked by the driver that posts the input. A refusal
prior to posting may recover focus once. Key bursts stop if the app loses
foreground and a partially delivered burst is never replayed.
The driver rejects missing, disabled, hidden or stale targets. It posts a native
move, then waits under a deadline for fresh, settled geometry before its single
click. A search-scroll animation may finish during this readiness wait; an
already posted click is never retried. AppKit/WKWebView
can suppress passive root-view hover, so hover is diagnostic rather than a click
prerequisite; every action must still produce its asserted result. Its observations
cannot invoke application handlers. Startup waits for the native document window to register its title and window
attributes, then activates it and waits for focus. Native event edges are separated by 50 ms so move/press/release
are delivered across event-loop turns; outcome assertions still wait on state.
The preview drag regression separates mouse-down, held moves and release, then
checks the native button state to prove its stationary frames precede release.
Its cleanup releases the button even if an input receipt or assertion fails.
Query-focus checks wait for the focused widget's next fresh frame before typing;
they do not click the field to compensate for an incorrect Cmd+F handoff.

## Current coverage

See [the promotion audit](desktop-ui-audit.md) for the original tests, the portions
now exercised through the real app, and the lower-level coverage retained.

The focused `overleaf_local_files` journey selects an explicit working folder,
verifies its exact path after hydration, double-clicks a downloaded bibliography
and checks the native file path, text and pinned preview. It creates and edits
a document, duplicates it, renames and moves it, then removes the original and
empty folder. The fixture verifies a nested bibliography and 7 MiB binary dropped
into the working folder and checks that generated TeX output stays local.

The focused `overleaf_link` journey reviews a populated local workspace against
a loopback server, cancels, links, forgets and relinks through the ordinary
connection window. It checks the password paste with native Cmd+V and an
unnamed HTML input whose value stays in WebKit. Reconnection must enter review
without duplicating writes. Adding a bibliography to the original folder must
then update both Explorer and the server.

The `overleaf` journey also exercises **Local folders → New Workspace…** with
native input: Cancel leaves no folder, invalid names and existing folders are
rejected, and a new local folder is created. Changing to it asks about the dirty
project source; Cancel retains its current root and every page. **Use for an Overleaf project** reveals
no project field in the creation form. Create opens the usual Overleaf window
with the new empty folder selected for offline storage. The browser phase starts
from login without a project connection, verifies the usual storage row and
folder remain visible through project-address edits, and uses Reset at login to
clear the pending choice and hide the row. The connected-project phase also
chooses a project in that window while retaining the folder without connecting;
the new workspace gets a separate login profile while its original account is
paused and its dirty pages remain bound. Returning to the active project and
choosing Reset restores its original profile and storage, refreshes the
connection, then returns focus to the unchanged source editor.
Actual workspace changes close the departing workspace's pages after the usual
unsaved-change choices, as covered by `workspace_switch`. The Overleaf journey
also Cancels genuine root changes and requires the current dirty source,
selection, preview and connection to survive. Merely toggling the chooser
between Local folders and Overleaf does not change the workspace.
Deterministic tests cover input validation, labelled controls, disabled busy
controls and filesystem collisions.

The macOS **Passwords…** action has deterministic launch/fallback/error coverage.
The automated journey does not open or unlock the user's password store. A
manual check can open it, unlock a saved Overleaf login, and paste that login into
the embedded sign-in page; report that result separately. Opening Passwords alone
does not establish successful sign-in, automatic autofill or Safari-session
sharing.

| Journey | Input and assertions |
| --- | --- |
| explorer_files | Selects an actual folder row, captures its idle selected disclosure when requested, and collapses/expands it through the existing arrow hit rectangle; fresh child targets must disappear/reappear without changing the source owner. Folder and file context menus create empty named documents in the correct directory and open their tabs. Typing filenames stays in the native prompt; Cancel creates no artifact and colliding names report an error without overwriting bytes. Duplicates a file and a folder, verifies their initial copy names and exact recursive bytes (including a binary payload), renames each through the native prompt, and proves the original document, originals and preview owner remain intact. All fixtures live in the runner’s disposable workspace; no user files are touched. |
| typing_particles | Requires factory defaults (effects off, Medium density, Explosion per action), previews an effect without changing preferences or source, enables Editor effects through native Settings, then selects all five particle styles for Typing. Gives the other keyboard actions independent styles and verifies changes preserve every unrelated action preference and emission history. Each enabled action must produce exactly one cause-tagged burst with bounded live counts and actual GPU draw/upload evidence. Covers keyboard comment/uncomment, Copy, Paste, Cut, Undo/Redo, newline/delete/indent, and popup Copy/Toggle Comment; clipboard writes are verified and restored. Selects particle-Off Shake for Typing, Flash for Indent and Glow for Newline and observes their real finite amplitudes with no particle uploads/draws, then verifies every individual effect Off. Checks light/dark appearance, expiry/no idle draws, quiet navigation/menu dismissal, Settings input, empty-history commands and master-disabled typing with all feedback kinds still configured. Restores all per-action preferences and appearance, including on failure. Also runs inside editor_preferences; optional fresh transient framebuffers for each style, both appearances and command effects |
| effects_pacing | Optimized, observer-free particle callback measurements in saved large plain-text and Typst files with a confirmed live Tinymist preview. Uses native Settings JSON to select Low Explosion effects and snapshots on/off, then measures one first and six warmed Typing/Copy bursts per document. Verifies exact action/source/focus, bounded ledger continuity, finite expiry and shader/callback clock consistency; reports early/late intervals without an FPS threshold |
| panels | Cmd+5, repeated Terminal/Problems selection and hide/reopen; stable panel height across 30 fresh frames per sample; native terminal typing runs an isolated shell, Off reaps it and remains off across panel transitions, Restart starts a different shell; the header button opens a second shell with its own PID, the numbered switcher moves between shells, a real vim click moves its cursor, exiting one shell leaves the other parked; document stays unchanged |
| problems_focus | Both effective preview backends hand keyboard ownership to Problems; blank-area/header clicks retain it, typing/paste/undo/comment shortcuts cannot change source or invert preview pages; Cmd+F focuses Problems search, native typing and Select All/Backspace edit only its query, and Find/Replace cannot open source Find. Closing/switching panels releases focus so source typing resumes; preview → Terminal handoff delivers real shell input. A private 48-help Typst file produces real Harper help and compiler errors: initially compact flat rows keep the filter strip hidden; native wheel-up reveals it, wheel-down hides the inactive strip without resetting result scrolling, and selected filters stay pinned through scrolling. Combine source/type/search filters, search case-insensitively, enable optional grouping and collapse/expand it, return to flat rows, show zero matches, reset every filter, and navigate an original diagnostic after filtering without changing source. |
| preview_find | Both effective backends: preview Cmd+F opens and focuses the query without another click, subsequent Cmd+F and typing stay in that field, the source and preview palette stay unchanged; header dragging follows the full pointer displacement and holds a stationary pointer for at least 0.4 seconds and eight fresh frames without drift; a popped-out viewer also opens its hidden controls with Cmd+F ; PDFium query typing/replacement/clear retains ready pixels and unchanged raster request/admission counters |
| tables | Real Typst and named TeX workbenches: cell Cmd+A/typing changes only the draft, Cancel preserves source, Apply updates once with original column widths/rules or TeX placement/row height, and Undo/Redo restores exact source; whole-generated Typst and dynamic-column TeX tables are absent from a fresh source context menu; invalid drafts disable Apply and are repaired in the same grid cell. Both languages also exercise a compact minimum-size 36-row grid with long keyboard-edited cell text, real wheel scrolling and fixed Apply/Cancel footer; Typst verifies Tab moves to the next cell. Optional fresh table framebuffer for separate visual inspection |
| arxiv_tables | Opens private copies of three attributed arXiv TeX excerpts through native Open and detects each table with the source context menu. Edits grid cells in both SciPy tables and the merged/format-rich Platonic metric table; the latter retains its complete cell wrappers and citation. Cancel preserves the complete original; Apply changes only the chosen literal, including all surrounding whitespace, rules, macros and preamble, and one Undo restores the exact file. Optional fresh table framebuffers for separate visual inspection |
| math_grids | Opens private copies of the checked-in TeX and Typst math fixtures. Edits array, pmatrix, cases, mat and vec grids through the native context menu. Formula fields remain editable, keep math syntax without extra wrappers, and do not start compiler sampling. Cancel preserves the file; Apply changes only the chosen formula and one Undo restores the exact source. A matrix row-count control adds a third zero-filled row and applies/undoes exact math syntax |
| pdf_link_preview | A four-page TeX paper has both Section 4 and citation [4]. Hover the citation, verify the offscreen bibliography fits the full page width, zoom, drag and reset without moving the main PDF, then click the heading and verify the caret at the correct entry in the bibliography file. Run this journey separately. |
| preview_jump | Right-click source → Reveal in Preview and preview → Reveal in Source in TeX/PDFium and both Tinymist modes, including a detached Tinymist preview; original clicked positions survive moving to the menu, right-click alone does not navigate, source focus returns after inverse navigation, a visible destination pulse is centered on the mapped page/caret and retires without reappearing; native Settings edits apply a 1500ms/150% effect, source and preview Off controls independently suppress only their cue while navigation/focus still work, both settings restore afterwards, and navigation leaves source files unchanged |
| command_palette | Cmd+Shift+P focuses palette search; an unmatched query cannot execute, mixed/lowercase queries return identical actions, Up/Down select exactly one enabled row, Enter and a row click each toggle wrapping once, and Escape/outside clicks preserve source and pending commands. A private real terminal retains keyboard ownership through cancellation and command execution, Comfy Preview toggles exactly once from that terminal, and palette Find targets its query instead of source Find. Native Settings ignores the document palette shortcut. The standalone journey also closes the final clean tab, creates exactly one empty document through palette New, then reopens the unchanged launch fixture; aggregate runs preserve existing tabs. Optional fresh popup framebuffer for separate visual inspection |
| terminal_find | Focused terminal Cmd+F searches a real isolated shell, including three case-insensitive matches separated by hundreds of scrolled-off lines; Cmd+G/Shift+Cmd+G and Enter/Shift+Enter step exactly once and wrap, button navigation reveals the match; Cmd+A changes only the query; grid Escape leaves search open, grid Cmd+F refocuses it, focused Cmd+F/Escape and one close click hide it; queries and matches stay separate between two shell panes; source stays unchanged |
| terminal_load | A bounded, isolated Python process redraws the real PTY at requested 30/60 Hz; native per-character typing must change only the focused scratch editor, with exact source/caret and worker output advancement; completed producer receipts record actual frames and terminal Off reaps the pane. This is interaction coverage, not a key-to-pixel latency measurement |
| terminal_theme | First output from a private real PTY queries foreground/background, all 256 palette entries, and color scheme; Light→Dark and a different dark palette each report exactly once to the opted-in application; 30 fresh frames require no notification churn; Off reaps the child and source stays unchanged |
| explorer_toggle | Cmd+1 repeatedly hides/restores Explorer before and after divider drags with Tinymist/PDFium and both divider policies; concurrent native-key observations reject empty closed-panel frames and independent preview-edge movement; large-document typing/undo still work afterward; a nearly full-height bottom panel leaves a short vertical divider for optional framebuffer inspection |
| parked_panes | Sets the inactive-window delay to 0.5 seconds in a private Settings store. The source, Explorer and Terminal panes park while the same PDFium preview remains ready. Activation and the first typed key replace the exact selection in an unsaved TeX buffer. One Undo restores the draft and the fixture's disk bytes stay unchanged. The opt-out leaves all panes live beyond the same delay. Requires the system zsh and a working TeX compiler. |
| status_notifications | Pushes a private local Git repository with no remote. Verifies that the error reaches the bottom bar even with Git collapsed. After the next action, the previous message floats directly above the bar at the same width. Opens history by shortcut, selects and copies the full Git error by keyboard, closes with Escape, and uses F6 to refocus source. Turning off floating history leaves the bottom error report available. Optional main viewport capture shows the actual error overlay. |
| inactive_preview | Full and partial Tinymist create and finish rendering while Settings owns their inactive document window and Finder is foreground; actual DOM readiness and effective backend are checked for root and secondary document windows, with no activation stealing or source mutation |
| pdf_layout | A generated PDF opens beside a designated Tinymist partial preview; repeated Code/Preview/Split layout-picker changes and shortcuts hide the chosen pane, preserve both tab identities, render the PDF through PDFium, leave its bytes untouched, and restore the original source after closing |
| images | Image dark mode, an explicit original-color baseline, repeated toggles and Dark/Light/Follow page choices; initial image preference restored; exact bounded RGBA/alpha observations, unchanged original file, original source restored on close; optional fresh framebuffers for separate visual inspection |
| find | Cmd+F with Find focused, repeated Replace clicks, one close-button click; expected popup state and stable measured native height after every action |
| empty | Close every tab and require a zero-tab workspace. File → Make Demo File opens a real save panel: Cancel leaves no tab or file; Save creates a named `.typ` whose disk bytes match the opened source. Closing it restores the empty workspace; explicit Cmd+N then creates one blank document |
| workspace_switch | Focused workspace replacement through the real local chooser: a clean active file and parked dirty file remain intact after Cancel; Discard closes every old-owned page and opens an empty destination. A dirty destination retains its tabs when the same root is selected. Save persists its exact bytes before returning to the parent workspace, closes its owned tab even though the file is physically inside that parent, and a later visit restores only the destination’s saved remembered file. Uses private text files and excludes this destructive-to-fixture lifecycle from `all`. |
| startup_preview | No-path launch has zero tabs and no demo source. Native Open chooses the runner's real `journey.typ`; that sole tab must own its ready, visible three-page Tinymist preview |
| tex_editing | Named `.tex` file, Unicode caret and undo/redo, 320-line source, `%` comment round trips including active line endpoints, math/bracket selection wrapping, literal TeX command search/replace with undo/redo; separate source fixture checks the actual TeX highlighter, cached scalar matching ranges, automatic pairs including `\[...\]` and `\(...\)`, closer skipping without an edit, atomic pair deletion, Undo/Redo and display-dollar creation; Enter-generated environment ends with indentation, raw/custom/nested environments, existing-end suppression and disabled pairing; persistent innermost environment/math and Typst body matches with stable source/ownership; repeated fold shortcut and palette collapse/expand, sticky-context shortcut/palette controls, and a real link context action dismissed without opening a browser; TeX project index includes headings, macros, packages, labels/references, an included source and its real bibliography; Subfiles opens that database and closing it plus explicit source-tab selection preserves the original source/caret/pinned preview and Explorer layout; Explorer selects a different `.tex` preview through its context menu without switching source, with PDFium readiness and index ownership checked; palette New Table opens a 2×2 TeX grid, cell edits stay private until Apply, Cancel is unchanged and Apply has one-step Undo/Redo; Cmd+N creates a clean blank TeX tab while preserving the pinned preview, and Cmd+W returns to the original source without a modal; template picker defaults to TeX, Cancel preserves ownership, Create is typed TeX before its native Save and closes cleanly afterward; original source bytes, included source and bibliography remain unchanged |
| tex_backslash_closers | Focused native regression: typed backslash provisionally oversteps a math closer without editing; continuing `\alpha` preserves the existing inline/display closer, and actually typing the closer skips it without a revision. Arrow arrival, same-position mouse clicks, Paste and document departure retire provisional provenance; Backspace rewinds its virtual prefix without editing. Environment ends use the same command-continuation and complete-end overtype rules. Exact source, scalar caret and source/preview/workspace ownership are checked; original preferences and source are restored. |
| tex_intelligence | Real TexLab/Badness readiness and Badness lint output; Harper prose versus math/text boundaries, old Harper/Badness diagnostics retained until refreshed, Problems navigation, accepting a document-defined TexLab command with undo/redo |
| tex_reference_hover | Checks real pdfLaTeX and Mathtools label numbering, expands a label’s reference group, and verifies a compact TexLab symbol card. Checks adjacent inline numbers, keeps all inline hints visible through Save, and switches to Hover in Settings to verify the numbers and source snippets there. Optional captures show the Contents guide, inline numbers, and symbol card. |
| tex_magic | TeX magic snippets through the real manager and completion menu, editable root placeholder, comment/header prefixes and Undo/Redo; a pinned child resolves its root compiler, unsaved root compiler edits and root redirects produce a fresh PDF at the resolved root, global TeX settings and original files remain unchanged, unrelated source tabs preserve the pinned preview, and Typst excludes TeX snippets. Owned synthetic engines verify routing and PDFium artifact admission; this journey does not establish TeX rendering accuracy |
| tex_save | New untyped buffer saved as `.tex` through the native panel, exact disk contents, manual save, clean close and reopening the saved file |
| tex_preview_scroll | A separate tall three-page TeX fixture receives three real edits with default scroll preservation, then three with optional TeX edit-follow enabled through Settings JSON. Each automatic compile must admit a new exact PDF revision, retain the source caret and keyboard focus, and either keep the user's visible page/offset or place the mapped baseline comfortably inside freshly painted bounds. No edit triggers an explicit Compile or Reveal action; automatic navigation remains silent and the original preference is restored |
| harper_math_prose | Real Typst and TeX mathematical-prose fixtures; clean completed diagnostics across display punctuation and compounds, native typing of a typo and repeated words (including across Typst inline formatting) at exact source locations/original paths, stale results retained after correction until a fresh clean result arrives; Typst and TeX ttt: off/on regions retain all six prose findings in the raw Harper payload while exact visible prose rows change 6 → 4 → 6. Additional raw findings are allowed only on standalone configured control-comment lines, and every provider's metadata findings must stay hidden. Source and disk are restored afterward. |
| comment_controls | Focused native Settings and source workflow for TeX and Typst. Settings → Comment controls exposes six editable marker bodies in Both, Formatting and Diagnostics pairs. Clearing a marker or entering a whitespace-equivalent duplicate shows an error while the effective settings remain unchanged; correcting it applies exact text and Reset restores defaults. Native Copy receipts plus reopening Settings prove all six custom values persist with their entered spacing. Source markers ignore whitespace: compact `%ttt:off` / `//ttt:off` openings and internally spaced closing markers exercise default common and all independent custom pairs in both languages. Real Tinymist/Typstyle and tex-fmt format both outer regions while preserving the exact protected source and every control line; one Undo restores the input. Common markers control both features; formatting-only markers leave prose diagnostics visible and diagnostics-only markers leave formatting active. Real Harper retains all six prose findings and any findings on configured control comments in its raw payload. Exact visible prose rows remain before and after the disabled region, on resumes all six, and metadata findings from every provider stay hidden. Additional raw findings at unexpected source locations fail the check. Keeps original file bytes and tab ownership, and restores settings. Requires bundled formatters; excluded from `all`. |
| comment_controls_settings | Settings discovery without formatter, network or model actions. Clicks the dedicated Comment controls category, verifies all six marker values through native Copy receipts, and repeats navigation using literal `ttt:off`, `diag: off/on`, `%fmt:on` and `//diag:off` searches. Every navigation requires all six editable fields to be freshly observed. Compares complete applied preferences, source bytes on disk, document selection and tab/preview ownership before and after. Excluded from `all`. |
| harper_settings | Real Harper Problems actions add a spelling word to the editable dictionary, fix one grammar problem, and fix all eligible problems with one Undo for each transaction; Settings can remove/re-add that dictionary word; capitalized-name filtering preserves sentence-initial and lowercase spelling errors and repeated-word grammar; an editable Harper style-rule override adds then removes only its own finding |
| dictionary_batch | Two Typst windows report different spelling errors through real Harper. The global Settings checklist shows both next to the personal dictionary. Uses Tab, Down, and Space to choose both words. Checking boxes preserves the current dictionary until Return adds both words in one batch. Each window refreshes and the separate grammar error and both source files are preserved. |
| liquid_selection | Opt-in real local Liquid model: wrapped Typst/TeX prose selected by keyboard and opened through right-click; disabled empty-selection action, exact outside-selection preservation, unchanged source before Apply and after Cancel, modal Undo/Cmd+W ownership, one-step Undo after Apply, complete before/after selection fingerprints including unchanged context and wrappers in both Unified and Side by Side settings, optional fresh review framebuffer for every language/style pair. Uses a prepared read-only model reference, verifies automatic first-use preparation into an empty temporary cache without an Install action or Python, and is excluded from `all`. |
| diagnostic_fix | Opt-in real local Liquid foundation-model inference for a live Typst compiler diagnostic: Problems/source-line right-click → Suggest fix, exact full-line Unified and Side by Side reviews, source unchanged before Accept and after Cancel, modal Undo ownership, local-line acceptance and one-step Undo, outside-source and owner preservation. Copies the prepared read-only reference into a private cache; no fixed responses, source injection or Python inference. Requires `--diagnostic-fix-model-dir`; excluded from `all`. |
| diagnostic_fix_setup | Fresh defaults require Harper off and LTeX+ on. Native Settings search opens Comment controls and reads all six marker fields, then finds Liquid fix suggestions, starts the actual download into an empty private cache and cancels it. Requires fresh busy/disabled-download/enabled-Cancel controls and cancellation completion, no published model, unchanged complete preferences and source ownership, and exact original preference restoration. No prepared model is required; a bounded real download is initiated. Excluded from `all`. |
| liquid_streaming | Focused opt-in long-selection subset: wrapped Typst and TeX paragraphs selected across visual word-wrap rows through native document navigation, then streamed partial suggestions with disabled Apply, complete model-token-bounded chunks, source fences, and one-step Undo. Uses its own initially absent cache and is excluded from `all`. |
| overleaf | One browser → file actions → storage/reconnect workflow in a single app session. Every phase returns to the unchanged saved local source with a ready preview, hides the manager and disconnects the transport. Browser-only transitions retain its tab owners; actual project-root adoption closes the old local pages, and returning through the chooser opens the saved local file with fresh owners. The browser phase intentionally retains its disconnected browser; the final storage phase retains only its offline persistent-project metadata. This detects leaked state between phases as well as their individual interactions. **Browser:** Opens the real browser on Overleaf login without creating a project connection; signed-in login redirects are accepted without claiming authentication coverage. Navigates to an ordinary loopback HTTP page and requires an actual page request. Invalid local/code URLs and URL credentials preserve the existing browser and source owner. Storage controls appear for canonical project addresses; a relative folder is rejected before connecting. Native Select All, typing, Undo/Redo and child shortcuts stay in their fields; Cmd+W and Hide retain the browser and unsent project options. Offline fixture data and no cloud writes. **Files:** Uses real pinned Tinymist previews and an authoritative localhost file API with CSRF protection. Connection must retire the old local preview and source tabs. After adoption, Explorer opens and pins a real server-owned `preview.typ` document that was hydrated through the authoritative project tree and document API. Native wheel input first scrolls a long local Files list past 80 points; connecting the small remote workspace must expose current nonempty `main.txt` and `fixture.bin` hit targets without any corrective scrolling. Through Explorer context menus and native prompts, creates a folder and TeX document, edits and confirms its save, duplicates it into a distinct server ID, renames and moves the copy, and deletes the original file and folder. Server contents, mirrored paths and active document are checked after receipts; unrelated server source and the current workspace’s pinned preview stay intact. No direct native IPC/state injection or cloud project writes. **Storage and reconnect:** The unchanged three-page Typst fixture has a ready, visible Tinymist preview before connecting. Actual project adoption closes its old pages. After hydration, Explorer opens the authoritative server’s real `preview.typ` document, which supplies the current workspace’s pinned preview for chooser and docked-review checks. A localhost HTTP fixture serves the official frontend socket/store surfaces to the real WebView bridge; no account, native IPC shortcuts or direct app-state injection. Holds one binary asset while source is shown, proves native typing is blocked until every file reaches disk, then edits and undoes source. Blocked native typing during held hydration and sign-in must start with no rejection warning, paint a visible acknowledgment, then let it expire while preserving the exact source, cursor/selection, tabs, preview owner and keyboard focus. The held-hydration attempt also captures a fresh root warning framebuffer when `--capture-review` is enabled. Its deliberately long Unicode project name must leave the separate thin status column aligned through hydration and readiness; a native hover opens status text without changing the source or selection. Ordinary local headers before connection and after temporary-project cleanup must have no current status target. Existing optional root framebuffers show the held and ready long-name header states. Explicit Disconnect, hiding the manager and returning to the original local root close all temporary-project pages and remove its owned directory; a second connection retains an exact custom namespaced local copy. Authentication is then enabled on that local HTTP server: a genuine project redirect to `/login` locks the exact dirty draft and selection; a native click submits an ordinary CSRF-protected form, receives a host-only HttpOnly session cookie, and lands on the `/project` dashboard. The native browser must return once to its bound project using a fresh browser, inbox and epoch on the same persistent session profile; the old login inbox is retired while the workspace lease and dirty source stay intact. Manual Reconnect advances one epoch, a successful login/dashboard handoff advances exactly one more, and cookie reuse without sign-in advances only the manual epoch. Editing stays locked until fresh source and the held binary asset reach disk. Recreating the browser through Reconnect must reuse that session without another login request; server-side expiry must require the form again and preserve the same workspace, source, tabs and selection. After the valid parent is fully ready, one native HTML button creates a same-project iframe and popup that attempt malformed native IPC; both must actually report IPC availability and the parent must stay healthy. Only sanitized counts and capability booleans are observed, never cookie values. This checks browser recreation, not persistence across an application restart. With a dirty selected source, changing its storage folder exposes Apply/Reset: Apply asks before leaving the dirty project root; Cancel preserves the session without creating a directory. The main Reconnect retains the current workspace and exact draft/selection and waits for fresh source and held-asset hydration. Reset restores the active storage settings and removes both pending controls; no save is sent. With a real unsaved draft, a remote Explorer root opens Overleaf, its chooser switches Local folders → Overleaf → Local folders without changing roots. Selecting the original local root opens the unsaved-change prompt; Cancel preserves every project page, source and selection. The remote root then reopens its existing Overleaf connection, returns to Local folders and dismisses with Escape. Optional fresh framebuffers capture both chooser surfaces and the root-docked comparison; current panel/diff bounds must contain the review without covering a visible preview. Server-side loopback transport loss plus collaborator edits exercise disjoint auto-merge and an overlapping full-source docked review: Cancel retains the draft, an explicit local resolution still requires Save and a server acknowledgment, then source and autosave are restored before cleanup. The same HTTP fixture emits official collaborator tracking events: single-click seeks once; double-click follows the viewport while preserving the local selection across the Save shortcut, including a distant cursor in a second document; local arrow navigation cancels follow; repeated double-click keeps follow active; triple-click stops; peer departure clears follow. Every followed location must publish a fresh visible root-editor caret, and the pinned Typst preview and both source documents stay unchanged. This checks local HTTP authentication, native session reuse, integration lifecycle and transport; it does not establish compatibility with Overleaf Cloud authentication or its production frontend. Main-frame navigation to a separate loopback sign-in origin must lock the exact unsaved draft and selection without a socket-disconnect shortcut; entering the project URL and reconnecting requires fresh source and asset hydration before editing. |
| latexdiff | Opt-in real LaTeXdiff through the command palette and one form: all file/options controls are directly available, native path/argument typing rejects output/input collisions, and editing the destination recovers on the same page. Create automatically opens the exact generated `.tex` in a separate pinned tab, shows creation/compile feedback, saves a fresh adjacent PDF with selected pdfLaTeX, and requires the effective PDFium renderer to display that artifact. Original files and prior tabs remain intact; closing the result restores its original source owner. A private sleeping executable configured through Settings makes busy Cancel observable and proves its process is reaped without a source or PDF output. Requires installed LaTeXdiff, latexmk and pdfLaTeX; excluded from `all`. |
| editing | Typing and Unicode replacement, undo/redo caret and saved-state indicator, acknowledged multiline paste, upward mouse/keyboard newline selection, direction-preserving comment round trips including a zero-column or blank active endpoint |
| vim_mode | A fresh plain-text fixture verifies Vim starts off, then enables it in Settings. Checks counted motions and deletes, native Vim undo and redo, Visual yank and put, linewise selection, Unicode Insert input, and distinct Normal and Insert status indicators in optional framebuffer captures. Remaps H, jk and a window chord through Settings, then moves the keyboard between Explorer subpanels, source and Problems. Checks exact writes with `:w` and Cmd+S, relaunches to verify the preference and mappings persist, and disables Vim to restore ordinary typing. |
| undo_history | Opens the Explorer Undo History graph, types a short native key burst, and verifies that one Undo reverts the whole burst. Forks history after undo. Right-clicks an earlier branch to compare it with the current branch, checks that − Earlier and + Later mark the exact nodes in the diff, then checks that Escape clears both markers. Selects each branch, checking the source, caret, original tab and visible current node. Rapid native Undo/Redo keys walk two nodes and return to the chosen branch. Optional capture shows the branch lines and highlighted current node. Closes the disposable tab and restores Explorer visibility. |
| search | Query focus, next/previous, case/regex toggles, replace one/all, undo and Escape |
| tabs | Previous/next with separate unsaved buffers and carets; original preview retained |
| activity | Requires the live Overleaf, Liquid, LaTeXdiff, TeXdoc, citation, version, table, Biber-cache and download indicators; opening Activity leaves unused integrations inactive. Actual service inventory grouped into compact build/preview, code, checks, files, Git and tools rows; native wheel reveals/hides inactive filters without offset fighting, Cmd+F/Select All/typing stays in Activity, group/state/text filters combine with exact source identities and counts, collapse/expand and flat/grouped mode preserve filters, empty results remain honest, reset and Problems handoff preserve document contents/caret/tabs and the user’s panel height. Optional fresh main-viewport framebuffer for separate visual inspection. |
| layout | Code/preview/split shortcuts and every compact Layout picker row with a live Tinymist child behind the native popup; Explorer hide/maximize/restore, editor setting shortcuts, panel maximize/Activity/close and picker hide/reopen preserve manual height and selected tab; Appearance’s Compact layout controls toggle restores every separate toolbar action and retains panel state |
| explorer_scroll | Native wheel input over long Files and Contents lists, then Files with Cmd+F's sticky search open; measured offsets advance and remain advanced across fresh frames |
| git_hunks | Three changes across a 180-line Typst Git document with a short sticky heading followed by a logical line that wraps across multiple viewports; a native scrollbar drag places the thumb's top on the first overview color and requires the corresponding actual gutter hunk to remain visible across fresh settled frames. The thin right-edge strip uses rendered change extents, actual content/viewport/thumb travel and a conservative sticky-header occlusion envelope that retains early changes, includes offscreen hunks, stays inside the code pane and retains its positions during real wheel scrolling without changing pane width. Double-clicking the Git file row opens the docked whole-document diff; its overview includes aligned old-only deletion rows and virtual gaps. Marker hover preserves focus, clicks open all lines at the selected change, navigation moves the live cursor and an offscreen hunk receives its finite reveal pulse after scrolling into view, individual reversions and edits outside the original hunk refresh immediately and undo/redo, Find retains keyboard ownership, Escape preserves the pane width, independent/fixed-width divider settings are exercised by real drags, selected text survives right-click/Copy and direct math conversion in the docked editor, and a diff button tooltip opens in a native window with Tinymist active. Optional fresh root framebuffers show the aligned thumb/hunk and docked comparison. |
| git_setup | Create and connect a real Overleaf storage workspace against a loopback fixture, work offline and save native source, then enter author, branch and local bare remote through Set up Git. Stage, commit and explicitly push the first backup; verify exact source/asset bytes, local author, origin/upstream and exclusion of all `.tiptoptyp` data. Configure Git prefills saved author choices; Cancel preserves configuration, its modal blocks workspace navigation, and switching after Cancel leaves no stale form. All fields and footer controls fit the actual native child viewport. Uses isolated Git configuration and no real account; excluded from `all`. |
| git_github | Real native GitHub mode, Sign in, Copy code and Open GitHub actions against an owned synthetic CLI and loopback provider. Approval is explicitly simulated service state, never real browser OAuth. A changed account is rejected before POST. Private repository creation leaves the remote empty until native stage/commit/Push. A delayed creation acknowledgement followed by Cancel/workspace change preserves an uncertain receipt across reopening; explicit Retry connection performs GET and connects without another POST. Source/asset bytes, private metadata exclusion and child form bounds are checked. No real GitHub credentials, accounts or repositories are used; excluded from `all`. |
| file_versions | Creates a fresh private named Typst file, edits and explicitly saves two- and three-page revisions through the actual editor, then opens File → Revert To. History opened from Code-only must occupy the code pane in Split view with its full diff beside a visible preview and no separate native history window. Real version selectors must identify the expected older/current fingerprints; typing into the read-only comparison leaves the buffer and disk untouched. Each side’s Preview PDF button must display that side’s fingerprint and exact page count in PDFium, hide the native Tinymist view, and preserve the current source. Restore replaces the complete buffer and disk; the pre-restore newer revision remains available for a second restore. Escape from a rendered older PDF returns to the current live preview; Cmd+W and Close also leave the source tab/window intact. Only the disposable tab is closed afterward. Optional fresh main-viewport framebuffer for separate visual inspection |
| folding | Repeated shortcut and gutter collapse/expand without losing headers or source |
| closing | Dirty-close Cancel/Escape preserve text; explicit Discard closes only the requested tab |
| controls | Both engines: stable outline popup size, app-switch hide/restore, outline/history/pages/zoom/fit/search, minimize/reopen, detach/return |
| settings_links | Opens Settings, navigates to Grammar & spelling through native search, expands LTeX+ setup and clicks its Configuration reference. Requires both the exact background-launcher success notice and an observed foreground browser, then returns to the same Settings window and compares reloaded complete preferences and unchanged source/preview ownership. Runs separately from `all` because it deliberately opens the system browser; needs no model download. Unknown browser bundle identifiers are reported as unavailable evidence rather than accepted as a pass. |
| indentation | Opens real named `.typ` and `.tex` fixtures and posts Return: structural blocks/environments, paired brackets, closing-block level, root document environment, literal mixed tabs/spaces and CRLF. Exact source/caret and whole-action Undo/Redo are checked with automatic pairing off/on and spaces/tabs. Multiline paste remains verbatim. Restores complete preferences and the original source/preview owner; included in `all`, no model dependency. |
| tool_defaults | Opens the local LTeX+ reference in Settings without activating a browser or changing preferences; Cmd+F stays in the modal and Cmd+W closes only the reference. LTeX+ and Harper Normal → Verbose → Normal clicks preserve provider activation, language, dictionaries, source/preview ownership and every restored setting, including executable selections. Requires no model download; included in `all`. Optional fresh Settings framebuffers for separate inspection. |
| settings_search | Cmd+F focuses Settings search, Down selects a ranked result, Return opens it and focuses its controls, and Space toggles the focused checkbox. Category switches retain the query and form edits. Search routes across Appearance, Editor, Writing, Grammar & spelling, Preview, Typst tools, TeX tools, Autofixing and Resources without resizing Settings. JSON drafts survive form navigation. JSON validation, reload, save and Find stay local. Cmd+N and Cmd+5 leave the document alone, and Cmd+W closes only Settings. |
| partial_preview | A standalone fresh profile first proves buffered Typst is the actual default renderer; a real 48-page A4 document with fractional point sizes then exercises partial preview; native End, Outline and wheel navigation refill visible ink, repeated zoom buttons and keyboard events grow/shrink actual paper geometry, and fit preserves coverage, and full → partial switching preserves both choices and restores the original session |
| partial_dividers | Six actual narrow/widen drags in each Tinymist backend, cached feedback, source preservation, current sharp handoff and the original viewport-top source point; separate from OS-reserved Control-scroll input |
| partial_cache_edges | A fresh three-page document in each Tinymist backend; Home then a clamped upward wheel must retain the same warm image; three 220-point narrow/widen cycles must use cached feedback, preserve the original live-document point at the visible top, and hand off within 1.1 CSS pixels; positioned native Ctrl-wheel must preserve the original source point under an off-center cursor; after divider release, clicking the source editor must transfer keyboard ownership away from the preview |
| partial_zoom_stress | The higher-resolution viewport cache is admitted, its setting disables/releases and reenables it, and real keyboard zoom records fresh cache hits/handoffs in both Tinymist viewers and advances the production native compositor counters; Home/End work after zoom/fit; opt-in dense 48-page matrix/nested-math fixture with unequal fractional widths; real-app partial zoom/refills on the dense fixture, full-viewer keyboard zoom and last-page tracking on the standard 48-page fixture, then return to the dense partial entry; actual paper-scale/ink assertions, cached native feedback through three narrow/widen cycles in each viewer, no stranded render flight after delayed duplicate resize notifications, and native/sharp scroll-anchor comparisons within 1.1 CSS pixels, and identity-based session cleanup |
| background_fades | Edit independent blur/transparency directions in Appearance through their actual dropdowns, require the requested and applied native directions on document and Settings windows, and reject uniform fallback for a requested directional effect. Transparency changes and repeated focus/Find typing preserve each controller and its application count; fullscreen removes both effects and restores the chosen directions afterward; both directions return to Uniform. No preview backend switching |
| background | Hidden Tinymist frontend loads before reveal; WindowServer accepts separate document/Settings blur configurations in Tinymist and PDFium; Settings/Find focus, theme changes and native maximize/restore retain their accepted radius and controller identity without reapplying blur; repeated off/on, Find typing and source preservation. Accepted radius records a successful native call, not compositor readback or composed pixel verification |
| focus | New Window starts with zero tabs and no demo. Targeted observations preserve that empty state and the original document throughout Settings opened/closed from alternating owners, minimize/restore, Finder app switch and closing the second window once |
| pdfium_resize | Compile an isolated three-page tall TeX fixture through the normal pinned-preview controls into the effective PDFium viewer without changing the Typst backend preference, fit width, and repeatedly drag the actual editor/preview divider with native mouse down/move/up. Every held frame retains the resident batch, active scale and request/admission counters, including a stationary hold beyond the settle deadline; each release publishes exactly one sharp batch at the final physical scale. Positioned native Command-wheel then zooms in/out on page three and checks the PDF point under the cursor against fresh painted-page geometry. It does not change macOS Accessibility Zoom preferences. Source and original session ownership survive. Bounded snapshot latencies are observations, not a presentation-rate benchmark |
| preview | Pin a real Typst fixture; switch PDFium → Tinymist through Settings; require the selected renderer to become ready; light/dark × comfy transitions; applied palette and live Tinymist DOM checks |
| pdf_output | Tinymist live preview and engine refresh do not create an adjacent PDF; PDF button and Cmd+R commit actual PDF bytes, edits mark it stale without overwriting it, failed builds retain the old file and clear the queue, corrected builds recover, and PDFium cache refresh does not write the adjacent file |
| print_pdf | Runs Print PDF through the command palette on a live Tinymist source and Cmd+P from a detached opened-PDF window. Checks each native Print sheet is attached to its initiating window and dismisses it with Cancel. A corrupt PDF reports a print error without opening a sheet. Preserves the source, opened PDF and adjacent output state. Excluded from `all`. |
| markdown_preview | Opens a Markdown document with a relative PNG, checks that unsaved source edits render fresh pages in PDFium, edits and resets the preamble through Settings, and verifies exported PDF text and the embedded PNG. Live updates preserve the source and adjacent PDF. Requires Poppler's `pdftotext` and `pdfimages`, plus cached Typst packages or network access. Run separately from `all`. |
| tex_autofix | TeX rule search and real Settings toggles, Cmd+. opens TeX Quick Fix, R applies the reference spacing rule, and disabled rules and Escape preserve source. Enabled bulk shortcut, cross-line reference whitespace, diagnostics-off and verbatim exclusions, idempotent repeat, single Undo/Redo and disabled-autosave disk preservation. The manual-save and autosave autofix checkboxes are toggled independently through Settings: native edits, manual Save and the actual autosave scheduler verify each off preserves spacing and each on writes corrected source while the other option has the opposite value, with clean completed save state and exact source ownership. Records both original default-off observations and restores original preferences; formatter is temporarily disabled through Settings to isolate exact autofix bytes. Status feedback verifies the applied count and the no-change outcome. |
| tex_refactor | Real TeX context-menu Inline command, Inline all uses and Define command from selection via the context menu, Quick Fix card and shortcut. Full-document diff checks cover exact token boundaries, comments and literal text. Inline is absent inside a literal, and Add label at cursor appears inside an unlabeled theorem and is absent in ordinary prose. Context menu, Command Palette search for `label`, and the Quick Fix number key all produce the same theorem label review. File → Add missing labels in this file reviews numbered section and theorem labels together. Escape, Cmd+Z and Cmd+W preserve the source revision and original tab. Return and the Accept button apply one Undo/Redo transaction, preserve an earlier edit and leave disk bytes unchanged with autosave disabled. `--capture-review` captures fresh inline/extraction child framebuffers for separate inspection (`tex-refactor`, modal salt `tiptoptyp-tex-refactor`). |
| tex_math_conversion | Actual TeX math context flyout and numbered TeX Quick Fix conversion submenu, dynamic inline/display choices, immediately adjacent punctuation moved into display, one-step Undo and disabled-autosave disk preservation. Status feedback verifies the conversion direction, punctuation move, and repeated Undo. The bracket submenu resizes a nested Unicode expression and undoes it in one step. |
| context_menu | Right-click on math opens the editor menu with a direct Convert row (Typst offers the other form; TeX keeps the side submenu on hover); choosing it rewrites the source and undo restores it; a plain-text line offers the standard rows with no Convert row; selected text survives right-click for Copy |

Find is a real native child viewport. The focus journey uses native Accessibility
window actions and verifies native focus independently of the inspection socket.
Other journeys reject unexpected document-owner changes.

Preview checks compare the effective page palette with each renderer's applied
palette. Tinymist additionally requires a rendered page, exactly one palette
filter in its ancestor chain, the expected paper color, and matching transfer
coefficients. This detects missing/double transformations and stale DOM state.
It does **not** prove final screen pixels: an on-screen compositor bug may still
pass DOM checks. No document content is included in DOM observations.

For independent composed-window inspection, run:

```sh
python3 scripts/test-desktop-ui.py --journey preview --review-preview
```

This pauses at each renderer's dark/comfy state for up to three minutes and
prints the exact isolated app path and a resume-file path. Inspect that app's
whole window using the approved computer-use tool (not another running editor).
Record the observation in the printed resume file to continue. The file is an
operator acknowledgement, not an automated visual assertion. Manual viewport
captures can be taken with Cmd+Shift+F12 and retained before fixture cleanup;
Tinymist's native child is not composited into that framebuffer capture.

Still to add: restored Typst → pinned TeX builds and automated assertions against
composed on-screen pixels. Save journeys explicitly use the native Go to Folder
action before confirming, so new documents stay inside the private fixture
workspace even when macOS defaults the panel to Documents.
The existing `scripts/test-native-windows.py` covers a separate native lifecycle
fixture, not those complete editor journeys.

Use `--capture-review` to retain the initial toolbar/root framebuffer and, with
`settings_search`, `tool_defaults`, `controls`, `preview_find`, `tables`, `problems_focus`, `terminal_find`, `command_palette`, `images`, `explorer_toggle`, `git_setup`, `git_github` or `all`, the affected settings/popup/search framebuffers for separate inspection. This is opt-in, never a visual
pass by itself. Use `--trace-preview` to retain native bounds/property traces.
`--review-failure` retains a failed fixture for up to three minutes and prints its
exact app path; writing the printed resume file allows cleanup, without changing
the failed result.

Hidden Tinymist preloading checks document/container readiness. WebKit may defer
animation-frame painting while its NSView is hidden; the background journey
separately requires visible pages after reveal without a document reload.

## Evidence and failure policy

Each run leaves `.tiptoptyp/desktop-ui-tests/run-*/` with:

- `result.json`: pass/failure, completed journeys, platform, exact binary version
  and SHA-256, Git revision/diff summary, and initial backend/settings state.
- `events.jsonl`: ordered native actions, observed targets and bounded state
  snapshots. No document contents are included. Preview runs also record read-only DOM
  palette/filter observations.
- `app.log`: app stdout/stderr, including startup failures.
- The isolated persisted settings file, when the app wrote one.

No journey is retried into a pass. Polling waits for explicit conditions under a
deadline; missing permissions, stale observations, premature app exit and timeout
are failures. Frame stability checks advance the real UI instead of sleeping for
an assumed animation duration. These are functional checks, not timing benchmarks.

```sh
# Build without claiming desktop execution:
python3 scripts/test-desktop-ui.py --prepare-only
# Real startup/inspection protocol only, without synthetic input permission:
python3 scripts/test-desktop-ui.py --observe-only
# Headless checks for the runner's drift detector:
python3 scripts/test_desktop_ui_contract.py
python3 scripts/test_desktop_ui_versions_contract.py
```

`--prepare-only` and `--observe-only` deliberately leave `passed: false`.
Observation success is recorded separately as `observation_passed: true`.
Neither counts as an interaction-suite pass. The drift detector checks include
the previously observed 3-point-per-frame growth and invalid/missing geometry.

For a focused subset of the shared `all` session, repeat `--only`:

```sh
python3 scripts/test-desktop-ui.py --only dialogs --only images --only math_grids
```

This uses one build and app session, preserves the usual journey order, and
records the exact requested/executed subset. It cannot combine with `--start-at`
or another `--journey`. Optional model/tool-specific journeys still use their
individual entry points. Omitted journeys never count as passes. The
[feedback-loop audit](test-feedback-loop.md) maps reduced matrices to retained
semantic and native evidence.

## Integration and next steps

The manually dispatched Desktop UI workflow targets a dedicated, logged-in
self-hosted macOS runner labelled `desktop-ui`. Its host must already have the
permissions above, and must remain unused while native input is running. It uploads evidence even on failure. It is not automatically
run against arbitrary pull-request code on a personal desktop.

Before merging a change to a covered interaction, run that journey and report
its result separately from Rust checks. Where native execution is unavailable,
state the missing capability explicitly; a headless or observation-only pass is
not a substitute. For preview work, first assert the requested and effective
backend and the displayed artifact identity. For pixel/composition changes,
retain the separate visual evidence required by `AGENTS.md`.

Extend this suite one demonstrated regression at a time: reproduce the old
failure, exercise the real input path, then assert the visible outcome and its
stability. A broad list of scenarios with no native execution is not coverage.

The Find journey also resizes the focused native popup twice through accessibility
and minimizes it, verifying that its document owner receives these operations.
This exercises the same macOS window attributes used by external window managers;
it does not execute a user's personal Hammerspoon configuration. Settings remains
an independently managed window. The Settings search journey now types invalid
JSON, verifies Save is disabled, reloads, saves a valid edit, and
uses Cmd+F to return to its search field without opening document Find.

`python3 scripts/test-desktop-ui.py --journey rectangle` is an optional local
integration check, excluded from `all`. It requires a running Rectangle and reads
its existing `almostMaximize` and `bottomLeftSixth` bindings from macOS preferences.
It sends those real shortcuts with Find focused and checks that the document
resizes while Find retains keyboard focus. It does not edit Rectangle preferences.

### Linked snippets

The `snippets` journey first filters Settings’ full-height snippet list, saves a row’s enable/disable toggle, opens its exact source with Edit, deletes just that row and restores the library. It then opens the dedicated Snippets window from Settings, verifies that source typing and Cmd+F search stay in that window, and uses Cmd+W to close only Snippets while preserving Settings and the main document. It searches and filters the master/detail library, edits and disables a bundled fraction, confirms that disabling removes its live completion, re-enables and expands the edited template, duplicates it, removes both the copy and original, and restores the defaults. It creates custom Typst and TeX templates through the highlighted source editor, changes each opening/closing delimiter pair using the explicit Rewrite markers / Keep source choices, saves, disables/re-enables, reverts an unsaved source change, and removes them. Default-looking `{{1:literal}}` text remains literal when the Typst snippet chooses another delimiter pair with Keep source. Exact document checks cover literal dollar math, backslashes and old `${...}` text, linked-field edits, undo/redo, provider symbols, and language/context scoping. The defaults use `{{1:value}}` in both languages; custom delimiter pairs are exercised independently. Bundled fractions are excluded from prose and comments; auto-miTeX dollar regions require TeX insertion while ordinary Typst markup retains Typst snippets. Optional framebuffer capture records both language forms of the dedicated manager with the full library visible (`snippets` framebuffer target). Run it with `scripts/test-desktop-ui.py --journey snippets`.
The native driver rejects a locked desktop before attempting input.

### CJK input and native candidate anchors

The `ime` journey reads the actual AppKit `NSTextInputClient.firstRectForCharacterRange` result at the top and at a scrolled line of a 200-line document, and requires that native hint to follow the visible caret. It temporarily selects the already-enabled Pinyin - Simplified source, types physical `n i h a o` keys, requires exact pending `nihao` text and checks the actual native anchor against a fresh IME caret inside the visible source viewport, then requires Space to convert it to exactly `你好` and checks the updated native hint. A collapsed preedit caret is valid; unconverted Latin text cannot pass the Chinese commit check. A Settings edit to 125% interface scale verifies the native coordinate conversion, then restores the original scale. A scoped driver restores the original input source on completion, failure or pipe closure; it never enables sources or changes input-method configuration. If Pinyin is unavailable, the check reports that limitation instead of skipping. The optional `--review-preview` pause leaves actual IME candidates visible for manual observation. Native hint geometry and committed input are interaction evidence, not a screenshot of the system candidate window.

The journey separately checks native committed CJK punctuation with the app's conversion preference off and on, then restores that preference in the isolated test profile. This does not assume a particular punctuation preference in the user's input method. Run `scripts/test-desktop-ui.py --journey ime`.

### Drawing recognition

`--journey drawing` maximizes Draw symbol, draws three native pointer strokes,
waits for real Detexify predictions, resizes the window, checks the retained ink,
and clicks the first insertable ranked prediction into a scratch document. It then switches to Detypify and Unicode output through Settings, checks that the retained ink is re-recognized by only that engine, inserts a result, and clears the canvas. The expected insertion comes from the same language/preference resolver used by the displayed row. No model result or
canvas state is injected into the app.

### Folding, selection wrapping and preview keyboard ownership

`--journey folding` covers both the short fold fixture and a 290-line document
with a 180-line code block. It wheels back to the fold header while leaving the
caret at the document end, collapses/expands without moving that caret or
scrolling to it, then folds with the caret inside the block and checks the visible
header destination over repeated frames. The source must remain unchanged.

`--journey selection_wrap` selects Unicode text and types every supported bracket
or symmetric delimiter, then checks native undo and redo. Deterministic editor
coverage also exercises Typst, TeX and plain text, disabled pairing, paste, and
selection deletion followed by typing in the same input batch.

`--journey preview_keyboard` verifies the effective PDFium and Tinymist backends.
Compilation, pointer hover and wheel scrolling must preserve source typing.
Switching a focused preview to code-only mode must restore source keyboard input.
Three click/Escape round trips per backend check keyboard ownership. Tinymist's
`t` shortcut must invert only the focused preview; typing after Escape must edit
source without changing preview colors. `--capture-review` captures the PDFium
focus outline and badge once; the root framebuffer cannot display the embedded
Tinymist WebView, whose focus and keyboard behavior are checked separately.

`command_palette` opens from the title-bar Commands button as well as its shortcut.
It opens the Labels section repeatedly, searches Help and jumps to the TeX number
display control through a settings result, preserving the source in each case.

`editor_preferences` opens Settings Help, expands each of the six bundled-tool
references with native clicks and scrolling, requires the first and last option
text and unchanged source,
checks Help's Find routing, changes and restores indentation guides, highlighting uses of local definitions and word wrapping, opens the
custom highlight section, and verifies that source text is unchanged. It also runs
the focused `typing_particles` checks in an isolated scratch tab. Particle inspection
reports every keyboard action's independent particle/shake/flash/glow settings,
the last emitted particle style, live counts by the style stored at birth, and
cumulative bursts by editor action. The real Settings controls must change only
the chosen action; Copy's Railgun emission, for example, must not inherit Typing's Plasma choice. Each input must increment
exactly its own action count once; Copy is checked even though source does not
change. Clipboard effects are observed immediately after the real key/menu event,
before waiting for the clipboard receipt, so a slow receipt cannot hide the finite
animation. Navigation, Settings input and no-op commands must leave all source
bursts quiet. The native journey waits for bursts to expire before changing
Settings, so it does not depend on completing a window roundtrip within the 640 ms
particle lifetime. Mixed live bursts retaining their original styles are covered
by deterministic state/GPU tests. Nonparticle feedback has separate cause counters,
active-effect labels and bounded render amplitudes. The journey begins read-only
observation before posting a native key so the short Flash cannot expire during
the driver's key-up delay. With particle generation Off, Shake/Flash/Glow on three different keyboard actions
must render their own feedback once without changing particle counters or GPU work;
all three then expire without extra input. After the individual-Off check, every
feedback kind is configured again for foreign-focus and master-disabled negatives.
Deterministic editor tests additionally cover both source and editable diff views.
Use `--capture-review` to retain fresh
Help/settings/editor viewport framebuffers.
The `controls` journey also rejects an oversized short toolbar tooltip and, when
capturing, focuses that tooltip's native viewport before the screenshot shortcut.

### Observer-free effects pacing

`effects_pacing` is a focused performance lane, separate from `typing_particles`
interaction coverage and the aggregate `all` run. It uses saved ~250 KB plain text
and ~240 KB Typst source with 400 definitions, Low Explosion effects, and a small
live Tinymist preview. Real Settings JSON edits and a restored clipboard receipt
verify the preference; native `preview_zoom_overlay.enabled` additionally verifies
its application to the Typst preview. Plain text has no native preview.

For each document it measures one first and six warmed Typing bursts, followed
by the same Copy sequence on unchanged source. Each native action is followed by
0.9 seconds with **no snapshots, screenshots or application requests**, then one
observation. This matters because normal inspection explicitly requests repaints.
The runner alone enables `TIPTOPTYP_UI_TEST_FX_TIMING=1` for this lane; the
`desktop-ui-tests` build retains at most 256 in-memory GPU callback samples.
Sequence continuity rejects lost new samples rather than discarding slow bursts.

`effects-pacing.json` retains the actual build/backend/theme, fixture hashes,
source sizes, per-burst samples, and callback intervals split at shader age
320 ms. The animation and callback clocks must retain a constant offset within
1 ms: both sample the same monotonic instant, with f32 conversion allowed. This
is a clock-consistency assertion, **not a frame-rate threshold**. Callback cadence
is not GPU execution time, compositor presentation or input-to-pixel latency.
Typing emits 24 particles and Copy 12; Copy also avoids source edits.

To diagnose snapshot overhead with the same preserved optimized binary:

```sh
python3 scripts/test-desktop-ui.py --journey effects_pacing --release --executable /absolute/preserved-app --effects-preview-snapshots on
python3 scripts/test-desktop-ui.py --journey effects_pacing --release --executable /absolute/preserved-app --effects-preview-snapshots off
```

The option defaults to `on`; `off` is accepted only for `effects_pacing`. Each run
has fresh preferences/workspace and separate evidence. Preserve the binary's
original optimized build receipt; `--executable` cannot establish its provenance.
Do not run builds, CPU sampling or another GUI workload during a cadence run.
Use a separate run for CPU-stack attribution. See the
[recorded pacing and snapshot-control results](performance.md#native-effects-pacing-19-october-2026).

### Native TeX editing

The `tex_editing`, `tex_intelligence`, `tex_save`, `tex_preview_scroll`, `harper_math_prose` and `harper_settings` journeys run individually, together with `--journey tex`,
or as part of `all`, against named files. Initial settings are changed through the real JSON editor and restored after
the journey. `harper_settings` adds an unknown word through its actual Problems row, then removes, re-adds and removes it in Grammar & spelling Settings.
It checks that name filtering still reports sentence-initial `Misspelld`, applies one real grammar correction and undoes it, then fixes both a repeated word and an incorrect article together and restores both with one Undo.
Problem actions are resolved from fresh Harper provider/source locations rather than assuming provider order, and every change requires a completed real Harper result.
Optional review captures show the main viewport with the actual dictionary and fix buttons visible. They do not inject diagnostics, completion responses or editor
handlers. The intelligence journey requires working pinned TexLab and Badness;
Harper runs normally in its background worker. The Typst fixture also keeps clean sentences continuous through `#emph`, `#strong` and `#text` bodies, then checks a repetition crossing an `#emph` boundary through real typing. Both math-prose fixtures include Barbato/Romito at the beginning of a sentence and repeated straight/curly possessives in ordinary prose; none may produce spelling diagnostics. Its completion fixture includes
a full document and a locally defined command, so it does not require external
package completion databases. Read-only observations include provider readiness,
diagnostic counts/current revision and fingerprints, never diagnostic text.

`tex_editing` first opens a separate named editor fixture with compilation paused.
It requires the actual cached TeX syntax and observes the effective rainbow
preference. Native typing creates a brace pair and checks its matching ranges in
Unicode scalar positions; typing its closer must move the caret without changing
the revision, and Backspace removes the empty pair as one edit. Undo/Redo and
inline-to-display dollar-pair creation preserve exact source fingerprints. Real
fold headers come from a section, a command definition and an environment. The
fold shortcut is repeated with stable-frame checks, and palette collapse/expand
must affect those same headers. Sticky-context controls are exercised through
both shortcut and palette. A native context menu offers the URL action at a TeX
link and is dismissed. The fixture restores preferences, compilation pause,
source/caret, layout and pinned preview; an identical-byte Save restores the
private original fixture's file history. With `--capture-review`, the live
brace-pair state is captured for separate syntax/rainbow/highlight inspection.

The project fixture writes a minimal real `.bib` file, declares its bibliography
and style in the TeX source, and requires both the included `.tex` and database
identities in the completed index. It temporarily maximizes Subfiles, clicks the
observed bibliography row, verifies the opened database's bytes and clean tab,
then closes it. Closing can select the adjacent pinned master; the journey
explicitly selects the original source tab before checking its source, caret,
dirty state and preview ownership. It restores the prior Explorer section layout
and verifies every fixture's disk contents. Magic-root chains and unsaved parent
bibliography declarations also have deterministic worker regressions.

These are interaction checks, not typing-latency benchmarks or PDF rendering
proof. TeX formatting, SyncTeX navigation and mixed Typst/TeX preview transitions
remain separate coverage gaps.

The `tables` journey additionally checks real Typst variable-cell samples and
TeX macro samples, attempts to type into their read-only cells, edits a literal
neighbour, and verifies that Apply preserves the original variable expressions.
Sample fingerprints come from the actual configured compiler result.

The separate `arxiv_tables` journey uses the unchanged table environments and
attribution in `tests/fixtures/arxiv-tables/provenance.json`. It opens only copies
inside the private journey directory. The SciPy roadmap and optimizer comparison
exercise grid editing around real rules, macro cells, wrapped lines and omitted
trailing cells; the Platonic metrics excerpt exercises grid editing with spans,
row formatting and citation wrappers. Platonic editing types only the projected
cell body, keeping its original group and spacing declarations outside the field;
exact full-file checks still require those wrappers to survive. Their exact
16×2, 13×14 and 10×6 grid shapes
are checked before editing. Offscreen cells are revealed with bounded native
horizontal-wheel input; stale targets and clipped slivers cannot stand in for a
usable cell, and three advancing child frames with stable positions precede the
click. Each draft is cancelled once, then applied and undone. An additional SciPy
optimizer pass requires its last-column version cell to begin offscreen, reveals
it with actual right-wheel input, changes only `1.0` to `1.1`, and checks exact
whole-file Apply and Undo. Exact full-file fingerprints prove that an edit changes only the chosen
literal and preserves the rest of the excerpt. The fixture contracts also verify
the attributed table hashes. This lane can run without the larger synthetic
`tables` journey and does not require resolved bibliography or appendix references.

The `math_grids` journey opens private copies of
`scripts/fixtures/math-grid-editor.tex` and `.typ`. It checks six mathematical
grids: TeX `array`, `pmatrix` and `cases`, and Typst `mat`, `vec` and `cases`.
For each, the source context menu must offer the grid editor at a formula,
and its kind, dimensions and complete cell fingerprints must match. Ordinary
symbols, Greek names and fraction commands remain editable; they must not be
mistaken for computed prose cells or trigger compiler samples. Each draft is
cancelled once, then applied and undone. The draft fingerprint checks the raw
formula without added math delimiters, quotations or content wrappers; exact
whole-file checks also retain alignment options, matrix delimiters, whitespace,
imports and surrounding equations. The Typst matrix also grows from two to three
rows through its native row-count control; the new zero cells and complete
structural source edit are checked before one exact Undo. Optional fresh child framebuffers can be
inspected separately. The TeX fixture includes more matrix and alignment forms
for manual inspection beyond the six native cases.

The compact-grid cases first require the native Table editor to own focus,
resize it to its 620×420-point minimum, and observe three stable native size
samples within a small titlebar tolerance while the parent sizes stay unchanged.
They then edit a long cell and its neighbour without changing the source, require a 36-point row
pitch, and scroll a 36-row grid using native wheel input. Fresh `table.grid`
scroll geometry and Apply/Cancel hit rectangles must share the current child
frame; the footer must remain fixed and outside the grid during scrolling.
Cancel preserves the exact source; Apply and one Undo restore the exact fixture.
TeX keeps Tab for source indentation, while Typst's grid Tab navigation is checked.

The same journey proves unsupported detection with a whole-generated Typst table
and TeX `*{\colcount}{l}` columns. It requires three advancing frames from a newly opened
source context menu, after verifying the exact fixture source and intended caret
character offset. It rejects a current **Edit Table…** item even if disabled, and
ignores stale targets from older menus. Dismissing the menu must preserve the
complete document. Every opened workbench must expose a current grid and footer,
with no source-editor controls in that child frame.

The table journey also opens tabularray and siunitx tables, verifies actual
compiler samples, attempts to alter locked macro cells, edits their literal
neighbours and checks that package options survive Apply/undo. It also starts with a missing siunitx import, verifies that Cancel leaves the preamble unchanged, checks automatic import insertion on Apply, restores both changes with one Undo/Redo, and reapplies without adding duplicate imports.

The completion journey also requests installed fonts in a real Typst `text(font:)` argument, waits for the private name atlas to finish, captures the list when requested, and accepts the selected family without modifying the quote boundaries. Font rows show only the family name in that font.

### Directional window backgrounds

`window_background.blur_fade` and `window_background.transparency_fade` are independent
JSON options: `none`, `left`, `right`, `up`, or `down`. The Appearance dropdowns show
`none` as **Uniform**. The chosen edge uses the configured End value; the opposite edge uses Start.
`window_background.blur_radius` and `window_background.blur_end_radius` set blur
endpoints from 0 to 50. `window_background.opacity_percent` and
`window_background.opacity_end_percent` set opacity endpoints from 0 to 100;
100 is opaque, and 0 is fully transparent. Start and End may increase, decrease,
or match. Uniform uses Start everywhere. Defaults retain the original 8→0 blur
and 80→100 opacity fades. Fullscreen uses an opaque background with both effects
off, preserving the saved directions and endpoints.
The `background_fades` journey checks native controller acceptance and UI routing;
its optional fresh framebuffer captures still require inspection and do not
establish the composed desktop blur appearance by themselves.

The native preflight reports the persisted macOS scroll-to-zoom preference when
available. `cursor_wheel_zoom` reports its check as unavailable before posting
Control-scroll when that OS feature is enabled; it never changes the preference.
The `partial_dividers` journey retains independent drag coverage, while the
owned-WebView probe exercises native pinch phases and source anchors without
system-reserved global input. An unavailable wheel check is never a passing one.

### Optional selected-text Liquid grammar

Liquid downloads and prepares its optional files automatically on the first selected-text check.
The app runs a native ONNX Runtime helper on Intel (macOS 12+) and Apple Silicon (macOS 14+); Python is not required.
Then run the model-dependent lane explicitly:

```sh
python3 scripts/test-desktop-ui.py --journey liquid_selection \
  --liquid-model-dir "$HOME/Library/Application Support/dev.tiptoptyp.editor/liquid" \
  --capture-review
```

For only the long-selection streaming checks, use `--journey liquid_streaming` with the same model folder. The full `liquid_selection` lane retains its four short language/style cases plus both streaming cases. Logical prose-line selection uses native document EOF and trims the known outside suffix; it does not depend on the visual row end under word wrap.

The supplied folder is a read-only artifact reference: it must contain
`onnxruntime/lfm25-encoder-350m-onnxruntime-v1/manifest.json`, `liquid.onnx`, the current Mac runtime, and
`tokenizer.json` from the current native model. The journey selects a fresh,
initially absent cache inside its disposable directory through Settings JSON.
Its first Typst request must automatically prepare the files and complete
inference, with no setup button. It records the prepared
manifest digest, declared asset hashes and sizes. These must match the reference.
The app must use its compiled, pinned download catalog; neither bundled model
resources nor a development `toolchain/liquid` directory supplies a fallback.
This first-use lane needs network access to the published optional assets and
allows up to 15 minutes for download/preparation. No external cache is modified
and no Python runtime is created. The remaining Typst/TeX and diff-style
matrix reuses the newly installed model. Two additional cases select a single
wrapped paragraph containing 180 unchanged sentences, an early known grammar
error, and protected math. They require an actual unfinished multi-chunk review
with visible corrections and a fresh disabled Apply button, using model-measured
chunk/token progress rather than estimating tokens from text length. The final
Apply and one Undo must preserve math, wrappers, and all outside text.

This lane is excluded from `all`; its lightweight failure-detector contracts
still run in ordinary CI. It changes preferences through the real JSON editor,
uses disposable named files, and restores its settings. Framebuffers are
separately inspected evidence, not proof of native child-view composition.

## LaTeXdiff

```sh
python3 scripts/test-desktop-ui.py --journey latexdiff --release
```

This opt-in journey requires working `latexdiff`, `latexmk` and `pdflatex` on PATH
or in MacTeX. A missing tool is a failed/unavailable interaction check, never a
skip or pass. It explicitly selects pdfLaTeX and PDFium through the real Settings
JSON editor in its disposable profile. **Create LaTeX Diff** opens from the real
command palette, with Older file, Newer file, Output file, options and Create on
one form. Native controls must be fresh and focused, and path/options fingerprints
must match the inspection state; multi-page navigation and its old inspection
field cannot pass. Private fixtures have spaces in their names and changed prose
and math.

The journey checks Cmd+W ownership, an attempted output/input collision and
recovery on the same page with a fresh output path plus `--math-markup=1`. It
reads the generated source and requires additions/deletions in the document body,
so preamble macro definitions alone cannot pass. Creating the result must close
the form, expose the complete exact source in a new pinned TeX tab, visibly report
creation/compilation, and save its adjacent PDF without another confirmation.
A matching current **Saved** receipt, PDFium requested and effective readiness,
and a fresh bounded PDF with a pdfTeX producer are all required. Neither original
input nor the prior editor buffer may change; closing the result must restore its
previous tab owner and exact source.

A second run temporarily chooses a private sleeping executable through the real
Settings JSON editor. After its PID receipt and busy state are observed, Cancel
must stop/reap that process without writing either source or PDF output. The form
closes, and the executable, compiler and renderer settings return to their initial
values in the disposable profile. The test never edits the user's settings or
runs a configured shell against a real document. `--capture-review` additionally
saves a fresh form framebuffer for separate pixel inspection; the semantic/native
journey does not itself claim visual verification.

## Local diagnostic-fix review

`--journey diagnostic_fix_setup` checks Settings discoverability and the explicit
foundation-model download without requiring a prepared model. It begins with a
fresh profile, verifies Harper off and LTeX+ on, reads the six comment markers
through their real fields, searches for Liquid fix suggestions, starts its real
resource worker and cancels it promptly. It requires the busy controls and a
terminal cancellation, checks that no complete model was published and compares
the complete applied preferences before and after. Source ownership and original
preferences must be restored. This focused check initiates a bounded real network
download, is excluded from `all`, and does not claim model inference coverage.

`--journey diagnostic_fix --diagnostic-fix-model-dir /absolute/prepared/liquid-cache`
is an opt-in real-model check, excluded from `all`. The reference folder contains
the prepared `foundation/lfm3-1.7b-q4-k-m` model and current-architecture runtime.
The runner reads it without modification and copies regular files into the
disposable journey cache. It rejects symlinks and writable aliases. The app then
verifies its compiled asset pins, loads the real model and performs inference;
the journey does not inject a proposal or a diagnostic. Download/setup integrity
and cancellation have separate deterministic coverage, so this interaction check
does not redownload the model.

The journey opens a disposable Typst source containing a real compiler error,
matches the live Problems row by line and diagnostic-message fingerprint, then
right-clicks **Suggest fix** in Problems for Unified review and on the actual
source line for Side by Side review. In both styles it checks the exact
complete target line before and after, unchanged source before Accept and after
Cancel, modal Undo ownership, one-step Undo after Accept, preserved source
outside the line, and the original tab/path. The source file is not autosaved.
This native interaction evidence is separate from framebuffer or composed-window
visual verification. Missing models, inference errors or unavailable macOS input
permissions fail the check; they never become a simulated pass.

## Local TeX documentation

`--journey tex_documentation` requires executable Texdoc on an absolute PATH
entry or at MacTeX’s stable `/Library/TeX/texbin` link, plus the installed amsmath
PDF manual. Missing tools/manuals are unavailable or failed checks, never a pass.
The journey opens TeX Documentation from the command palette while editing a
Typst fixture, types into its real search field, checks Escape and Cmd+W ownership,
submits with Enter, and opens an actual local Texdoc result. It verifies that the
manual has its own tab and that the paper retains its designated preview; closing
the manual restores the unchanged source. It does not launch a browser or download
manuals. This optional journey is excluded from `all`. Native interaction evidence
is separate from framebuffer or composed-window visual verification.

## Citation import review

`--journey citation_import` uses a synthetic DOI, a two-paper search fixture and
a BibTeX file in the runner’s private directory. The `desktop-ui-tests` build
recognizes the exact fixture query and DOI. The entry passes through the regular
BibTeX parser and DOI verification on the lookup worker. The journey opens the
palette and types a DOI draft. While Finder is foreground, the exact citation
window leaves WindowServer's on-screen list. Returning to tiptoptyp restores the
same native window, draft and query focus. The journey then verifies the DOI
lookup, opens a local BibTeX export in the native file picker and checks Cmd+W
ownership. It selects real source text, submits
a paper search and picks the second ranked result. Back preserves the results
and query. The journey switches from Publisher to zbMATH and checks the selected
paper and provenance in each review. From the results, it chooses a local RIS
file and verifies the converted BibTeX. It edits the key and BibTeX, confirms
Copy preserves the bibliography, then appends the entry and inserts the
citation. One Undo restores the selected source. The journey checks the actual
clipboard, unchanged export files, bibliography bytes and preview ownership
using offline fixtures. This focused journey is excluded from `all` and uses a
private temporary workspace.

### Bundled local LTeX+

`python3 scripts/test-desktop-ui.py --journey ltex` uses the bundled server and Java runtime (never a diagnostic mock), without requiring an external launcher. The runner restricts PATH and supplies invalid inherited Java paths so the real check must use the app's runtime. It verifies the effective Bundled mode, clicks Redownload LTeX+, observes the busy state and available Cancel control, waits for the architecture-specific pinned distribution to download and verify, and proves that source and applied preferences remain unchanged by reopening the complete validated Settings JSON. This explicit journey needs network access and downloads a pinned LTeX+ server archive and an architecture-specific Temurin JRE, totaling about 321 MB on Apple Silicon or 307 MB on Intel. The journey allows up to five minutes for both downloads to finish. It ensures the checker is enabled through Settings without blindly toggling an already enabled default, checks both TeX and Typst with mapped rules and correction suggestions, retains stale results during native source replacement, waits for the corrected clean response, checks that the original files were not written, then disables the provider to verify retirement and restores its original activation. This focused resource journey remains excluded from `all`. A development build needs the staged `toolchain/ltex` package; the packaged app uses its own resources.

Both modes also check a mathematical Typst template containing code, author string arguments, equations, eponyms and valid British spelling. Only deliberately inserted grammar errors may be reported, at their original positions with corrections. Replacing those errors must produce a stable clean result without saving the original file.

To check a custom server instead, pass `--ltex-executable /path/to/ltex-ls-plus/bin/ltex-ls-plus`. The journey selects Custom path through the real Settings controls; it preserves the inherited environment for that explicit override. A missing custom executable fails preflight. Resource cancellation and repeated-click suppression have deterministic Settings UI coverage. The custom-server journey skips the bundled resource redownload. `--capture-review` captures fresh expanded Grammar & spelling settings before and after resource recovery; inspect those PNGs separately from interaction results.

### Review a local save conflict

`python3 scripts/test-desktop-ui.py --journey save_conflict` edits a private
text fixture and writes a different version to disk before pressing Cmd+S.
It verifies the comparison choices, cancels with Escape, takes the disk
version, and edits a merge that combines nonoverlapping changes. The journey
checks editor ownership, dirty state, and exact on-disk bytes at every step.
It runs separately from the shared `all` session.
It also checks that a clean editor reloads a new disk change automatically.

### Restore document windows after Quit

`python3 scripts/test-desktop-ui.py --journey window_restore` opens two native
document windows, gives them different themes, and edits a disposable file
with autosave off. Cmd+Q and
Cancel preserve both windows and the draft. A second Cmd+Q and Discard complete the
quit. The runner relaunches the same test binary with its private settings
store and no file argument. It checks that both windows return, the selected
files and preview source are restored, and the discarded edit is absent.
One window inherits the workspace theme and the other restores its explicit
window theme after they exchange viewport IDs.

### Overleaf workspace sessions

`python3 scripts/test-desktop-ui.py --journey overleaf_session` uses a loopback
fixture and native input to create two real workspaces, save during an unexpected connection loss, verify one automatic upload, then switch and
reopen the selected base, confirm reconnect uploads one conflict-free saved
offline draft after merging nonoverlapping changes, cancel and
resolve an overlapping diff, and verify distinct synthetic logins in the same
origin/project. The resolved overlap requires an explicit Save. Returning to
the first workspace must reuse its original login.
The fixture observes only synthetic server session ordinals, never cookie values.
This journey performs no real Overleaf account or project writes.

### Git backups of an Overleaf working copy

`python3 scripts/test-desktop-ui.py --journey git_setup` connects a private local
HTTP project through the ordinary Overleaf workspace flow, switches to offline
mode and performs a real native Save before configuring Git. A separate local
bare repository receives only the first explicit Push. The journey checks the
real working repository and remote commit rather than relying on success text.
Private session metadata and source journals stay out of the commit through the
repository's local exclude file; the project's `.gitignore` is not changed.
Pull and Revert remain disabled for the managed Overleaf source, whose file
updates must continue through the Overleaf merge model.

Both the app and verification commands use a temporary empty global Git config,
disable system Git configuration and discard inherited Git overrides. No real
repository, global author settings, Git host or Overleaf account is modified.
The form's native child viewport and hit rectangles provide bounded geometry
evidence. `--capture-review` additionally retains its fresh framebuffer for
separate inspection; that image does not prove composed native window pixels.
The destructive-to-fixture setup/backup workflow is deliberately outside `all`.

### GitHub setup with a synthetic provider

`python3 scripts/test-desktop-ui.py --journey git_github` uses the same real
Overleaf offline Save and native Git controls, plus a private executable at
`github-helper/gh` under the existing desktop-test directory. Only a build with
`desktop-ui-tests` and the active inspection harness recognizes that fixture;
production does not accept a helper URL or authentication override.

The CLI double implements the exact production `auth status`, device sign-in,
public identity and repository API command schema. Its only service endpoint is
an authenticated localhost fixture. The native form displays the synthetic
device code; the existing clipboard watcher verifies Copy without exposing
clipboard contents and restores the user's previous clipboard. Open GitHub is
clicked and records its validated loopback destination while the test build
suppresses external navigation. The journey then explicitly simulates provider
approval. This establishes native app interaction and synthetic protocol
behavior; it does **not** establish real GitHub sign-in, browser approval or
system credential-store behavior.

The fixture API returns the same canonical `github.com` repository addresses as
production. Private Git configuration rewrites those addresses to actual local
bare repositories, and the app's test environment permits only the local file
transport: a broken rewrite fails before external Git networking. The first
commit is sent only after clicking Push. Account replacement,
cancelled creation acknowledgements, workspace departure and durable recovery
are separate checks: reopening restores the uncertain receipt, and explicit
Retry connection reads the known repository through GET without repeating POST. All inherited GitHub
token/configuration variables are removed, and both Git and the CLI use private
configuration folders. No real GitHub account, token, keychain entry or remote
Git service is read or changed. Git mutations stay inside the fixture; the
runner reads the source checkout only for build provenance.
