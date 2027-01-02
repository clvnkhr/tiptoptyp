# Drive tiptoptyp from the command line

Run `make -C blood` from the repository root. The resulting `blood/out/ttt` is
the same executable as `blood/out/tiptoptyp`. With no subcommand it opens
the regular editor. Use `--` before a file called `drive`, `commands` or `scenes`.
Use `--version` to see the editor and Blood versions separately. Dev and Preview
bundles also print the build ID shown in **Help → About tiptoptyp**.

```sh
blood/out/ttt --version
blood/out/ttt commands git
blood/out/ttt compile docs/ui-snapshots/theme-fixture.typ /tmp/ttt-sample.pdf
blood/out/ttt drive --pdfium docs/ui-snapshots/theme-fixture.typ <<'END'
wait preview
state
key cmd+shift+p
text Toggle Vim Mode
key enter
snapshot
quit
END
```

`commands [filter]` prints a JSON array of command names, shortcuts and IDs.
Import the editor’s build settings with `compile --data-dir DIR INPUT NEW-PDF`.
Use `compile INPUT NEW-PDF` for the default settings. Both forms refuse to
replace an existing path. Supply only trusted profiles because an imported
profile can specify custom executable paths and arguments.
Use `drive [--interactive | --pdfium | --partial] [file or folder]` for an
interactive session or a pipeline. Startup uses an in-memory profile unless
you supply `--data-dir DIR`. Automatic source saves are disabled in this mode
unless you pass `--autosave`. Explicit saves and other file operations affect
the files you open. Use a disposable project for destructive tests.

## Session control

Send a command on each line of stdin. A JSON array is also accepted, so a line
such as `["text","One\nTwo"]` can contain multiple paragraphs or literal spaces.
Each request accepts up to 4 MiB. The next line on stdout is a JSON object
with `ok` and, on failure, `error`. stderr carries diagnostic output. A successful
reply for a key or menu command acknowledges dispatch. Follow it with `state`,
`windows`, `source` or `wait` to check the result. For example, this edits a
new document and saves it to a new path.

```sh
blood/out/ttt drive --pdfium <<'END'
command file.new
["text","= A small example\n\nHello, editor."]
save-as /tmp/ttt-example.typ
wait save 10000
state
wait preview 15000
snapshot
quit
END
```

| Command | Effect |
| --- | --- |
| `help`, `commands` | List driver operations or effective menu commands |
| `open PATH`, `save`, `save-as PATH` | Open a document or workspace, start a save or choose a destination |
| `saving`, `command file.cancel_save` | Read the window’s pending write count and the active document’s owner and ticket (zero when idle). Cancel the active write before replacement starts |
| `wait save [ms]` | Wait for outstanding writes in this window. `saved` tells whether the originally selected document matches the disk baseline. A newer edit keeps it false. Use `wait format` or `wait autofix` for follow-up work |
| `find` | Read the query, replacement, regex, case, disclosure state and match count. Use `button find.toggle` to reveal or collapse Replace without starting another search |
| `command ID` | Invoke an installed menu item, for example `command editor.toggle_vim_mode` |
| `key cmd+shift+p` | Dispatch one local keyboard shortcut. Use `ctrl`, `alt`, `shift`, `cmd`, a letter, `enter`, `tab`, `esc` or an arrow name |
| `text TEXT` | Insert committed text through the focused responder |
| `select START LENGTH` | Select a range in UTF-16 units in the focused native text view |
| `status` | Report bottom message bounds, floating rows, opacity and timer activity. In Recent status, report the selected full message, timestamp, input label and detail scroll position |
| `history` | Inspect the open Undo History graph’s parents, current node, visible rows, lane count and comparison. The `labels` mode is `full`, `caption` or `hover`. The `notes` count and optional `hint` geometry expose the layout without including excerpts. Try `hover X Y` on `undo.2` or `undo.note.2`. The `archive` field reports `loading` and the number of `saving` jobs. Use `button Undo History`, `button undo.2` or `context X Y` on a node followed by `button context.undo.compare` |
| `versions` | Inspect the docked comparison opened by `command file.revert_to`. Read selected rows, digests, hunk count and PDF side. Use `button versions.select.older`, `button versions.choice.older.0`, `button versions.older.pdf` or the `newer` equivalents. The restore buttons write the file. `button versions.close` leaves it alone |
| `latexdiff` | Read the open comparison draft. Use `focus latexdiff.older`, `focus latexdiff.newer`, `focus latexdiff.output`, `focus latexdiff.options.arguments` and `button latexdiff.generate` |
| `citation` | Inspect the current import phase, editable fields, provider, and completion result. In isolated sessions use downloaded files or pasted metadata. Use `focus citation.key`, `focus citation.bibtex`, `button citation.copy` and `button citation.import` in review |
| `definition`, `drag X Y X2 Y2` | Read the draft command and its UTF-16 selection, or drag across the definition field in dialog coordinates |
| `paste TEXT`, `clipboard` | Paste or inspect text held in this process only |
| `controls` | List the visible Blood UI controls with their identifiers, labels, center points and dimensions |
| `window inspect [ID]` | Read one document window's focus, editor owner, preview mode and surface, parking phase, retained panes and counts of pane rebuilds, retained frames and terminal uploads. The window ID comes from `state` or `window inspect` |
| `window deactivate`, `window activate [ID]` | Dispatch focus loss and return through the hidden Blood UI input path. Activation can switch between open document windows |
| `groups` | Inspect the split tree, tab owners and visible panes. Each pane reports its header and body in window points, UTF-16 selection, scroll, revision, hint and error counts. `dragging` and `moving` distinguish a held tab from a settling animation. |
| `state`, `windows` | Inspect active tabs, selection, renderer, panel and dialogs. `chrome.status` carries the history message, `chrome.mark` the icon state and `chrome.caption` the footer text. `chrome.pdf` reports the output owner, last saved revision, pending flag and output state |
| `button build.compile` | Save the preview source’s PDF, then `wait export`. Uses the same action as Command-R in every mode |
| `button build.options` | Open the attached menu. Use `button menu.item.build.refresh_preview` to update only the private preview |
| `command build.refresh_preview` | Request a single private render directly, even while automatic updates are paused. Follow it with `wait preview` |
| `command view.packages`, `packages` | Open the package page and inspect its query, filter, visible package names, selection, loading status, request number and pending removal |
| `window activate settings` | Return to the current window’s existing Settings draft through the hidden host focus event |
| `shortcuts` | Inspect effective application and contextual shortcuts, the active recording and validation in Settings |
| `services`, `button services.refresh` | Read the active Service status page, tool origins, selected program paths, bundled versions, availability and capture receipts. Refresh resolves the same commands again without launching them. |
| `button services.capture.main`, `button services.capture.settings`, `button services.capture.both` | Write only the requested viewports. `button services.copies` copies the latest successful paths. |
| `reference`, `button tool.reference`, `button reference.back` | Inspect the active offline guide, open it from a tool command or return to the same draft |
| `button reference.next`, `key tab`, `key cmd+c` | Switch guides in a compact window, select the next example and copy its exact text to the isolated clipboard |
| `tool` | Inspect the command page, focused field, mode, validation and save state without printing the arguments or environment |
| `button tool.arguments`, `button tool.directory`, `button tool.environment` | Focus a command field. Choose `button Custom path` to enter a program |
| `button tool.reset`, `button tool.apply`, `button tool.back` | Reset just the command, apply a valid draft, or return to Settings |
| `setting TARGET` | Reveal one of the 90 [Settings destinations](../docs/blood-parity-inventory.md#settings-search-destinations) without editing its value. For example, `setting interface_scale`. |
| `downloads` | Inspect the Downloaded resources page, current generation, file sizes, confirmation and refresh state. Open with `setting downloads` then `key return`. |
| `button downloads.refresh`, `button downloads.packages` | Rescan helpers or switch to the Installed package filter. The drive session uses the disposable profile for its helper inventory. |
| `settings` | Inspect the focused Settings category, query, selected result and `selectedKey`, responder and JSON validation and save state. The `profiles` map reports Normal, Verbose or Custom for the diagnostic presets. The report omits the draft text |
| `button settings.json`, `button settings.json.reload`, `button settings.json.save` | Switch between form and JSON, reload the applied settings or save a valid draft. Command-F searches the current mode |
| `button settings.comments.both.off` | Select a marker field. Use `both`, `formatting` or `diagnostics` and `off` or `on`. `button settings.comments.reset` restores defaults |
| `button settings.markdown.preamble` | Focus the multiline Typst field after searching for Markdown preamble in Settings. Use `button settings.markdown.reset` to restore the default |
| `source`, `display` | Read canonical source and revision or the visible editor text with fold markers. Incomplete miTeX input has only a display value |
| `topics` | List matching topics in Help & Tips. Use `button help.edit.undo` to open its shortcut editor |
| `mitex` | Inspect availability, active mode, pinned version, conversion result and canonical selection in UTF-8 bytes |
| `syntax` | Read the selected Typst role, appearance, saved values and validity of the active property draft in Settings |
| `editor` | Read the document language, display grammar (`syntax`), parsed line count (`syntaxLines`), pending context scan (`syntaxPending`), pending sticky and orphan index refresh (`structurePending`), work-limit fallback (`syntaxLimited`), current matching pair, visible fold headers, collapsed markers, `scroll`, `lineHeight`, `cellWidth`, `gutter`, `proportional`, `stickyRows`, guides, rainbow settings and visible collaborator carets with their frame coordinates. Text positions are UTF-16 offsets |
| `button editor.sticky`, `button editor.sticky.N` | Jump to the innermost pinned line or an ancestor with one-based line number N. In `editor`, each sticky row includes its one-based `line`, zero-based visual `first` and `last`, UTF-16 `target`, unclipped `y`, visible top `clip` and visible `height`. Geometry is in points relative to the source pane |
| `window down TARGET X Y`, `window move TARGET X Y`, `window up TARGET X Y` | Drag via separate Blood UI host events. Inspect the projected tab order before release with `controls` or `snapshot` |
| `window click TARGET X Y [right\|middle\|ctrl]` | Post a button press and release to the private Blood UI host for `editor`, `settings`, `table` or `preview` |
| `window wheel TARGET X Y DX DY [N]` | Post 1 to 32 simultaneous precision samples in viewport points to an isolated Blood window. The host retains the location, phase and total distance. Positive Y scrolls down. |
| `window key TARGET CHORD` | Post a key to the named host, even while a modal form has focus |
| `window repeat TARGET CHORD [N]` | Post 1 to 32 native Blood key repeats to a private host. Each event goes through focus, shortcut, selection and menu handling |
| `latency [begin / end]` | Start a fresh sample, read up to 128 input frames or clear timing data. Only available in private drive windows |
| `context [X Y]` | Open the editor menu at the caret or Control-click the specified point in the editor, preview or Explorer. Use `controls`, `button`, arrow keys and Escape |
| `links`, `links asset`, `preview-window links` | Inspect the preview link target, load state and relative page viewport. For a standalone PDF, `links` inspects the reader. Use `links asset` beside a compiled preview and hover `asset.link.page` or `asset.link.citation`. The reader exposes `asset.link.viewer`, `asset.link.jump` and `asset.link.destination`. Hover the visible page once to request Tinymist’s index. Hover `preview.link.page`, `preview.link.citation` or `preview.link.url`. Use the `label` or `bibliography` control to enter source, `destination` for the page, or inspect the literal `address` hint |
| `cues` | Check whether source and preview cues are waiting or live, their center in window coordinates, drawn frames, options and pending timer |
| `click X Y cmd`, `preview-window click X Y cmd` | Command-click in the editor or preview. Two nearby clicks drive the double-click gesture |
| `preview-window ime`, `preview-window preedit TEXT BYTES`, `preview-window commit TEXT` | Inspect the detached field's candidate position and selection, mark text with a UTF-8 caret offset and commit a replacement |
| `preview-window menu` | Inspect the detached preview’s context menu or read `null` after dismissal |
| `preview-window context X Y` | Open the detached preview menu. Choose `preview-window button context.preview.reveal_source` or dismiss with Escape |
| `wheel DX DY [X Y [cmd\|ctrl\|notch]]` | Scroll at the point or in the active editor or preview. Hold Command or Control to zoom at the point. `notch` drives the discrete wheel animation |
| `geometry`, `geometry asset`, `preview-window geometry` | Read the displayed source revision, mapped page point, automatic navigation flag, visible page rectangles relative to the viewport in points, scale, scroll, held divider and zoom state, pending requests, texture admissions, feedback counts, Tinymist source density in ppi and the number of higher-resolution exports accepted for this edition |
| `preedit TEXT [BYTE]`, `commit TEXT`, `ime` | Set marked text and its UTF-8 clause offset, commit it, or inspect composition state and candidate placement. In Find, the command palette, Explorer filters, Problems and Activity, `selection` holds the UTF-16 start and end of the original replacement range. `x` follows the provisional caret |
| `terminal` | Read the active pane's visible grid, shell state, dimensions and search results |
| `await TEXT [ms]` | Wait for visible terminal output. Send a JSON array when the expected text contains spaces |
| `completion` | Read the selection, count, first visible index, bounds and visible rows. Each row reports its label, detail, kind, Unicode symbol and whether a font sample loaded. A closed list returns null |
| `key ctrl+space` | Request inline suggestions. Inspect `controls` for `completion.item.0` and use `key tab` or `button completion.item.0` to accept it |
| `image` | Inspect the image tab’s effective appearance, fit mode and first four straight RGBA pixels in drive mode |
| `preview-window state`, `preview-window controls` | Inspect the detached preview and its own control bounds |
| `finder PATH ...` | Pass an Open With batch of absolute local URLs to the isolated app. A single pristine editor can take the first path. Remaining paths each get a new window. |
| `drag-files X Y`, `drag-files cancel` | Preview an external drop target or clear it. The reply includes `accepted` for a position. |
| `drop-files X Y PATH ...` | Drop absolute paths on the editor to open tabs or on Files to copy into that folder. Pass JSON arguments for names with spaces. |
| `imports` | Read the current window’s import ticket and phase (`checking`, `copying` or `idle`). A zero ticket means idle. Escape stops pending copies and leaves files already copied. |
| `pointer down X Y`, `pointer move X Y`, `pointer up X Y` | Hold and release a local drag across rendered frames |
| `preview-window key CHORD`, `preview-window text TEXT`, `preview-window pointer PHASE X Y` | Drive the detached preview’s own responder, including Find and the draggable header |
| `preview-window button NAME`, `preview-window click X Y` | Use a control or follow a link in the detached window |
| `preview-window resize W H`, `preview-window wheel DX DY`, `preview-window snapshot`, `preview-window close` | Exercise the detached viewport and dock it again |
| `memory` | Take a one-time physical memory sample of this editor and its descendants across all windows. Returns local time `at`, `total_bytes`, `processes`, `partial` and `groups` sorted by descending bytes. Each group has `name`, `bytes` and `processes`. Partial samples can occur when processes exit, access fails or the 128-process limit is reached. No PID, arguments or file names are exposed |
| `panel` | Inspect the visible Problems or Activity list with its filters, counts, original `rows` and filtered `lines`. `memory` is the current Activity snapshot or `null`. Use `button activity.memory`, `button memory.refresh` and `button memory.close` to control that row independently of the `memory` command. A line with a `heading` represents a group. A result's `index` refers to its original row |
| `problems` | List diagnostics and compiler output. Open `view.problems` and use `button problem.0` to jump to the first current finding |
| `key cmd+f`, `button filter.source`, `button context.LTeX+` | Search or filter the current panel. Use `filter.type`, `filter.category`, `filter.group`, `filter.fold` and `filter.clear` for severity or state, rule, grouping, collapse and reset |
| `wait preview [ms]` | Wait for a current painted page. While paused, a stale preview needs an explicit refresh. The wait itself leaves automatic updates paused |
| `wait autofix [ms]` | Read the current fix count, completion state, save result and any provider error |
| `wait bibliography [ms]` | Wait for the current BibTeX check, then read `enabled` and the Problems pane `issues` |
| `wait format [ms]` | Wait for formatting and inspect provider, completion state, whether source changed, whether it was saved and any error |
| `overleaf` | Read the active connection state, pending saves, conflicts, collaborators and whether the window is following one. Inside the connection dialog, inspect the proposed form. In a folder comparison, read its phase, ticket, selected index, answers, preview availability and readiness. The window state includes `chrome.locked` and the current `chrome.rejection` warning |
| `wait overleaf [ms]` | Wait for earlier requests to reach the worker and for a connected project to finish downloading and saving. Offline and sign-in states also return. Check `phase`, `message`, `conflicts`, `queued` and `file_changes`. A `proposal` identifies the queued request that needs attention |
| `wait git [ms]` | Wait for the current Git selection and read its branch, changed paths, zero-based hunk ranges and any Git error |
| `wait export [ms]` | Wait for a successful explicit export of the current revision of the PDF source. This follows the pinned manuscript even when an image is active |
| `focus ID`, `button TITLE` | Focus a named control or click a button by identifier or title |
| `hover X Y` | Move the private pointer in the viewport and read the connection status hint. The system pointer stays where it is |
| `click X Y` | Hit-test a button or field in content points from the top left. Use `click X Y shift` to extend the selection in Find, or `drag X Y X2 Y2` for a selection in either direction |
| `command view.split_right`, `command view.split_down`, `command view.join_editors` | Split or join source editors. Use `key f7` to switch groups. `controls` includes `group.tab.GROUP.OWNER`, `group.tabs.GROUP`, `group.pin.GROUP.OWNER` and `group.close.GROUP.OWNER`. For a copy, use `pointer down X Y`, `pointer move X2 Y2 alt`, then `pointer up X2 Y2 alt`. |
| `click X Y middle` | Close a tab by middle-clicking its title. Double-clicking a title renames the file or opens Save As. Use `wheel` over a title to move through hidden tabs and `pointer down`, `pointer move`, `pointer up` to hold a drag near either end |
| `resize WIDTH HEIGHT` | Resize the current window in points |
| `appearance light\|dark\|system` | Simulate a system appearance change in this isolated driver process. Choose `system` to resume using the host appearance |
| `menu` | Inspect the dropdown on the focused surface, including its anchor, bounds, selection, scroll position, match count and request ticket. A closed menu returns `null` |
| `button encoding.open`, `button encoding.cancel` | Import the displayed copy or dismiss it. During legacy import, `menu` also returns `encoding` with validity, decoded byte count, scroll position and preview page. Select a visible encoding by label or use Up and Down. |
| `button menu.item.view.split` | Choose a visible row by value. Use `button view.layout` to open the menu first |
| `button form.choice.language` | Open the language dropdown in a snippet or template form. Escape leaves the draft intact |
| `button view.status_history` | Open Recent status above the status bar. Use `status` to inspect the selected message |
| `frame`, `preview-window frame` | Read size and scale, resolved palette, tint endpoints, glass and frost strengths and the number of items under the native window controls |
| `snapshot`, `preview-window snapshot` | Save the current Metal viewport with its original alpha under `.tiptoptyp/screenshots/blood` and return the path and frame metadata |
| `effects [step MS / run]` | Inspect live styles, refraction passes, feedback, bounded render counts and intervals. Step a private window’s effect clock or return to real time |
| `quit` | Request normal shutdown. Answer outstanding save dialogs using `button`. A pending save must succeed before shutdown can continue. New edits or document changes cancel that exit request |

Waits default to 30 seconds with a maximum of five minutes. Scripts should
check replies and the final process status. Ending input with unsaved changes
or an unanswered dialog exits with status 3. Use `quit` for normal shutdown.

Inline menus remain in the owning viewport. `windows` reports the
menu title on its owner. `state` reports the focus as `menu` while
`modal` stays false. Filter a long list with `text` to bring an item
into view. `key escape`, window deactivation and owner changes cancel
a pending choice. For repeatable navigation and terminal checks run
`python3 blood/tests/menus.py --binary blood/out/ttt --capture` and
repeat with `--interactive`.

Hover over `context.editor.convert_math` in a LaTeX formula with `hover X Y`
to expand the adjacent submenu. `menu` reports the child bounds and its
parent. Choose `button context.convert.align` to convert, or `key left` to return
without changing the text. Run
`python3 blood/tests/context.py --binary blood/out/ttt --capture` to compare
shortcut alignment and letter positions in consecutive Metal frames.

The `window click`, `window down`, `window move`, `window up` and `window key` commands exercise the host event
queue. For example, `window click editor 440 223 right` sends a secondary
button click. A modal dialog consumes its own input. Events sent behind
it expire when it closes. Run `make -C blood window-input` and
`python3 blood/tests/window_input.py --binary blood/out/ttt --capture`
to check this and the separate hidden macOS window test. It sends
button events to its own process with activation prohibited.
`frame.titleHits` reports the interactive title bar rectangles staged
for the platform, in logical points. The tab journey passes those
rectangles to a hidden standard window and checks both sides of a drag.
Presses starting on tabs stay in Blood until release. Presses in empty
space reach the system window handler.

### Run a desktop journey without the mouse

Use the [parity inventory](../docs/blood-parity-inventory.md) to select
a Rust journey by name. These commands run from the repository root.

```sh
python3 -B blood/tests/journeys.py --list
python3 -B blood/tests/journeys.py --plan tab_drag
python3 -B blood/tests/journeys.py git_setup explorer_files --check repository --capture
python3 -B blood/tests/journeys.py undo_history pdf_output status_notifications --capture
```

The runner expands names into their mapped Blood checks, removes duplicates
and runs each in a separate process. `--check` adds a Blood suite by its
filename stem. `--plan` prints the exact commands without opening the editor.
`--binary` selects a local editor build. The default is `blood/out/ttt`.
GitHub sign-in, citation providers and package refresh use the local test
executable `blood/out/ttt-fixtures`. The report records its hash separately.
For the full desktop selection, prepare the
[verification prerequisites](README.md#verify), then run

```sh
make -C blood all fixtures window-frame window-input
python3 -B blood/tests/journeys.py --all --capture
```

Each run creates a directory in `.tiptoptyp/blood`. Its `index.md` links
the journey names to the individual logs. `results.json` records the build
hashes, commands, durations and exit codes. A changed executable interrupts
the run. `--capture` retains viewport evidence for checks that support it.
A mode such as `interactive` describes the command arguments. See the
renderer assertions in the log for the actual backend.

`--all` selects the desktop names, including their **Native** checks.
Real account sign-in, foreground focus, physical printing and Finder gestures
remain separate. The runner lists checks that require a separate invocation.
It never runs the physical mouse test. Liquid journeys are deferred.

To check the PDF button across all eight document and engine combinations,
run the following separately. This requires the TeX drivers, a populated
Tectonic cache and Poppler's `pdftotext` and `pdfinfo`.

```sh
python3 -B blood/tests/pdf_output.py --binary blood/out/ttt --all-engines --capture
```

The check reads the generated PDF text and compiler signature. It verifies
that a manual preview refresh while paused preserves the previous PDF bytes
and modification time, then saves an unsaved revision with Cmd+R.

### Foreground tab drag

Hidden windows cannot reproduce macOS moving a visible window under
the pointer. For that check, the following separate, opt-in journey takes
the mouse briefly. Run it while the desktop is free. It requires permission
to post input and opens fresh copies of the editor with temporary profiles.

```sh
make -C blood mouse-tools
python3 -B blood/tests/tab_mouse.py --binary blood/out/ttt --use-mouse
```

Add `--interactive` for Tinymist or `--reverse` to drag left. The journey
checks the actual window
position throughout the gesture and the saved order, active file and
preview after quit. It covers the filename, eye, close button and empty
title bar. It records window bounds without capturing the desktop.

## Capture a named viewport

Run `ttt scenes` for the complete JSON list. From the repository root try

```sh
blood/out/ttt --ui-theme forest-dark --ui-snapshot-scene edit-menu --ui-screenshot-exit
blood/out/ttt --ui-theme ocean-light --ui-snapshot-scene icons --ui-screenshot-exit
blood/out/ttt --ui-theme forest-dark --ui-snapshot-scene unicode-completion --ui-screenshot-exit
blood/out/ttt --ui-theme ocean-light --ui-snapshot-scene font-completion --ui-screenshot-exit
blood/out/ttt --ui-theme ocean-light --ui-snapshot-scene settings-compiler --ui-screenshot-exit
blood/out/ttt --partial --ui-theme ocean-light --ui-snapshot-scene find-sticky-context --ui-screenshot-exit
blood/out/ttt --ui-theme forest-dark --ui-snapshot-scene tex-inline-math-menu --ui-screenshot-exit
```

Use `--ui-screenshot-exit` for an invisible run that prints one absolute PNG
path for every completed request and then quits. Without it, a launch
request leaves the last example open for inspection. `--no-ui-screenshot-exit`
undoes an earlier exit flag. Unknown scenes, invalid options and incompatible
requests fail before opening a window with exit code 2. A missing file,
unsuitable source, unavailable renderer or write failure exits with code 1.
The app uses fresh settings and disables autosave during a capture run.
It renders the selected Blood UI viewport offscreen and preserves alpha.
The macOS compositor, native traffic lights and desktop are outside the
viewport. To inspect the exact current state of a drive session use
`snapshot`, or `preview-window snapshot` for its detached preview.

The `icons` scene uses a 1400 × 900 point canvas with 48 pairs of
Blood UI symbols at 14 and 56 points. It loads the 32 and 128 pixel
production and development icons from the same resources as the app.
The scene inventory checks the position and ink of each symbol, including
the larger glyphs, and rejects duplicates or missing images.

With a supplied file, `font-completion` places the caret at the start of
the first quoted family in a `#set text` rule. `unicode-completion` uses
the first `#sym.` expression and waits for Tinymist to return glyphs. Both
require matching rows in the live window before saving a capture.
`function-tooltip` requests the signature for the first `text(` call from
Tinymist. `diagnostic-tooltip` opens Problems and shows the first located
Typst error. Both use the live editor. Without a path they use an example
document. An unsuitable source produces no image.

Use repeated `--ui-screenshot VIEW[:LABEL]` for named views, or repeated
`--ui-screenshot-step THEME,SCENE,INVERT,HUE` for a sequence of independent
scenes in one process. A step specifies its own theme, transforms and
target. Use ordinary theme and scene flags only outside a step sequence.

```sh
blood/out/ttt --ui-screenshot-exit --ui-screenshot main:source \
  --ui-screenshot settings:appearance --ui-screenshot workspace:chooser \
  --ui-screenshot-subdir screenshots/review --ui-screenshot-settle 3
blood/out/ttt --ui-screenshot-exit --ui-screenshot-latest \
  --ui-screenshot-step ocean-light,settings-tooltip,false,0 \
  --ui-screenshot-step forest-dark,editor-context-menu,false,0
```

Captures default to `.tiptoptyp/screenshots/blood` in the working directory.
The subdirectory flag selects a relative directory inside `.tiptoptyp`.
A normal filename includes milliseconds, a request number and the view label.
If two sessions choose the same filename, the second keeps its rendered
image and tries the next number. Each session reports its own final path.
Latest mode requires a named theme or step and replaces the corresponding
PNG under `.tiptoptyp/screenshots/blood/latest`, separate from the Rust gallery.
A later subdirectory flag switches back to timestamped files. Each request
settles for two frames by default. Choose 0 through 255 with
`--ui-screenshot-settle`. Set `--ui-theme-invert` or `--no-ui-theme-invert`
and an integer `--ui-theme-hue-shift` from −180 through 180. The theme
transform applies inversion first. Launch overrides stay out of the saved profile.

Use `--ui-screenshot-shortcut cmd+shift+f11` to replace the capture shortcut
for one run, or `off` to disable the shortcut. `--no-ui-screenshots` disables
manual and automatic capture, including driver snapshots. Re-enable it with
`--ui-screenshots` or a subsequent explicit request.

Environment defaults use the `TIPTOPTYP_UI_` prefix with
`SCREENSHOTS_ENABLED`, `SCREENSHOT_SUBDIR`, `SCREENSHOT_SETTLE_FRAMES`,
`SCREENSHOT_SHORTCUT`, `SCREENSHOTS` (comma-separated views),
`SCREENSHOT_LATEST`, `SCREENSHOT_EXIT`, `SNAPSHOT_SCENE`, `THEME`,
`THEME_INVERT` and `THEME_HUE_SHIFT`. Command-line options follow these defaults.

Without a path, document scenes use built-in examples. Pass a file or
folder to inspect your own content. `empty-workspace` expects no tabs.
`sticky-context` and `find-sticky-context` scroll by 7½ lines in the editor
and require a header that can pin. For sources shorter than 60 lines the
app uses a compact viewport. The TeX menu scenes hover over Convert to
at the first applicable equation. The table scenes require a compatible
table. `preview-window` uses the selected renderer, `preview-native-window`
chooses Tinymist and `pdfium-preview` chooses PDFium. Terminal scenes use
the built-in sample without spawning a shell. `terminal-icons` compares
private-use symbols in tight and spaced cells, ANSI weights and emoji.
Run `python3 -B blood/tests/terminal_icons.py --capture` to compare those
rows with text printed by a private shell.

`preview-controls` loads a PDFium document outline. `pdfium-reveal` captures
a jump on the first page mid-animation. `preview-compiling` shows the last
painted page with the in-progress status. `status-log` opens a fixed
four-entry history. `draw-symbol` sends two strokes to the handwriting
recognizer. `writing-checks` waits for a real Unicode warning and
`mitex-dollars` needs a file containing miTeX equations. These two scenes
include examples when run without a file. Use
`python3 -B blood/tests/scene_parity.py --only panels --capture` for
interactive comparisons.

The `rainbow-brackets` scene shows the editor alone and
`delimiter-match` places the caret in a nested pair. The
`bracket-settings` scene shows the switch and the four palette previews.
Run `python3 -B blood/tests/scene_parity.py --only brackets --capture`
to check the palette menu, changed ink, saved choices and live switch.

The `asset-preview`, `explorer-context-menu`, `explorer-drop` and
`explorer-maximized` scenes use a disposable project when no path is given.
For your own project, keep an image or PDF visible in Files for
`asset-preview`. The drag scene shows a proposed destination without
copying any files. `tabs-image` opens a real PNG beside the source preview.
`tabs-pdf` uses PDFium and opens a private copy of the compiled PDF.
Run `python3 -B blood/tests/scene_parity.py --only files --capture`
to compare the CLI scenes with the corresponding interactions.

During a name edit, `menu` exposes the anchored field and its request
ticket. Its query is the draft. Use `text`, `preedit`, `key enter` or
`key escape` just as for direct input. The `settings` response identifies
an active field with `settings.value.KEY` in `focus` and returns any
validation message in `issue`. The focused window remains Settings.

The `rename-inline` scene captures the in-place Files name editor.
The `save-dialog`, `overwrite-dialog`, `alert-dialog` and
`latexdiff` scenes render the real child window without submitting a form.
`encoding-import` runs the decoder against a built-in GB18030 sample and
captures the inline preview. These requests leave the supplied file alone.

`tests/scene_parity.py` opens the controls separately through the driver
and compares the resulting pixels, including alpha, with the named CLI
output. It checks menu bounds, hover, source scrolling, the match count
and the detached page and title bar. Run once with `--interactive` and
once without for the two preview engines.

## Typst package browser

The `packages` scene uses four built-in examples. In `drive --data-dir DIR`,
place manifests in `DIR/typst/packages/NAMESPACE/NAME/VERSION/typst.toml`
and `DIR/cache/typst/packages/NAMESPACE/NAME/VERSION/typst.toml`. Optionally
supply the public registry format at `DIR/packages-index.json`. Isolated
runs skip network access, external links and the system clipboard.
Confirming removal moves the copy into a unique `Removed-*` folder inside
the disposable profile. To inspect an offline browser, omit the index.

```text
command view.packages
packages
button packages.filter.Updates
text cetz
packages
key enter
clipboard
key escape
key cmd+w
```

Wait for `loading` to clear before checking final results. Use the full
control hint such as `Copy import @preview/cetz:0.3.4` to choose a specific
visible row. `tests/packages.py` compares this interface with the named
scene, including title placement and alpha.

## Capture Settings

Run `key cmd+,`, `button Typst syntax`, `button syntax.role.comment` and
`button syntax.foreground` in a drive session. Use `syntax` to check
the selected role or `snapshot` to save the current window. Press Escape
to discard an edit. The document and the Settings window remain independent.

For a fresh profile and a single viewport run

```sh
blood/out/ttt --ui-theme forest-dark --ui-snapshot-scene typst-overrides-window --ui-screenshot-exit
```

For literal highlights, open **Custom highlighting rules** in Editor.
Use `syntax` to inspect the selected rule's zero-based `index`, `count`,
`text`, `enabled` and `style`. Use `button highlight.add` to start a
draft and `button syntax.apply` to commit it. The `highlight-settings`
scene opens the same controls with the first rule selected.

Other Settings scenes include `settings-window`, `settings-editor`,
`settings-status`, `settings-tools`, `settings-compiler`, `settings-theme-picker`, `settings-dark-theme-picker`,
`settings-font-picker`, `shortcuts`, `snippets` and `templates`. The two theme menus open on top
of the Appearance pane. `tests/scenes.py` compares unmodified RGBA frames
from the standalone command and from user actions in separate processes.
Its native measurements are in `.tiptoptyp/blood/settings-scenes-{pdfium,tinymist}.json`.
`tests/scene_inventory.py` writes the full list of named renders, file hashes,
renderer reports and `ui.preview.bounds` traces to separate
`.tiptoptyp/blood/scenes-{pdfium,tinymist}.json` files.

In a drive session enter `key cmd+shift+p`, `text code_font_family` and
`key return` to open the editor font selector. Use `text Menlo`, `menu`
and `key return` to inspect and select it.

The `find` summary distinguishes a selected hit (`1 / 3`), a count
with no selected hit (`3 matches`) and a pending refresh (`Searching…`).
Wait for the refresh when checking the result after a source edit.

For a proportional editor font, `cellWidth` is the tab and hint unit. Use `ime` after `select` to get the
measured position of a specific offset. Mixed-direction lines can have
decreasing x coordinates as the logical offset advances. `select` and
`ime.selection` use UTF-16 units, including for text with emoji.
`preedit` takes the UTF-8 byte offset within the proposed text. Escape
or a click at a different insertion point dismisses the proposal.
Settings, Help, JSON Find and package search also accept `ime`, `preedit`
and `commit`. Use `click X Y shift` to extend a query selection or
`pointer down|move|up X Y` to move its active end.

To inspect the Typst document font picker use

```sh
blood/out/ttt --ui-theme ocean-light --ui-snapshot-scene document-font-selector --ui-screenshot-exit paper.typ
```

The scene opens on the first literal font in a `#set text(...)` rule.
Omit the path for an in-memory example. A file with no eligible value
returns failure. In `drive`, use `select` on the name or value, then
`context`, `text Menlo` and `key return`. The menu responds to the same
keyboard and pointer events as the other inline selectors.

In the Effects section, use `button settings.effects.try.undo` to
preview Undo. Replace `undo` with any lowercase action key reported by
`effects`. Use `button settings.effects.preview` to repeat the last
preview and `button settings.editor.effects.enabled` to toggle the
master switch. A preview is independent of that switch and does not
change document history. Use `button settings.effects.trail` to preview
the selected cursor trail. Use the arrow keys or type a name in the
style picker to filter the 27 burst, 6 lingering and 12 trail styles.
Each takes its colors from the active theme, including Blood Light and
Blood Dark. Mouse trails require an explicit choice of Pointer or Both
in the Follow picker. The preview playground enables a caret-only Wake.

Use `effects step 0` before a gesture to start a manual clock in a private
`drive` window. Send the usual keys or pointer moves and advance time
with `effects step 16`. The first snapshot after a text or caret edit
shows the new text and caret immediately. It keeps the previous animation
layer when it still fits, so held keys do not blink between samples. Use
another `effects step 0` to paint the new effect at its starting age.
Each step accepts 0 to 50 ms. `snapshot` captures
that exact phase, independently of PNG encoding time. `effects run` clears
the sample and resumes normal scheduling. The editor and Settings have
independent clocks. `live_styles` counts a water surface as one effect,
`active_count` counts particles and `refracted_frames` reports the previous
Metal passes encoded for the active surface. See `tests/water.py` for
motion, clipping and recovery checks.

Use `latency begin`, `window repeat editor backspace 8`, `latency` and
`latency end` to time a repeat burst. Each row measures input dispatch
through the first offscreen frame in microseconds, split into model,
painting and submission. `deferred` means the animation yielded to
input. `ink` reports visible effect work on the first frame and `retained`
identifies a reused layer. Each recording stops at 128 samples. No source,
typed key or absolute timestamp is recorded. These times exclude the
operating system’s initial repeat delay and physical display scanout.
See `tests/input_latency.py` and `tests/key_repeat.py` for comparisons.

## Verify title bars and translucency

Build the standalone Mac inspector and pipe isolated snapshot replies to it.
From the repository root, run

```sh
make -C blood all window-frame
blood/out/ttt drive --pdfium docs/ui-snapshots/theme-fixture.typ <<'END' | blood/out/window-frame --chart
wait preview
snapshot
key cmd+,
snapshot
button Dark
snapshot
button Dark theme
snapshot
key escape
key cmd+w
quit
END
```

Each reply includes the raw Metal PNG and the inspected copy. The test
host opens a standard Blood UI window with activation prohibited, measures
its system buttons, and draws those buttons into the copy. They appear
inactive. `--chart` puts a known gradient behind the Metal pixels. Omit it
to keep the alpha. Neither mode reads the desktop. The corner mask is an
approximation. The check verifies the native window opacity, backing layer
and selected material directly. It cannot show the compositor's blur.

`python3 blood/tests/window_alignment.py --binary blood/out/ttt --capture`
runs light, dark, narrow, solid, clear, gradient, picker, table and detached
preview scenes. It checks visible ink against native button centers, drags
the real opacity control and verifies persistence. Add `--interactive` for
Tinymist. Run `tests/window_themes.py` from the Blood package for
independent fade directions, full-screen restoration and system appearance.
The CLI simulates the full-screen state within the app. The standalone
window check sends native transition notifications to a hidden host. Neither
operation changes macOS Spaces. It checks the actual gradient mask in
memory including after a resize.

The frame reports `materials`, the number of accepted material configurations
for that isolated stage. Tint-only changes leave this count alone.
`glass` reports peak glass opacity. `frost` reports the peak Soft blur
radius divided by 50. At most one is active. In the native probe,
`blurRadius` reports the applied radius and `tintedFrost` detects an
unwanted material view.
`white_level_percent` is null during normal presentation, when the effect
is off or at zero strength, and during full screen. With **Reduce HDR
highlights** active, it gives the chosen white level (50–100). The raw
Metal PNG includes the shared tint. The probe's `--chart` output includes
the native attenuation layer over a fixed gradient. It cannot reproduce
display brightness or sample another window.
`effect_from` and `effect_to` describe the strength at each end of the fade.
`effect_vertical` selects top-to-bottom or left-to-right, independently of
the tint direction. Results include raw and inspected paths in
`.tiptoptyp/blood/alignment-{pdfium,tinymist}.json`.

Use `wait preview` again after changing the theme and before capturing
a split view. The preview can still be displaying the previous texture
while a page renders. `python3 blood/tests/theme_gallery.py --binary
blood/out/ttt --capture` switches through the maintained gallery manifest
and checks the rendered title, controls, alpha and page color. Add
`--interactive` to check Tinymist. Its raw and inspected paths and measured
colors are in `.tiptoptyp/blood/theme-gallery-{pdfium,tinymist}.json`.

### Compare with the Rust gallery

From the repository root, run

```sh
scripts/capture-theme-gallery.sh --validate-latest
python3 -B blood/tests/reference_gallery.py --binary blood/out/ttt
python3 -B blood/tests/reference_gallery.py --binary blood/out/ttt --interactive
```

Open the printed `index.html` in a browser. Each run writes its own folder
under `.tiptoptyp/screenshots/blood`. The viewer works offline with both
sets of original PNGs. Use the arrow keys to switch scenes, click to zoom
and drag to pan. Copy the local URL to return to a scene. Switch the
background to check transparency. **Full frame**
shows placement and **Same scale** uses the same pixel ratio on each side.
The viewer never edits the source files or flattens alpha.

The script reads the Rust gallery manifest, copies its retained references
and renders the same 25 scene and theme pairs in isolated Blood UI windows.
The Rust `rename-dialog` reference pairs with Blood's `rename-inline` scene.
Both keep their original image names. The viewer measures the field by
invoking Rename from the Files context menu in a second session.
The default uses PDFium. `--interactive` requests Tinymist partial preview.
The PDFium preview and outline scenes always use PDFium. One extra `#` in
the temporary diagnostic example triggers a real compiler error.

**Fit content** hides transparent outer margins. Where Blood draws the
corresponding menu, Find bar, preview controls or tooltip inside the editor,
a second session opens it through input and measures its bounds. The test
compares those pixels to the named Blood capture. For the workspace chooser
it compares the shared commands and checks the number of rows, since the
recent folders' private paths differ from the sample labels. Rust and Blood
are compared visually. `frames.json` records the build hash, hashes and
sizes of the PNGs, alpha ranges, focus rectangles and preview reports.

## Scope and limitations

The session starts a separate process with Blood UI headless surfaces. No
window is shown. The CLI routes input to the app’s own focus, controls and
menu actions. It sends no global mouse or keyboard events. It cannot control
an already running editor. Use a Mac with Metal and a graphical session.
Replies include `active` and `isolated`. The [desktop tests](tests/desktop.py)
check both fields and use disposable profiles and projects.

The viewport includes the rendered document. For a document preview,
`wait preview` checks the painted page against the current `owner` and
`revision`. For Tinymist the reply also includes a numeric `renderer_id`
and `generation` so a new process or a changed chapter can be distinguished
even when the pinned main file has the same revision. PDFium checks its
compiled inputs and uses zero for these two fields. The visible asset and
the source used for PDF output can be different. Check `chrome.preview_owner`
and `chrome.pdf.owner` in `state` if you need the latter.

To capture a fresh document preview while automatic updates are paused,
send these requests in order with a source tab active.

```text
command build.refresh_preview
wait preview 30000
snapshot
```

The [project checks](tests/projects.py) cover paused TeX and Typst masters
with unsaved edits in a different tab. The [live tests](tests/live.py)
cover both directions of source navigation and the full and partial modes.
Foreground activation, physical input methods, WindowServer composition and
the system clipboard need separate verification.

Use `focus preview` then `key cmd+f` to open the viewer’s query field.
`state` reports the query, pending or failed lookup, match count, selected
match and destination page in `preview.search`. The `requests` and
`admissions` counters track new page images. The detached window accepts
`preview-window key cmd+f`, `preview-window text TEXT` and
`preview-window key enter` independently of the main window. Inspect
`preview-window state` to see its responder. Use Tab to move between query
and page entry. In a short pane the controls show only the focused row.
A drag extends the field selection. Command-Z reverts the field's last
edit. A different preview document cancels the drag and composition.

In a split with an open PDF, use `focus asset` for the PDF or `focus preview`
for the typeset document. `assetPreview` and `documentPreview` in `state`
describe each surface independently. `presented` includes a previous image
during replacement. `painted` requires the current one. The `image` command
only samples the first four pixels of the texture in the isolated driver.

## AI provider verification

Run `out/ttt --check-apple-model` to query the system model without loading
your preferences or submitting a prompt. It prints `ready`, `preparing`,
`disabled`, `ineligible`, `older`, `unsupported` or `unavailable`. With
`preparing`, recheck after setup completes. With `ineligible`, macOS
reports that Tiptoptyp cannot use the on-device model. System Writing
Tools can still be available. The [availability check](https://developer.apple.com/documentation/foundationmodels/detecting-available-apple-foundation-models)
doesn't identify the specific cause of ineligibility.

Normal `drive` sessions refuse assistant requests and Keychain operations.
The separate fixture build uses the Blood UI in-memory credential host,
a disposable key and a test-only loopback transport. Running
`make OFFLINE=1 fixtures` from `blood` enables the following checks.

```sh
python3 -B tests/ai_fixture.py
python3 -B tests/ai_settings.py --binary out/ttt-fixtures --capture
python3 -B tests/ai_settings.py --binary out/ttt-fixtures --interactive --capture
python3 -B tests/ai_edits.py --binary out/ttt-fixtures --capture
python3 -B tests/ai_edits.py --binary out/ttt-fixtures --interactive --capture
python3 -B tests/apple_model.py --binary out/ttt-fixtures --capture
python3 -B tests/apple_model.py --binary out/ttt-fixtures --interactive --capture
python3 -B tests/ai_offline.py --binary out/ttt --capture
```

The Apple fixture supplies local availability transitions and responses
in Swift. The HTTP recorder checks that no requests reach a server during
that journey. Other providers use a disposable loopback server.

For an optional real check on a supported Mac, run
`python3 -B tests/apple_model.py --on-device --binary out/ttt`. This
submits a fixed sample edit and Git draft to the system model, independent
of the open project and the saved provider. Exit 77 means the model was
unavailable. These checks never spend API credits or read personal keys.

Send `key cmd+i` over the normal editor channel. Query `assistant` to see the
phase, source scope, field byte count, attachment count, issue and box
coordinates. This report omits prompts, replies and credentials. Use the
regular field, IME, menu and button inputs, including `ask.scope`,
`ask.files`, `ask.stop`, `ask.back` and `ask.apply`.

## Terminal sessions

The terminal in drive mode starts interactive `/bin/sh` in the workspace
with a temporary home and disabled shell history. It has the same access to
files as the editor. The CLI isolates user input and the clipboard. It
does not sandbox shell commands. For example, the following request waits
for the result of a calculation before inspecting the visible cells.

```sh
blood/out/ttt drive --pdfium <<'END'
key ctrl+backtick
await ttt> 5000
text printf "sum=%s\n" "$((17+25))"
key enter
await sum=42 5000
terminal
button terminal.new
button terminal.1
button terminal.close
quit
END
```

`await` belongs to the selected pane. It ends if that shell exits before
the expected text appears. Use `button terminal.restart` to start a new
shell in the current workspace. A hidden pane keeps processing output.
Closing the last shell sets `off` until Restart or New. Switching panels
or resizing the window preserves this choice.

Press Cmd+F in the grid to focus its search. Each pane retains a separate
query. Use `terminal.find.query`, `terminal.find.next`,
`terminal.find.previous` and `terminal.find.close` with `button`.
Return and Shift+Return navigate while the query has focus.
Cmd+G and Shift+Cmd+G navigate in either location. Escape or Cmd+F in
the search closes it. Clicking the grid leaves the results on screen.
The `terminal` response reports `selected`, `selected_line`, `visible`
and `scroll_offset` in zero-based rows. `selected` is the match index.
For a pointer test, add the grid's `pad_x` and `pad_y` to its upper-left
corner and use `cell_w` and `cell_h` to locate the desired cell.

## Workspace changes

`watch` reports the active folder subscription, its ticket, the input
generation (`epoch`), pending refresh and number of tab bindings. A change
to an unopened include can advance the generation without advancing the
document revision. Use [workspace_watch.py](tests/workspace_watch.py)
to exercise repeated moves, replacements and changing page counts.

## Inspect fractional scrolling

Use `controls` to locate the row or `scroll.track` you want to exercise.
`wheel 0 0.25 X Y` moves that pane by a quarter point. Read `top` from
`history`, `chunk`, `versions` or `merge` to measure motion before a
whole row leaves the viewport. In the first Overleaf comparison,
`overleaf` reports the left list's first file in `first` and the right
comparison's first row and point offset in `offset` and `top`.
`drag X Y X Y2` on a thumb uses the same bounds and ownership checks
as the native control. Neither command moves the system pointer.

## Disk conflicts

On a disposable file, edit the source, replace the file externally and
send `key cmd+s`. The modal command `merge` reports `editing`, `manual`,
`draft`, `changes`, `first`, `top` and `split`. `button review.next` and
`button review.previous` visit changes. `button review.style` toggles
the layout at full width. Use `["button","Edit Merge"]` followed by
`select` and `text` to edit the draft. `key escape` cancels without saving.
The [save conflict journey](tests/save_conflict.py) also exercises the
write actions in temporary directories.

## Git

`wait git` observes the selected workspace and file. Check the nested
`git.error` after each operation. `working` and `staged` list saved paths.
`hunks` compares HEAD with the current editor, including unsaved changes.
The ranges use zero-based lines with an exclusive end. A deletion has
an empty range on the new side. In `controls`, the `explore` entries
under Git identify the branch and repository-relative changed paths.
Use `context X Y` on a row to open its menu. Two successive `click X Y`
commands on a changed file open a comparison. Use `hover X Y` over the
mark near a Files row’s right edge to read its staged or working state.

Use `command git.commit` to reveal and focus the inline `git.message`
field. The pane is `git.message` while composing. Use `text` and
`key enter` for a multiline message. An existing draft stays editable
during a status scan. Use `wait git` before submitting. Inspect the
`git.submit` hint in `controls` for the operation and path count before choosing
`button git.submit` or `key cmd+enter`. Escape parks the draft.
A successful commit clears only the submitted revision.

`commit-draft` returns the Git field's phase (`idle`, `waiting`, `review`
or `error`), request number, byte counts and visible row range. The
response omits message text. Shipping builds keep `drive` offline even
when a provider is selected. `tests/ai_commit.py` uses the dedicated
fixture binary and a loopback server to test `git.ai.use`, `git.ai.retry`,
`git.ai.stop`, typing, preedit, undo and explicit submission.

```sh
blood/out/ttt drive --pdfium path/to/changed.typ <<'END'
wait git
command git.compare
command git.next_hunk
controls
snapshot
command git.previous_hunk
key escape
quit
END
```

`controls` includes `git.marker.N` for each visible stretch of a change
and `git.map.N` for the corresponding mark beside the editor scrollbar.
The index starts at zero. `button git.marker.0` opens an inline review.
`button git.map.0` jumps to the change. Closely spaced changes can share a
mark. Use the arrow keys during review to visit each one.

`editor` reports `scrollThumb` as `[x, y, width, height]` in logical points,
or `null` when there is no editor thumb. The horizontal bounds cover the
track. The vertical bounds give the current grip. The
[Git interaction test](tests/git_diff_ui.py) aligns the top edge with
a mark using `drag` and checks the gutter pixels.

`chunk` reports its index, owner ticket, bounds, layout and scroll
position. Use `button chunk.next`, `button chunk.layout` or `button chunk.open`
to navigate, switch styles or enter full comparison. `comparison` reports
the visible rows and change bands on the two sides. `pad` marks alignment
space. `diff.overview` is the jump strip. The original pane is read-only.
The `git-editor`, `git-panel`, `git-chunk` and `diff-reveal` screenshot scenes
use the actual project when given a file. Omit the path for in-memory examples.

Use `command git.stage_hunk`, `command
git.unstage_hunk` or `command git.revert_hunk` at a changed line.
Whole-file operations use the saved worktree. The CLI operates on real
repositories and prompts for setup, committing, reverting files and
pushing. Run `python3 blood/tests/git_ui.py` from the checkout for a
self-contained example with a disposable local origin.
Use `wait github` for GitHub setup. A `device` result means that browser
approval is pending. The response omits the code. `ready` indicates a
confirmed account and `connected` indicates a verified remote. Check
`pending` for a recoverable request. The driver suppresses browser launches
and keeps Copy code on its private clipboard. Use the normal app for real
sign-in. Neither the worker nor the driver logs the device code.
## Table workbench

Use `command edit.edit_table` at a table or math grid, or `command edit.new_table`.
The `table` reply contains dimensions, cell coordinates, values, locks and scroll
offsets. Coordinates are zero-based. `cell ROW COLUMN` also reveals offscreen
cells. Add `shift` to extend the selection. `wheel DX DY` scrolls the active
workbench in points. The `source` command still reads the owning document.

```sh
blood/out/ttt drive scripts/fixtures/table-editor.typ <<'END'
select 22 0
command edit.edit_table
table
cell 1 0
key cmd+a
text Phase
snapshot
button Apply
source
key cmd+z
quit
END
```

Run `python3 -B blood/tests/tables.py --binary blood/out/ttt` for the
maintained math grids, TeX packages, arXiv excerpts and compiler samples.

## Handwriting

Use `command editor.handwriting` followed by `controls`. Find
`ink.surface` and use its center (`x`, `y`), width and height in window
points. Send one `stroke X Y [X2 Y2 ...]` per line. The starting point must
be inside the surface. Send up to 4,096 points per drawing. Each stroke
goes through Blood UI's press, move and release handlers. `drag` also
accepts a sequence of points, starting on any control. A drag of at least
three points can start on a result. A tap selects only a current result.
Labels visible while the next ranking is pending expose `ink.pending`
and cannot insert text.

`drawing` reports the engine, generation, stroke and point counts,
`working`, `failure` and ranked `choices`. Wait for the current generation
to finish, then choose a visible `button ink.result.0` or another index.
Use `button ink.next` or `button ink.previous` to scroll the list. Use
`button ink.clear`, `button ink.undo` and `button ink.redo` for drawing
history. Document undo remains independent. See [the UI test](tests/handwriting.py).

## Writing checks

LTeX+ runs by default on Typst, LaTeX and BibTeX. A first
launch can take several seconds. Use `wait writing 60000` for a cold start.

`writing` returns immediately. The nested `writing` object includes
the active key, request ID, phase, LTeX+ enablement, LTeX+ process state,
error and findings for this revision. Each finding has an ID, provider,
rule code, severity, message, zero-based line number, UTF-8 byte span
in the displayed source and a list of possible replacements.
The `alternative` flag identifies mutually exclusive fixes. A parked
server reports `stopped` and keeps the completed suggestions.


Use `wait writing [ms]` to wait for the active revision and `problems` to
read the current list including stale rows. The `buttons` field can contain
`add`, `fix`, `choose` and `all`. For example, `button writing.fix.0`
applies a single correction to the first visible problem in the list.
Use the index reported by `controls`. The editor resolves a click against
the original issue ID and document revision. `button problem.0` selects
the source span. All of these use the app's normal Problems panel.

Run `python3 -B blood/tests/ltex.py --binary blood/out/ttt` and
`python3 -B blood/tests/writing.py --binary blood/out/ttt` after
installing the local dependency described in [the readme](README.md).

## Source hints

Use `inline-hints` (also available as `tex-hints`) in a Typst or TeX
buffer to inspect the current project ticket, label definitions,
references, sidebar sections, exact reference filter and visible hint boxes.
The `end` is a UTF-8 byte offset in the displayed source. Inline badges have
no source bytes. While `provisional` is true, the app keeps unchanged badges
visible and defers navigation until the current worker replies.

In Settings → Editor, both languages share reference and label number
placement, inline label counts, citation summaries and file hints. Click a
count to filter References or a number or source location to jump to its
definition. TeX reads compiled counters from the matching auxiliary file.
Typst reads formatted heading, figure and equation numbers from a matching
preview with the standard Typst compiler. Unnumbered targets, custom
numbering functions or unavailable builds can show a line or file location
instead. `tests/tex_hints.py` covers both languages, including nested
projects, dirty overlays, scratch buffers and switching owners.

Use `hover X Y` to move the private pointer to a source word or
`key cmd+shift+k` to request the caret tooltip. The `tooltip` response
reports `pending`, the displayed `card`, its `origin` and `box` in window
points. These commands return document excerpts to the caller. UI traces
record language requests without those excerpts. For an image or PDF,
`card.kind` is `Image` or `PDF`. The title gives the filename and the
text gives the bitmap dimensions. A `Diagnostic` card includes its severity
and any hints supplied by the server. A long function signature is folded
in the card. Click it to open the full text returned in `card.text`.
The `problems` response keeps the raw compiler lines in `compiler` and
navigable diagnostics in `issues`. The panel shows linked messages once. Failed decodes report `Unavailable`.
The `thumbnails.py` checks verify pixels and cancellation with each renderer.

## Overleaf on localhost

Isolated sessions accept only loopback projects, use a hidden WebKit
window and restrict network requests to the local fixture port. The dialog, sync
worker, project bridge, local writes and save acknowledgements use the
application paths. Use a fresh data directory and a disposable working
folder. `tests/overleaf.py` shows a complete session.

A populated destination starts a comparison. Wait for the `overleaf`
response to reach `review`. Use `button` with a relative filename, then
`overleaf.link.local`, `overleaf.link.remote` or `overleaf.link.both`.
The control `overleaf.link.accept` appears once all differences are
resolved. Wait for the dialog to close before `wait overleaf`. Escape
or `overleaf.link.cancel` discards a pending comparison. See
[`tests/overleaf_link_ui.py`](tests/overleaf_link_ui.py) for the complete
flow, including sign-in, failure recovery, unlinking and file additions.

To start a fresh download into an empty folder, use the following commands.

```text
command file.overleaf
focus overleaf.url
key cmd+a
text http://127.0.0.1:8181/project/aaaaaaaaaaaaaaaaaaaaaaaa
focus overleaf.directory
key cmd+a
text /tmp/ttt-overleaf-working-copy
button Connect
wait overleaf 30000
overleaf
```
