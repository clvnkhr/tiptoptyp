# tiptoptyp in Blood

This package builds the macOS editor in Blood. [Blood UI](https://github.com/anomalyco/blood/tree/v0.0.30/pkg/ui) owns each window and renders the editor, tabs, sidebar, menus, dialogs, document pages, panels and Settings. It handles platform input, glass and Metal presentation. The terminal runs Anomaly’s BTerm through `ui.terminal`, `vt` and `pty`. Blood UI handles the underlying macOS window system. Blood UI’s macOS host owns native scrollbars, file panels and print sheets. The Objective-C files in `native/` provide Foundation services, Core Text font discovery, file coordination, subprocesses, image decoding, PDFium, Accelerate matrix products and local preview transport. A small Swift bridge in `native/AppleModel.swift` exposes Apple’s on-device model to the Blood assistant worker. The build runs independently of the Rust editor.

[Feature parity audit](../docs/blood-parity.md) · [Rust and Blood inventories](../docs/blood-parity-inventory.md)

## Build and run

Use [Blood 0.0.30](https://github.com/anomalyco/blood/releases/tag/v0.0.30) on Apple Silicon with recent Command Line Tools for Xcode, Homebrew LLVM and Zstandard (`brew install llvm zstd`). The wrapper links Zstandard statically. Set `ZSTD_PREFIX` to use an alternate installation. A full Xcode installation in `/Applications` is selected for this build when available. Install Blood on PATH or set `BLOOD` to its absolute path. The makefile also finds an installation in `.toolchain/bin` in this directory. The compiler wrapper selects Apple Clang for C and Objective-C and Homebrew Clang for Blood’s generated code.

```sh
cd blood
blood pkg fetch
make dev
out/tiptoptyp-dev --check-runtime
out/tiptoptyp-dev --check-toolchain
out/tiptoptyp-dev ../manual-tests/typst-preview.typ
```

The build host needs the [Blood 0.0.30 toolchain](https://github.com/anomalyco/blood/blob/v0.0.30/docs/targets.md).
The app uses the compiler’s minimum supported override of macOS 14.4.
Build with a macOS 26 or newer SDK to include Foundation Models on
Apple silicon. The Swift bridge weakly links the framework, so earlier
systems still launch. Intel builds omit the bridge.
The build checks the deployment metadata on the static Zstandard
archive and the linked executable. If Homebrew’s current library
requires a newer system, the build checks compatible local installs.
You can select an installation with `ZSTD_PREFIX` or set `ZSTD_SRC`
to the `lib` directory from a Zstandard source distribution. The
source build is cached at `out/zstd-<architecture>-14.4`. Use `make -B`
to rebuild after changing the selected library. Run
`python3 -B tests/macos_target.py` to exercise both architectures.

Use `make` for the optimized binary at `out/tiptoptyp` and the
[command line](CLI.md) at `out/ttt`. Keep the binary in this checkout
so it can find its templates, icons, Markdown preamble, scripts and tools.
Follow the [repository instructions](../README.md#prepare-tools-and-launch)
for Typst, Tinymist, Tectonic, TexLab and the shared assets. Named
`TIPTOPTYP_*` program overrides still take precedence over the bundled
tools. Developer builds can fall back to PATH.

Blood has [separate macOS pins](mac-tools.json) for Badness 1.0.0,
tex-fmt 0.6.0 and PDFium chromium/8244. The first
build uses Python 3.11+ and HTTPS to fetch the relevant archives.
`make mac-tools intel-tools` prepares both architectures ahead of time.
The installer verifies archive and executable digests, extracts selected
files and checks the deployment target before publishing a complete set
under `out/tools`. Each build selects its set by the pin file's digest.
Use `make OFFLINE=1` to require local files. For a fresh offline machine,
copy the cache under `out/tool-archives/<archive SHA-256>/<archive name>`.
These three releases require no runtime download.

Badness 1.0 changes how it wraps sentences. In projects that relied on
the old `wrap = "semantic"` for reflow, use `wrap = "semantic-wrap"`
under `[format]` in `badness.toml`. Existing project files are left alone.
tex-fmt accepts `--format-math` and `--indent-sections`. The editor rejects
`--diff` because the command's output would replace the open source.

Run `make preview-app` for a signed local playground on macOS. Open
`.tiptoptyp/Tiptoptyp Preview.app` from the checkout to use the last build
that passed signing, settings and runtime checks. The relative link follows
new builds. An already open copy keeps running its original build.
**Help → About tiptoptyp** shows the Preview ID. Each build keeps its own
settings and documents. Rebuilding the same binary preserves them.

For a Git example in a new preview, choose **File → Open recent workspace…**
and select **Heat equation**. Its `origin` points to a local bare repository
inside that preview’s playground. Compare `chapters/initial.typ`, unstage
`chapters/proofs/duality.typ`, or stage `notes.md`. The regular app and
existing previews keep their own profiles.

### A movable app

For day-to-day testing on Apple Silicon, `make dev-app` builds and verifies
**Tiptoptyp Dev** in `.tiptoptyp/standalone` and installs it at
`/Applications/Tiptoptyp Dev.app`. The installer stages a signed copy before
asking the installed app to quit normally. Resolve any save prompts in Dev.
If Dev stays open for a minute, the installer leaves it in place and exits.
After a successful swap, the installer reopens Dev only if it was running.
An identical verified build needs no restart. Other copies and the Rust
editor are left alone.

To package without installing, run `make` followed by
`python3 -B standalone.py --development`. Dev shares the regular Blood
profile across builds at `~/Library/Application Support/tiptoptyp-Blood/app.ron`.
It leaves the Rust and Playground profiles alone. **Help → About tiptoptyp**
shows the same build ID as the corresponding Preview.

Use `make standalone` in the checkout. The packager
uses Python 3.11 or newer, Zstandard,
the target manifest and compressed files under
`toolchain/payloads/aarch64-apple-darwin`, the two pinned LTeX+ archives,
licenses and the prepared macOS helpers.
The packaging script itself runs offline. When updating the compiler, copy
the release's `LICENSE`, `THIRD-PARTY-NOTICES.md` and `UNICODE-LICENSE.txt`
into `notices/blood-<version>` beside the package manifest. The signed app
includes them under `Contents/Resources/toolchain/licenses/blood`.
The signed local build goes to `.tiptoptyp/standalone`. Its name includes
a digest of the executable, resource inventory and app metadata. Existing
builds and documents stay in place. The output targets arm64 macOS 14.4
or newer and uses an ad hoc signature. It is for local testing.

Use `make universal-app` to include an Intel executable, PDFium, Java
and all six Intel helpers in the same app. The Apple Silicon and
Intel executables both target macOS 14.4. The packager checks each slice
and fails if a helper or PDFium requires a later OS. Cross-building and verification
on Apple Silicon use Rosetta and the same Xcode and Blood installation.
Set the following make variables.

- `INTEL_ZSTD_SRC` points to the `lib` directory of Zstandard’s C sources.
  Alternatively set `INTEL_ZSTD_PREFIX` to an installation with a static
  x86_64 archive and headers. The default build location is `out/zstd-x86_64-14.4`.

Prepare the shared x86_64 tools in their usual target locations and
the matching [Intel Java archive](../build_support/ltex_manifest.rs) in
`toolchain/cache`. The packager verifies its SHA-256. The two CPU variants
use separate active Java installations. Add `--universal` to the packaged
test below to force each slice through the same workflow. A translated
Intel run cannot check hardware-specific behavior on a physical Intel Mac.

The app includes six native compiler and language tools, PDFium, the
Markdown preamble, templates, palettes, fonts, symbol data, the Overleaf
bridge and LTeX+ with Java. The packager signs the six tools and PDFium
before compressing each one separately with Zstandard. The first time
the app needs a tool, it verifies and extracts it under
`~/Library/Caches/tiptoptyp-Blood-tools/<SHA-256>/`. A new build can
reuse identical tools. Clearing that cache causes another local extraction
on demand. LTeX+ installs its verified working files in Application Support.
First use of a TeX package can still require a download.
Custom tool paths, the full TeX Live suite, GitHub access and browser
sign-in remain external.

The executable at `Contents/MacOS/ttt` provides the same CLI. Run
`--check-runtime` to verify the signed resource inventory and load PDFium.
Use `--check-toolchain` to prepare all six tools explicitly. Run
`python3 -B tests/packaged.py --binary "/path/to/app/Contents/MacOS/ttt" --capture`
to copy it outside the checkout and verify repeat starts in a fresh
profile. The test checks that refreshing service status, exporting from
the command line and opening an image leave PDFium compressed. It also
exercises concurrent extraction, cache repair, both previews, grammar and
local Overleaf sync. It damages only its own temporary copy to check
failure reporting. With developer tools installed, add `--system-git` to test the system Git in each
architecture and confirm that a custom Git on PATH still takes precedence.

The build verifies the locked Blood packages, stages a local workspace under
`out/mac-ui`, and applies [the clear-window fix](patches/ui-clear.patch) to
Blood UI 0.0.30 there. The patch keeps the backing transparent, routes
secondary presses on the Metal surface, and clips glass to the
selected fade. [Soft blur](patches/ui-soft-blur.patch) applies a blur
behind each clear window in the same host. A [terminal adjustment](patches/terminal-glyphs.patch) in
the same generated workspace fits private-use symbols into the grid.
The [image upload bridge](patches/ui-native-image.patch) records native
page uploads in Blood UI's texture history. Use `make check` and
`make test` so the compiler uses these same patched packages.
The terminal uses the four bundled Hack styles and prefers an installed
Symbols Nerd Font Mono for private-use glyphs. If no Nerd Font is available
it keeps ordinary system fallback. The shared Blood color package handles theme hex parsing,
including short RGBA colors. `make` leaves both the toolchain and the shared
package cache untouched. Use `make dev` or `make` for runnable builds.

Click the number beside a slider to type an exact value. Return confirms,
Tab confirms and moves on, and Escape restores the original value. A text
or configuration field opens in its row. Apply a multiline edit with
Command-Return or cancel it with Escape. Validation messages stay beside
the field, including when the underlying preference changed elsewhere.

Name and rename commands, Go to Line, TeX documentation searches and
label or citation key input stay in the document window. Go to Page uses
the page field of the current preview. Project-wide renames still have
a review step before files change.

Open, Choose Workspace and Save As use Blood’s `ui.desktop` system panels.
A cancelled panel leaves the document alone. Isolated driver sessions use
a private chooser. Use Command–grave accent to cycle document windows,
detached previews, tables and Settings. Adding Shift reverses the order.
A trackpad pinch anchors zoom at the gesture location, including on an
image or a detached preview. In `drive`, use `pinch FACTOR [X Y]` or
`window pinch TARGET X Y FACTOR` for an event at the Blood UI inbox.

Use a document path or a workspace folder, or launch without a path. Command-Shift-P opens Commands. Command-R compiles to a PDF beside the document. Automatic previews use private output. For a single compilation use `out/tiptoptyp-dev --compile input.typ new-output.pdf`. The command refuses to replace an existing file.

Opening a preview source can show the last **Saved PDF** beside it while
the current preview builds. TeX root directives select the matching PDF.
The saved pages remain available on a compiler error. In the driver,
check `preview.cached` to identify them. `wait preview` still waits for the
current render.

A source jump keeps the caret in the middle third of the editor whenever
the document has enough lines. Scrollbars fade when idle. Hover at the
right edge to show them, or turn off **Settings → Appearance → Auto-hide
scrollbars**. When the branch is ahead of its upstream, the Git header
shows a highlighted **Push** button with the outgoing commit count, even
with the section collapsed.

Use Command-P to open the macOS print sheet on the current document window.
Tiptoptyp prepares an independent PDF from the displayed source revision
or the open PDF. The sheet owns that copy until you finish, so recompiling
does not change it. Use the system preview, printer options, page range and
PDF menu there. Escape cancels pending preparation. Once the sheet opens,
use its Cancel button.

The offscreen driver opens a file destination for the prepared PDF and
never presents a print sheet. Run `make native-print-test` for real sheet
attachment and cancellation in two hidden Blood windows without moving
the pointer or submitting a print job.

## AI assistant

Tiptoptyp uses **Apple Intelligence** by default when Apple’s
[on-device model](https://developer.apple.com/documentation/foundationmodels/systemlanguagemodel)
is ready. This requires a supported Apple silicon Mac running macOS 26 or
later. Check [Apple’s setup requirements](https://support.apple.com/en-us/121115)
if you need to enable Apple Intelligence or finish downloading the model.

In **Settings → AI assistant**, you can check availability, choose **Off**
or pick another provider. Your saved choice takes precedence. When Apple’s
model is unavailable, automatic requests stay off. No request falls back
to a different provider. The app watches for readiness and checks again
when you return to the window. **Check again** refreshes the status manually.

For a server, use **Load models** to check the connection and pick an ID,
or enter a model ID directly. Each provider keeps its own ID.

| Provider | Setup |
| --- | --- |
| Apple Intelligence | Uses the system model on this Mac without an API key, a server URL or a separate model selector. |
| [OpenAI](https://developers.openai.com/api/docs/guides/text) | Use an API key with Responses access. The default is [GPT-5.4 mini](https://developers.openai.com/api/docs/models/gpt-5.4-mini). Requests use `store=false`. [Provider retention rules](https://developers.openai.com/api/docs/guides/your-data) still apply. |
| [OpenCode](https://opencode.ai/docs/console/api/inference/) | Use a Console key with inference access and Models Read for discovery. Choose a paid GPT Responses or Chat Completions model. The [catalog](https://opencode.ai/docs/console/api/models) can include models that require other protocols. This client uses Console inference directly and runs no agent commands. |
| [LM Studio](https://lmstudio.ai/docs/developer/openai-compat/chat-completions) | Start the local server and load a model. The default base URL is `http://127.0.0.1:1234/v1`. The address must stay on this Mac. [Authentication](https://lmstudio.ai/docs/developer/core/authentication) is optional. |
| OpenAI-compatible | Use a Chat Completions server with a public HTTPS base URL or HTTP on `127.0.0.1` with a port. The default is `http://127.0.0.1:11434/v1`. |

For a server key, copy it and click **Save or replace API key → From clipboard**. The
assistant stores the key in macOS Keychain for that specific provider and
address. Clear your clipboard afterward. **Forget API key** removes that
entry after a second click. With no entry, the default endpoints can read
`OPENAI_API_KEY`, `OPENCODE_API_KEY` or `LM_API_TOKEN` from the app's launch
environment. API credentials do not go in Settings JSON. The local and
compatible providers can auto-select a single model from `/models`. With
several choices, set the model ID explicitly.

Cloud requests may incur charges. Choose a server you trust and keep
confidential text out of requests. Disable Git suggestions before choosing
a provider if you only want to send prompts explicitly. Switching to **Off**
stops new requests and preserves the model choices and keys.

### Edit at the cursor

Press **⌘I** in a source editor or choose **Ask AI at cursor** in the command
palette. The box follows the caret, including in a split editor. A highlighted
range is the replacement target. An empty caret is an insertion point.

* **Selection** sends only the selected text. This is the default when text is selected.
* **Near caret** adds up to 4 KiB on each side. This is the default for insertions.
* **Whole file** sends the full source split into the text before, inside and
  after the target. This includes the contents of folded blocks.
* **No source** omits the current document. Your prompt, source language,
  edit type and any files you choose are still included.

Use Tab to change the context and Shift-Tab or **Files** to attach up to
eight other text files from the workspace. The prompt can occupy up to
16 KiB. Prompt and source context together can occupy up to 192 KiB.
The on-device model can have a smaller context window. If the edit exceeds
it, reduce the selection or choose fewer attachments. Tiptoptyp leaves
the prompt and source intact.
The picker offers up to 4,096 eligible paths from the file index. Check the
attached chips before sending. Attachments include their relative paths.
Open documents contribute their editor buffers, including unsaved changes.
Other attachments must be nonempty regular UTF-8 text. Hidden paths,
links and some common credential and build paths are excluded. Check your
material yourself before sending confidential information.

Use Shift-Return for a new prompt line and Return to send. The source stays
unchanged while the model works. Edit the prompt or use Escape to cancel.
Inspect the proposed text and edit it directly. **Apply** or ⌘Return makes
one undoable source edit. Escape during review returns to the prompt.
Escape from the prompt or clicking outside closes it. Switching documents,
changing the target or switching provider invalidates a pending suggestion.

## Split editors

Press Command-Backslash to open the current document beside itself.
Command-Option-Backslash stacks the new editor below it. You can split
again, drag the dividers and open other files in each group. F7 and
Shift-F7 switch groups. Control-Tab and Control-Shift-Tab stay within the
current group. The chevron lists all its tabs.

Drag a tab onto another group to move it, or hold Option while dropping
to keep a copy. Right-click a tab for the same choices. Copies share edits,
undo history and the saved file. Each keeps its own selection and reading
position. Close removes one view. Closing the last copy checks for unsaved
changes. Command-Control-Backslash joins the groups into a single tab row.

A narrow window temporarily hides groups that cannot fit. Enlarge it to
bring them back. Reopening the workspace at launch restores groups for
files still present on disk. The preview pin applies across the window.
PDF and image tabs share the window's asset reader. An inactive asset can
show its cached page or the file mark until you select it.

## External documents

Use `finder PATH ...` in `ttt drive` with absolute paths to exercise the same
batch handling as Open With. A single pristine window can take the first
document. Further files and folders open in separate windows. Drive never
registers with Finder or asks the system to open the paths.

## Inactive windows

After one minute without focus, the window retains the source, Explorer
and terminal panes. Previews still update and the shell continues receiving
input and output. Returning to the document resumes terminal presentation
and keeps the selection. In Editor settings, change **Park after (ms)** or
disable **Park inactive windows**. The minimum delay is 500 ms.

Preview-only reading mode is independent of window focus. After one
continuous hour in Preview, the editor pauses language services and
releases hidden source rows and terminal graphics. Interactive previews
keep Tinymist. The shell and open document watches stay live. Returning
to the source, changing documents or disabling the setting resumes
the editor services. The Activity panel shows which services are active.

The real-time PDFium check (`tests/reading.py --one-hour`) ran with build
`e463083e` on 28 December 2026. The same timer was still pending 12 seconds
before the hour. At 3,604 seconds it had released the services and a source
edit resumed them. Baseline `903341d4` kept Tinymist loaded past the hour.

## Recent status

Click the message in the bottom bar or use Command-Option-Shift-H to
open **Recent status**. Arrow keys, Home and End select a message.
Return and Command-C copy the complete message. Page Up and Page Down
scroll the detail. Escape closes history and F6 focuses the editor.

Earlier messages stay anchored above the status bar while you open or resize
Undo History and bottom panels. Hover over a floating message to
pause the fade, then use × to hide the stack. The latest 100 messages
stay available in that window. Appearance settings control timing,
opacity, movement, row count and whether to include shortcut and click
labels. The labels never contain typed text or clipboard contents.

## Undo History

Expand Undo History in Explorer. Click a node to restore that edit and its
caret. The outlined dot marks the current edit and the other lanes keep
alternate branches available. Right-click a node and choose **Compare
versions…** to inspect it beside the active edit. Change either side with
the selectors. Escape closes the diff. Use **View → Undo History** to
navigate the graph by keyboard. The arrow keys move through edits, Enter
restores one and Shift-F10 opens its menu.

Consecutive typing at the same caret groups into one edit while the gap
between strokes stays within one second. Navigation, pasting and changing
documents end a run. The preview sees each intermediate edit.

Saving a local document also saves a private, compressed undo checkpoint
in the adjacent `.tiptoptyp` directory. This v1 store can contain **deleted
text and alternate branches**. Keep it out of source control. A matching
file and miTeX mode recover history on reopen. History is optional and
bounded. A missing, damaged or out-of-date checkpoint leaves the document
editable. The original full-snapshot JSON format can also be read.
A separate process performs compression, reconstruction and validation.
Use [the restart test](tests/history_archive.py) to exercise both formats.

## Local saves

Open and Save As use the same folder browser as Choose Folder. Click a folder
in the path to go back, or press Command-Up for the enclosing folder. Tab
moves between the editable field and the file list. Right opens a selected
folder, Left goes up and Command-L selects the field. Paste an absolute path
or type a name relative to the folder shown. Save As selects the name up to
the last extension. The `chooser` and `ime` commands in `ttt drive` report
the current list selection and text caret independently.

Save, Save As, Save All, autosave, Vim writes and formatter saves keep the
editor available during file coordination. Each open document can have one
write in progress. If you edit while it runs, the tab keeps its newer text,
selection and undo history. The dot stays until the disk copy matches the
document. Use **Cancel save** in the command palette before replacement
starts. Saving a dirty tab on close waits for that exact revision.

## Changes on disk

Saving over another editor’s changes opens a comparison. Pick **Use Disk
Version** to load the file, **Keep Editor Version** to save your text,
or **Save a copy** to choose another path. Escape leaves both copies as
they were. **Edit Merge** opens a separate draft. Changes in different
places are combined automatically. Overlapping changes require editing
the draft before **Save Merge** becomes available. Compare Versions returns
to the two originals. Undo in the draft affects only the draft.

The app rechecks the file before applying your choice. If a newer version
arrives, review it again. Autosave leaves conflicting text alone. If the
file is missing, you can recreate it or choose another path.

## Local versions

Choose **File → Revert to…** or press Command-Option-F1 and select it in
the File menu. Pick any two saved revisions or compare a saved copy with
the current document. Scroll the read-only diff or jump between changes
with the arrows. Use either **PDF** button to render a private preview of
that version using the current project files.

**Restore** updates the same tab and the file. If the editor has unsaved
changes, confirm first. The previous file and an unsaved draft are both
kept in macOS version history. Restore stops if the file has changed
externally or macOS cannot keep a recovery copy. With just one restorable
side, Enter restores it. Escape, Command-W and Close return to the live
preview. Availability depends on version support on the source volume.

## Help and shortcuts

Open Help → Help & Tips or use the question mark in Settings. Search for a topic using several words in any order. Select a command in a guide to edit its shortcut. Changes appear in the guide and the command palette.

In **Shortcuts**, choose an action and **Change shortcut…**, then press
the new key combination. Recording replaces conflicting bindings.
Application commands need Command, Control, Option or a function key.
For application commands Escape cancels and Backspace disables the key.
Dialog and Quick Fix commands can use single keys, including Escape.
Use **Cancel capture** to leave these unchanged.

**TeX tools → Quick Fix keys** takes you to the contextual bindings.
**Choose or swap key…** exchanges the two assignments within the same
menu. Math and bracket submenus have separate keys from the parent menu.
Reset either set without changing the other.

## Commands

Press Command-Shift-P to search names, aliases and IDs. An unavailable
command explains what it needs. Select a file or folder in Files to target
it with a workspace command. If the entry changes before you press Return,
open Commands again to check the new target.

Search for a Settings destination to reveal it without editing it. An
**Edit setting** result opens the direct control. In source, look for
**TeX refactor**, **TeX autofix** or **Math**. An individual autofix runs
only that rule on the document. From the terminal, Find searches its output.

In a private driver session, `menu` reports the matching IDs in order,
the enabled subset, the selected command and any reason it is unavailable.
The report is available only while the chooser is open.

## Tool commands

Open **Settings → Typst tools → Compiler path and arguments** to see
which executable Tiptoptyp found, or choose **Custom path**. Tinymist,
the TeX compiler, language servers, formatter and bibliography tools
also have their own pages. Search for a tool by name. The system TeX
engine and LTeX+ server are selected separately from their arguments.

Arguments are split into literal words. Quote a value that includes spaces.
Enter environment variables as a JSON object of strings, for example
`{"LANG":"en_US.UTF-8"}`. Leave the directory blank to follow the current
project or enter an existing absolute folder. The program and directory
are checked when you apply the command. Nothing runs just from typing.

Use Tab and Shift-Tab to move between fields, Command-S to apply, or
Escape to return without applying. **Reset command** restores arguments,
environment and working directory while keeping the executable. If the
same tool changed in another window, copy anything you want to keep
before choosing **Reload**.

### Slop detector

Choose **Edit → Toggle slop detector** or search for **EditLens** in Commands.
The detector starts off. First use opens **Downloaded resources**. Choose
**Download** to install the local runtime and about 6.5 GB of model files.
The app checks access before downloading weights. You can cancel from the
panel and resume a partial download later.
Setup requires [uv](https://docs.astral.sh/uv/) and a local Hugging Face
login with read access to Pangram’s repository. Use `hf auth login` or
`uvx hf auth login` in a terminal. Browser login alone does not authenticate
the desktop download.

- [Pangram EditLens](https://huggingface.co/pangram/editlens_Llama-3.2-3B)
  is an English-language adapter released for noncommercial use under
  CC BY-NC-SA 4.0. Review its terms on the model page.
- **Built with Llama**. The base uses the
  [Llama 3.2 Community License](https://github.com/meta-llama/llama-models/blob/main/models/llama3_2/LICENSE).
  The installer downloads public [Unsloth weights](https://huggingface.co/unsloth/Llama-3.2-3B),
  verifies both SHA-256 hashes against [Meta’s 3B base](https://huggingface.co/meta-llama/Llama-3.2-3B),
  and uses the original tokenizer and configuration from
  [MLX Community](https://huggingface.co/mlx-community/Llama-3.2-3B-bf16).
  The adapter and base files are pinned. Meta’s license and acceptable use
  policy are saved alongside the model. Only Pangram requires a login.

The worker scores prose locally after a typing pause. It reads the active
editor buffer and never sends that text to Hugging Face or to the configured
assistant. Typst and TeX use the same prose extraction as writing tools.
Markdown excludes fenced code, inline code, math and link destinations.
The detector skips short samples, targets English passages of 20 to 200
words, and caps input at 1,024 tokens per passage and 2 MiB per file.
Long paragraphs split near sentence ends.

Hover a highlighted passage to read the score. The footer shows the number
highlighted out of the total scored. Tiptoptyp highlights scores from 60/100
and increases the tint at 72 and 85. These are display choices.
[EditLens](https://github.com/pangramlabs/EditLens) estimates the extent of
AI editing from a distribution over four levels. A score can be wrong and
cannot establish authorship or writing quality.

Click the EditLens footer badge to hide the overlay. The local worker keeps
the loaded model in memory for that window until it closes or you remove
the model. Activity reports EditLens memory separately. The worker uses
PyTorch on Apple Silicon with the full base weights and the normalized
classification head. Scores may differ from the paper’s quantized setup.

### Downloaded resources

**Settings → Resources → Downloaded resources** shows the size and
installation details for EditLens, LTeX+ and Java, GitHub CLI and unpacked
copies of Typst, Tinymist, Tectonic, TexLab, Badness, tex-fmt and PDFium.
The page scans on entry or refresh. Use **Remove…** to review a single
installation, then **Move to Trash** to confirm. The app expands bundled
tools again when needed. Removing EditLens stops the local worker and
removes its private runtime and weights, including partial downloads. Active LTeX+ must
be turned off first. Changing a file or the active version invalidates
the confirmation. GitHub credentials, receipts, custom commands,
bundled archives and shared package caches stay in place.

Restore from local archives, request fresh copies, browse installed Typst
packages or clear Biber’s runtime cache from the same page. A private drive
session reads its own `helpers` and `GitHub` folders and stages removals
in that profile instead of using the Mac’s Trash.

### Service status

Open **Settings → Resources → Service status** to see the active editor,
preview, project folder, tool requirements and program paths. The TeX
checks honor the preview document's directives. Click a program to edit
its configuration or open its offline guide. Version labels identify
pinned dependencies. External executables are never run by a status check.
Press Cmd-R to refresh after installing or replacing a program.

Use **Main**, **Settings** or **Both** to save private PNGs of the app
windows and copy the resulting paths. No desktop pixels are sampled.
The configured screenshot shortcut captures Settings on this page.

### Offline tool references

Use the book button above any command or open **Settings → Resources →
Offline tool references**. Search for a name such as “Biber offline
reference” to go straight to that page. Left and Right change tools.
Tab selects the next example. Use Command-C or **Copy** for its exact
text. Escape and Command-W return to the same draft or settings page.
Opening the guide runs no commands and makes no requests. The online
documentation links open in your browser when selected.

## Typst template inputs

The Tinymist preview and Typst PDF exporter have independent settings.
In **Typst tools → Tinymist configuration**, use flat JSON keys. For
example, `{"typstExtraArgs":["--input=mode=draft"]}` sets
`sys.inputs.at("mode")` to `draft`. A separate `"--input", "mode=draft"`
pair works too. The app supplies the entry file and controls preview
connections. Find and the document outline follow the preview’s inputs.

To use the same value for PDFium preview and explicit PDF output, include
`--input=mode=draft` in the Typst compiler arguments as well. Leave it out
for a document that intentionally uses different inputs at export time.

## Typst packages

Press Command-Option-Shift-P or choose **Settings → Resources → Manage
Typst packages**. Use **Installed**, **Available** or **Updates** to narrow
the catalog. A search matches all terms across names, versions, authors,
keywords and descriptions. Use the arrow keys and Return to copy an
import for the latest published release, or the newest installed version
of a local package. The Packages sidebar still shows document imports.

Installed versions come from the Typst folders under Application Support
and Caches. The official catalog loads separately when you open this page
or press Command-R here. You can keep editing or browse local versions
offline. Open the installed versions row to inspect individual copies.
Uninstall asks for confirmation and moves the chosen folder to Trash.
If the folder or manifest changed, the browser refreshes without removing it.

## TeX inside Typst

Click **miTeX** or press Command-Option-M for TeX dollar notation in a compatible Typst file. The active pin defaults to 0.2.7. Enable it for new documents under the Typst settings. Inline `$x$` and display `$ x $` generate ordinary Typst renderer calls. The editor supplies missing imports and retains the original spelling of untouched simple calls. Backticks, comments and code strings are protected. Native Typst equations and ambiguous renderer bindings prevent enabling the mode. The conservative scanner covers common Typst constructs and can decline complex syntax.

In miTeX mode, **TeX tools** has separate switches for checking math and
formatting it. By default TexLab and Badness check the equations. Format
uses the selected TeX formatter on the equations, preserving the surrounding
Typst and the spaces that distinguish display math. Diagnostics point to
the visible math. Turn off **Format embedded miTeX math** to use the
ordinary Tinymist formatter on the Typst document.

Use Control-Space inside an equation for local TeX snippets. Unclosed equations are editable and undoable. Save, export and preview updates resume when the TeX pair closes. Switching notation clears the previous undo history. See [the CLI](CLI.md) for the two text representations and [the offscreen performance measurements](PERFORMANCE.md) for reproducible benchmarks.

## Draw a symbol

Use Draw Symbol from Commands or open the Draw symbol section in Explorer.
Draw one or more strokes, then pick a result to insert at the caret. The
results float over the pad. Drag through a suggestion to start another
stroke. The sidebar keeps the sketch when you switch tabs. TeX and miTeX offer TeX
commands. Standalone LaTeX documents can also add the required package in
the same undo step. The engine name opens the selector for Detexify and
Detypify. Both run locally with the [existing model files](../assets/handwriting).

The optional reference check compares both engines' top eight TeX results
for six sketches. Only this check needs NumPy and ONNX Runtime.

```sh
uv run --no-project --python 3.13 --with numpy --with onnxruntime python3 -B tests/recognition.py --binary out/tiptoptyp-dev
```

## Local grammar and spelling

**Warn about invisible Unicode** in Editor checks the active source independently
of LTeX+. A narrow marker shows an invisible code point without
moving the following text. Click a Unicode row in Problems to select the
character. The check covers mixed-script lookalikes, spaces and directional
controls. It honors diagnostic comment controls and leaves the source intact.

LTeX+ is enabled by default for Typst, LaTeX and BibTeX. The first check
prepares the pinned 19.0.0 server and matching Java runtime from the
repository's archives on Apple Silicon. Run `make ltex` to prepare them
ahead of time. The default service works offline. Java exits after 60
idle seconds while corrections stay available. See [memory and response
times](PERFORMANCE.md) for the effect of enabling grammar.

The bundled server [loads language detection on demand](patches/ltex/README.md).
An explicit document language avoids loading the multilingual detector.
Automatic detection still works and can require more memory. Custom
servers and the original offline repair archives are unchanged.

Under **Grammar & spelling**, choose the document language policy,
Oxford spelling, BibTeX journal checks, idle timeout or a custom launcher.
For a custom server, set the executable first. Command options take
`argv`, `environment` (a JSON object written as text) and `directory`.
LTeX+ configuration takes the server settings directly. Editing this JSON
can change the dictionaries, rules, TeX environments and diagnostics.
An explicit LanguageTool server URL can send prose to that server.
Isolated CLI sessions reject remote grammar checking.

**LTeX+ rule presets** control the checker’s sensitivity. Normal applies
the quieter writing rules. Verbose restores more checks and turns on
LTeX+ picky rules. Custom means the current rule settings differ from both
presets. Selecting a preset keeps the dictionary, language, launcher and
enabled state.

**Resources → All diagnostic presets** changes LTeX+,
Tinymist, TexLab, Badness and the TeX engines in one step. Typst tools
and TeX tools have individual controls. Tectonic and system TeX share
the underfull box warning switch. Invalid configuration sections block
the whole change. Switching presets does not enable disabled services.

Restart retries the current selection. Restore verifies the local archives.
Redownload fetches both official releases over HTTPS after confirmation.
Both repairs verify SHA-256 and stage the files before activation. A repair
preserves the current profile and does not change the selected server mode.

Open Problems to jump to a reported range. **Fix** applies a single
choice, **Fix…** opens alternatives and **Fix all** applies unambiguous,
non-overlapping suggestions in the active file in one edit. Under
Grammar & spelling, use Tab to reach the spelling checklist, arrows to
move, Space to mark words from open windows and Return to add them
together. The personal dictionary is also editable one word per line.

Checks use the mathematical vocabulary in `assets/dictionaries`, the
source language where available and a British English fallback. Set
`% !TeX spellcheck = en_US` to override a TeX file or use `none` to
disable checks there. The markup scanner skips math, code, comments and
technical arguments. Inline formatting keeps sentence context. It does
not expand macros. A finding crossing markup has no automatic edit.

## Problems and Activity

Press Cmd+5 to reopen the last panel. Choose Problems, Terminal or
Activity from its header. Scroll up above the first result or use Cmd+F
to reveal filters. Selected filters stay visible when you scroll.
Problems supports source, severity, rule and search terms. Select a
result to jump to the source or use the arrows and Return. Activity
shows a compact inventory of services. Hover a service for its status
and role. Use the group and state filters to narrow the list. Active
includes work in progress, waiting jobs and failures.

Choose **Memory** in Activity to sample the macOS physical footprint of all
windows and their helpers. The first number is the total in MiB. Hover the
bar for a breakdown, including helpers that don't fit in the row. Refresh
to take a new sample. The timestamp stays fixed until then. A ≥ sign
indicates an incomplete sample. Close the row or leave Activity to clear it.

Each panel keeps its own query, grouping and collapsed sections.
Reset clears the filters. Escape leaves the search field and F6
returns to the editor.

## Verify

[GitHub Actions](../.github/workflows/checks.yml) runs [HOL Blood Scanner](https://github.com/hashgraph-online/blood-scanner)
on the tracked `blood/` package for pushes, pull requests and manual runs.
High and critical findings fail the job. The run summary includes the score,
scan coverage and all severities. The workflow does not submit the package to HOL.

To reproduce a scan of the current commit with the scanner version pinned in
the workflow, run these commands from the repository root. The temporary copy
keeps local build products and downloaded tools out of the scan.

```sh
snapshot=$(mktemp -d) &&
  git archive HEAD blood | tar -x -C "$snapshot" &&
  blood-scanner scan "$snapshot/blood" --fail-on-severity high
```

Run `python3 tests/parity.py` to check the feature inventory against the Rust registries.
Use [the offscreen journey runner](CLI.md#run-a-desktop-journey-without-the-mouse)
to select desktop checks by name and get a report with the build hashes and logs.

Run `make native-scroll-test` from `blood/` to exercise both macOS scrollbar styles,
placement, idle and active thumb visibility, precision wheel bursts, drag
reversal and retirement in hidden windows. Run
`python3 -B tests/scroll_tracks.py --binary out/ttt` for the matching app journeys.
Add `--interactive` for Tinymist. The `undo`, `git_diff_ui`, `versions`,
`save_conflict` and `overleaf_link_ui` journeys check fine scrolling in
the graph and comparison panes. See [the CLI examples](CLI.md#inspect-fractional-scrolling).
These checks leave the system pointer alone. The optional
visible-window journey can also be run with
`python3 -B tests/native_scroll.py --binary out/tiptoptyp-dev`. It requires
macOS input-posting permission and the test window to remain foreground.
Blood viewport captures omit native sibling views, so use the opt-in
`TIPTOPTYP_UI_TRACE=1` bounds trace to inspect their placement separately.

```sh
make test
python3 -B tests/helper_archives.py
python3 -B tests/preview_bundle.py
python3 -B tests/install_dev.py
python3 -B tests/test_journeys.py
make dev
python3 -B tests/helper_shutdown.py
python3 -B tests/helper_shutdown.py --interactive
python3 tests/compile.py
python3 tests/markdown.py
python3 tests/pdf_output.py
python3 tests/pdf_output.py --interactive
python3 tests/pdf_output.py --all-engines --capture
python3 tests/projects.py
python3 tests/tab_strip.py --capture
python3 tests/editor_groups.py --capture
python3 tests/explorer.py --capture
python3 tests/chooser.py --capture
python3 tests/chooser.py --interactive --capture
python3 tests/form_fields.py --capture
python3 tests/form_fields.py --interactive --capture
python3 tests/repository.py --capture
python3 tests/repository.py --interactive --capture
python3 tests/shelves.py --capture
python3 tests/rail_search.py --capture
python3 tests/overleaf_bridge.py
python3 tests/overleaf_sync.py
python3 tests/overleaf.py
python3 tests/overleaf_detach.py
python3 tests/overleaf_link.py
python3 tests/overleaf_link_ui.py --capture
python3 tests/overleaf_files.py
python3 tests/presence.py
python3 tests/overleaf_auth.py
python3 tests/overleaf_queue.py
python3 tests/overleaf_remote.py
python3 tests/reload.py
python3 tests/synctex.py
python3 tests/desktop.py
make window-frame window-input
python3 tests/window_input.py --capture
python3 tests/window_alignment.py --capture
python3 tests/toolbar.py --capture
python3 tests/window_themes.py --capture
python3 tests/theme_gallery.py --capture
python3 -B tests/reference_gallery.py
python3 -B tests/reference_gallery.py --interactive
python3 tests/settings_search.py --capture
python3 tests/reading.py --capture
python3 tests/reading.py --interactive --capture
python3 tests/reading.py --one-hour
python3 tests/shortcuts.py --capture
python3 tests/shortcuts.py --interactive --capture
python3 tests/settings_links.py --capture
python3 tests/settings_links.py --interactive --capture
python3 tests/editlens_ui.py --binary out/ttt-fixtures --capture
python3 tests/downloads.py --capture
python3 tests/downloads.py --interactive --capture
python3 tests/services.py --capture
python3 tests/services.py --interactive --capture
python3 tests/guide.py --capture
python3 tests/guide.py --interactive --capture
python3 tests/tool_profiles.py --capture
python3 tests/tool_profiles.py --interactive --capture
python3 tests/tools.py --capture
python3 tests/tools.py --interactive --capture
python3 tests/template_inputs.py --capture
python3 tests/template_inputs.py --interactive --capture
python3 tests/packages.py --capture
python3 tests/packages.py --interactive --capture
python3 tests/menus.py --capture
python3 tests/palette.py --capture
python3 tests/action_menus.py --capture
python3 tests/appearance.py
python3 tests/comfy.py --capture
python3 tests/comfy.py --interactive --capture
python3 tests/effects.py --capture
python3 tests/effect_gallery.py --capture
make
python3 tests/input_latency.py --binary out/ttt --capture
python3 tests/key_repeat.py --binary out/ttt --interactive
python3 tests/feature_memory.py --binary out/ttt
python3 tests/effects_pacing.py --binary out/ttt --interactive
python3 tests/formatting.py
python3 tests/mitex.py
python3 tests/embedded.py
python3 tests/help.py
python3 tests/handwriting.py
python3 tests/unicode_checks.py --capture
python3 tests/writing.py
python3 tests/panels.py
python3 tests/terminal.py
make ltex
python3 tests/ltex.py
python3 tests/ltex_resources.py
python3 tests/tex.py
python3 tests/biber.py
python3 tests/tex_builds.py
python3 tests/tex_ui.py
python3 tests/tex_warnings.py --capture
python3 tests/previews.py
python3 tests/preview_find.py
python3 tests/preview_fields.py --capture
python3 tests/preview_fields.py --capture --interactive
python3 tests/assets.py
python3 tests/thumbnails.py --capture
python3 tests/resize.py
python3 tests/resize.py --interactive
python3 tests/preview_follow.py
python3 tests/preview_follow.py --interactive
python3 tests/preview_jump.py
python3 tests/preview_jump.py --interactive
python3 tests/preview_links.py --capture
python3 tests/preview_links.py --interactive --capture
python3 tests/equation_tags.py --capture
python3 tests/equation_tags.py --interactive --capture
python3 tests/preview_local_files.py --capture
python3 tests/preview_local_files.py --interactive --capture
python3 tests/undo.py
python3 tests/undo.py --interactive
python3 tests/versions.py
python3 tests/versions.py --interactive
python3 tests/preview_pixels.py
python3 tests/preview_pixels.py --interactive
python3 tests/printing.py
python3 tests/completions.py
python3 tests/completion_details.py --capture
python3 tests/autofix.py
python3 tests/latexdiff.py
python3 tests/labels.py
python3 tests/tex_hints.py --capture
python3 tests/tex_hints.py --interactive
python3 tests/macros.py
python3 tests/equations.py
python3 tests/context.py --capture
python3 tests/sticky.py --capture
python3 tests/syntax.py --capture
python3 tests/imported_themes.py --capture
python3 tests/highlights.py --capture
python3 tests/caret_resize.py --capture
python3 tests/compiler_warnings.py --capture
python3 tests/find.py --capture
python3 tests/filters.py --capture
python3 tests/fonts.py --capture
python3 tests/directional.py --capture
python3 tests/directional.py --capture --interactive
python3 tests/document_fonts.py --capture
python3 tests/project_fonts.py --capture
python3 tests/capture_options.py
python3 tests/settings_hint.py --capture
python3 tests/scenes.py --capture
python3 tests/scene_parity.py --capture
python3 tests/scene_inventory.py --capture
python3 tests/references.py --mactex
python3 tests/rename.py
python3 tests/bibliography.py
python3 tests/citation.py
make fixtures
python3 tests/providers.py --binary out/ttt-fixtures
python3 tests/package_refresh.py --binary out/ttt-fixtures
python3 -B tests/live.py
sh tests/boundary.sh
```

The compiler checks use disposable projects and inspect extracted text when `pdftotext` is installed. The desktop checks use the [ttt command line](CLI.md) to drive the compiled editor on headless Blood UI surfaces with an in-memory clipboard. They run on a Mac with a graphical session and require no Accessibility or system input permission. They check actual control responders, file changes and renderer events. They cannot verify foreground focus, compositor output or hardware input. No desktop images are taken.

One separate [foreground tab journey](CLI.md#foreground-tab-drag) uses the real mouse to check macOS window movement. It requires an explicit `--use-mouse` flag and runs only on disposable windows.

To inspect only the editor viewport, run from the repository root.

```sh
TIPTOPTYP_UI_TRACE=1 blood/out/tiptoptyp-dev --pdfium --ui-screenshot-exit docs/ui-snapshots/theme-fixture.typ
```

This writes a private PNG in `.tiptoptyp/screenshots/blood`. The capture includes document pages. Check the renderer report and the optional bounds trace to verify the backend and placement. The boundary check scans project code and links the app-owned services independently of Blood UI.

## Overleaf

Overleaf opens in a dedicated macOS WebKit window. Each saved working
copy has a separate sign-in session. Temporary sessions use a disposable
store. If you previously used a Chromium profile, sign in again in WebKit.

Open **File → Connect to Overleaf**, enter the complete project URL,
choose a local folder or accept the automatic folder, and choose Connect.
HTTPS is required except on loopback. Use only projects and hosts you trust.
If prompted, sign in on the site in the separate browser window. Keep that
window open during synchronization. The application does not import other
browser profiles, fill sign-in fields or read cookies.

In a persistent local copy, drop files or a folder on **Files** or a
destination row to import them. The inspector skips links, hidden files,
build outputs and Git exclusions in the dropped tree. Each file can be up
to 50 MiB. Files and folders that already exist stay untouched. In a
normal working copy, only the dropped items can upload. While offline,
open **Connect to Overleaf** and choose **Keep imports local** to withdraw
pending uploads. Files already copied remain on disk. A project linked
through the full folder comparison continues to use its existing setting
for new files.

The Files section reports the connection, outstanding updates and
collaborators. Click a name to place the caret there. Double-click to
follow a collaborator across files while keeping your local selections.
Triple-click or navigate locally to stop. A colored caret and name appear
only when the displayed document matches the version on Overleaf.

The dot beside the project name shows its current status on hover. Temporary
copies are read-only during sign-in, disconnection and incomplete downloads.
A verified file in a persistent copy remains editable offline. Conflicts
require a review before editing or saving the affected file.

Use **Sync workspace with Overleaf** for an existing local folder. The
editor downloads a private copy for review. Select a file to compare its
contents, then choose **Use local**, **Use Overleaf** or **Keep both**.
Local replacement of an existing binary is unavailable. **Keep both**
preserves the local version with a `-local` suffix. **Use Overleaf**
backs up the previous file under `.tiptoptyp/before-link-…`. A change to
either listing or any reviewed input requires a fresh comparison.

**Link and sync** also authorizes uploads of new files in that folder.
When the project has write access, adding a file in Finder or saving a
new file there in another program will upload it. Do not store private
files in a linked folder. The editor skips hidden entries, symlinks, nested
repositories, ignored paths, common keys, build products, and generated
PDFs beside the source. Wait for sync to finish before leaving. New files
added offline are checked after reconnecting. A copied directory needs a
new authorization to upload additions.

In Commands, search for **Forget Overleaf sync** to unlink a saved
working copy. Finish pending edits first. After confirmation the worker
archives sync records under `.tiptoptyp/detached-…`. Local documents and
the remote project remain in place.

Selecting the connection opens its controls. After the first
download, open local project files and pin a preview as usual. Save writes
to the local folder first. An edit remains pending until the hosted editor
confirms the server text. Disconnect pauses the session. Retained folders
can be edited offline. Reconnect fetches the server versions before sending
queued changes. The editor merges separate changes when possible.
**Review changes** compares conflicts side by side. Choose **Keep local**,
**Use Overleaf** or **Edit merge**, then save the draft to confirm.

Control-click a project entry in Files to create documents and folders,
duplicate a saved document, rename or move an entry, or upload an attachment
up to 50 MiB. These operations use the connected project’s write permission.
In a persistent workspace you can queue renames, moves and deletions while
offline. The original stays available until Overleaf confirms the change.
If the affected contents change or you reopen the workspace, select
**Review queued change** in Files. **Forget request** leaves both copies
untouched. Deleting an item needs confirmation. After Overleaf confirms removal the
local copy moves into `.tiptoptyp/overleaf-sync/removed` inside the project.
Files in a removed temporary workspace have the same lifetime as its folder.

Incoming renames and moves follow verified remote identities. Local files
outside that listing stay put, even inside a renamed folder. A destination
collision stops synchronization and keeps both copies. A clean remote
revision maps the selection into the new text and clears stale undo entries.
Unsaved local edits stay in the editor for comparison.

The WebKit helper reuses the repository’s [Overleaf frontend bridge](../src/overleaf_bridge.js).
It relies on the site’s internal interfaces. The automated tests use a
loopback server and temporary WebKit sessions. Live sign-in and the deployed
Cloud frontend need separate verification.

## Projects

Opening a folder without a restored document shows Files and Git together.
If the project has a single top-level `main.typ` or `main.tex`, click its
name in the middle of the window to start editing. A lone Typst or TeX
file also works. When the choice is ambiguous, pick a file in Explorer.
Closing the last tab returns to the folder's own divider positions.

Control-click or right-click a file or folder in Explorer to open its file menu. Use the Files header for actions at the workspace root.
Copy names or full and relative paths. Open local items in a new window.
Drag a local item onto a folder or the Files header to move it. Escape
cancels the drag. Linked projects use the explicit move command.

Drag any section header to reorder Explorer. To do this by keyboard,
search Settings for **Explorer order**, choose a section and use its
position menu. Choose **Reset section order** to restore the default.
Section order is shared across windows. Expansion stays with the section.
Drag anywhere along the dotted divider between sections to redistribute
their height. Scroll to bring a partially visible row fully into view.

Press Command-Option-E for Files, or use Command-F in a focused section.
Files, Contents, Subfiles, Symbols, Packages, Labels and References each
have a separate search button. Use the arrows and Enter to jump. Escape
clears the active search. In TeX you can search Labels by displayed number
and use `=label` in References for an exact key.

File search includes collapsed folders and shows the path to each match.
The existing folder expansion returns when you clear the search. It scans
names only, skips links and private project data, and caps the list at
20,000 entries, 32 nested folders and a 7 MB name and metadata budget.
Explorer follows local additions, removals and renames. A renamed source
of the same type inside the project keeps its tab and draft. Saving a file
through a temporary backup keeps the original path when a replacement
appears there. Moving a project folder on the same volume updates the open
tabs together. Files moved outside the project and managed Overleaf files
require separate review. Use **Refresh workspace** for a manual check.

Open files are watched for changes. A clean tab reloads in place after
another program writes or replaces its file. Closing a tab releases its
watch. If edits conflict, automatic saving stops for that revision and
manual Save offers a comparison. A deleted file stays open and the editor
watches for its return. Use Refresh Workspace to check manually.

Use **Use for Preview** on the main document before editing an included
chapter. Typst and TeX builds include unsaved named files inside the project
without saving them. Command-R publishes beside the main source. Export PDF
lets you choose a different destination. A change to an included buffer
invalidates an in-flight result.

A TeX chapter can begin with `% !TeX root = "main paper.tex"`. The final
root selects the build program with `% !TeX program = xelatexmk`, for example.
TeXShop `TS-program` is supported. Roots must stay inside the open workspace.
Header options, scripts and executable paths are rejected. Adjust the engine
and driver in Settings for projects without directives.

Use latexmk for system TeX projects with a bibliography. Choose pdfLaTeX,
XeLaTeX or LuaLaTeX in TeX settings and configure the separate latexmk,
Biber and BibTeX executables and arguments under TeX tools. A header such as
`% !BIB program = biber` selects the bibliography tool for system TeX.
Direct system builds run the engine twice without a bibliography helper.
Tectonic manages its own reruns and can use the configured Biber.

Problems shows warnings from the final TeX pass and the bibliography log.
Click a location to select its line in an open source file. Document-wide
notices and locations without a matching open file stay read-only. Turn on
**Show underfull box warnings** under TeX tools to include those messages.
The change works with automatic compilation paused. **Output** keeps the
compiler text, including filtered warnings, with a limit of 128 KiB.

On macOS, the editor runs the selected Biber first. If a universal MacTeX
Biber exits with code 255 while extracting its architecture with `lipo`,
the editor retries once with a native copy in the private build folder.
The same rule applies to cache queries. The installation stays intact.
After a failure, open **Output** in Problems or Activity to read or copy
the compiler output. For large logs the viewer keeps the first 32 KiB
and the last 96 KiB and marks the omitted section.

If the default Tectonic bundle and Biber disagree on their control-file
version, the editor looks in Biber’s TeX Live installation for a matching
BibLaTeX package. This uses the private build folder and preserves local
styles. A damaged Biber runtime can retry in a fresh private cache.
A verified build remembers which recovery worked for this source and
toolchain in the profile. Replacing the tools or changing the bundle
causes the editor to check compatibility again. Use
**Clear Biber runtime cache** in Commands to request a reset of the
configured Biber installation’s user cache. Reset requires confirmation.

For TeX navigation, enable SyncTeX and install a TeX distribution with
`synctex` on PATH or in `/Library/TeX/texbin`. Command-Shift-J reveals
the caret in the PDF. Click a location on a rendered page to jump back
to the source. Clicking into a chapter keeps the main source pinned so
that subsequent edits still build the whole document.

## Formatting

Use Option-Shift-F to format the current source. Command-S saves the current
text first and also requests formatting. The second write requires a matching
revision and unchanged disk contents. Autosave, Save All and Vim `:w` keep
literal source. Select Badness, tex-fmt or disabled in TeX settings. The
separate **Format TeX code block** command handles tagged Typst fences,
minted and lstlisting examples through tex-fmt.

Standalone `% fmt: off` and `% fmt: on` comments protect spans in TeX. In Typst
use `//` for the prefix. The `ttt` marker pair also controls diagnostics.
The editor preserves each marker line and the original protected bytes.
Use `diag: off` and `diag: on` to suppress diagnostics only. In Settings,
configure ignored codes separately for Badness and TexLab. Click a current
finding in View → Problems to select its source range.

## Math editing

Right-click inside a formula, Control-click or press Shift-F10 at the caret.
Typst offers the other display mode directly. In TeX, hover over **Convert to…**
or press Right to see the delimiters and environments. Choose by click,
number or Return. Left or Escape returns to the parent. Command-Period then 0 opens
the same choices. TeX conversions move adjacent punctuation across the
delimiter and keep literal labels in reversible comments when unnumbered.
The **Format converted math** setting runs the configured formatter on the
new revision. One undo restores the pre-conversion source.

In TeX Quick Fix, press G to resize the nearest printed brackets. Use 1 for
plain brackets, 2 for automatic sizing, or 3 through 6 for fixed sizes.
Press 4 in the main Quick Fix menu to review switching between
`\to` with braced scripts and `\xrightarrow`. Required imports are part
of the same edit.

## LaTeXdiff

Choose **Create LaTeX Diff** to compare two source files. The newer field
starts with the active TeX file. By default, unsaved edits in that tab and
relative subfiles are included. The output must be a new file. On success
the editor opens it and uses the selected compiler to create a PDF beside
it, preserving an existing PDF. Set an executable, working directory or
JSON environment in Advanced. Custom arguments follow the markup preset.

## Equation numbers in the preview

Point at an equation number on the page to see its source label, reference
count, file and line. Click the card to open the definition. The same
controls work in a detached preview. TeX uses the last successful build's
auxiliary data and Typst uses the equation counter and position. The tag
must be real, searchable text and uniquely identifiable on its page.
A duplicate label, a hidden number or an ambiguous match gets no card.

## TeX refactoring

Command-Period shows actions for the current location. Place the caret
in a use of a local command and press 1 to inline that use or 2 for all
eligible uses in this file. Select part of the source and press 3 to
extract a new command. Name it in the definition window, then select
tokens in the body and click **Make argument** for each parameter.
**Preview** shows the declaration and proposed replacements together.

Press 6 on a numbered reference such as `Lemma 3.12` or `(4.1)` to review
a replacement with `\ref` or `\eqref`. This requires a current build and
a unique matching label. The editor reads the compiler's literal auxiliary
records and checks the counter kind in the project sources, including
included files and shared theorem counters.

Press 5 to add a label at the caret or 9 to add missing labels throughout
the file. Press 7
to comment out unused labels or 8 to unnumber unused equations. The same
file-wide actions are available from the TeX menu. Adjust label prefixes
in Settings, for example `{"section":"heading:","equation":"eq:"}`.

Review proposed changes in a unified or side-by-side diff. Use the left
and right arrows to jump between blocks, Return to apply, or Escape to
cancel. One undo reverses the entire operation. Label checks use literal
TeX declarations and references, including current buffers from input
files. Manually check uses hidden behind dynamically generated commands.

## Source grammars

Scripts and other text files get highlighting from their last extension,
then from the first line when the extension is unknown. An explicit
`.txt` stays plain. Grammar selection affects presentation only. Each
side of a comparison uses its own content. Four-digit line numbers and
larger expand the ruler, including with proportional fonts.

[The catalog](../docs/blood-parity-inventory.md#source-grammars) includes
the aliases used in Markdown and Typst code fences and documentation.
Typst code tags, miTeX and cmarker examples are colored in place. The
editor reads a local table once on demand. Files, builds and language
services keep their original routing. Following a large jump, the text
appears first and colors settle as the preceding context is resolved.
Very long or pathological lines can fall back to plain text.

The bundled `resources/grammars.json` comes from Syntect 5.3.0's
`assets/default_newlines.packdump`. Run `python3 -B grammar_data.py` to
check the table using a local copy of the pinned data. Pass a file path
to select another copy, and use `--write` to regenerate it. This is a
maintainer operation. The app needs neither Cargo nor a Rust process.
Run `python3 -B tests/grammar_tables.py` to check all rule references and
compile the expressions with macOS ICU. Run
`python3 -B tests/source_languages.py --binary out/ttt --capture` with
and without `--interactive` for the rendered editor checks.

## Source hints and documentation

Hover over a symbol or use Command-Shift-K at the caret. Command-Shift-Space
uses the pointer position. Click the card to expand the documentation and
press Escape to dismiss it. Tinymist can show a function signature or a
sampled value. TexLab can show a compact symbol.

In LaTeX, hover over a literal reference to see its definition, even in an
included file. Click a number to visit the definition. Click a label's
reference count to see exactly those uses, then click it again to restore
the previous sidebar. Expand a label in **Labels** for individual jumps.
The square on a section header maximizes it or restores the sidebar.

Search Settings for **label numbers** to move numbers between the text
and the hover card. Counts, author and year summaries and resolved paths
have separate switches. Numbers come from the most recent matching build.
After an edit, unchanged commands can retain their last number until the
next build. Ambiguous images, duplicate definitions, computed file names
and citations without a literal author or editor and year stay unannotated.
Projects with custom graphics lookup rules omit graphics path hints.
The index follows up to 256 local files and 16 MiB of source.

## Bibliographies

Open a `.bib` file and choose **BibTeX** in the toolbar to format it or
adjust bibliography settings. The editor checks syntax and duplicate keys
as you type. Click an issue in Problems to jump to its source. Manual saves
format by default. The lint and save switches are independent. Sorting
entries and sorting fields are both optional. A standalone bibliography
uses the full source area. Pin a paper to keep its preview beside the file.

Use **Import citation** to open a single BibTeX or RIS export or paste an
entry. Review the key, fields and destination before importing. Shift-Enter
adds a line in BibTeX. A manual key takes precedence over the pattern until
you change the pattern or toggle canonical keys. Copy BibTeX uses the
reviewed key without writing any files. Import reuses matching DOI and
arXiv records and refuses conflicting keys. With **Insert citation** on,
Undo restores the selected source text and keeps the bibliography entry.

Enter a DOI, arXiv or zbMATH identifier or paste an article link to look
up a paper. A title or author search displays ranked results. Select a
result to review it. Choose Publisher or zbMATH to change the source.
Back keeps your search and its results. The app sends the submitted query
or link to the selected services. It does not include source text or the
destination path. Press Escape while looking up a citation to cancel.

The default pattern is `camelcase names(1) year title(2)`. Other styles
are `snakecase`, `kebabcase` and `pascalcase`. Use `initials` for given
names and `journal` for venue words. Limits range from 1 to 20.

## Project renames

Place the caret on a label or citation key and press Command-Period.
Use H for a LaTeX label or Y for a citation, including in a BibTeX tab.
For a shared bibliography, pin the intended paper with **Use for Preview**.
The scan follows literal project inputs and includes unsaved buffers.
Escape cancels scanning. Choose **Previous file** or **Next file** in the
review, or press Shift-Tab or Tab. **Apply all** opens changed files as
editable tabs. Each has one undo entry and follows the ordinary autosave
setting. A collision or changed project file prevents the entire edit.

## TeX fixes

Command-Period opens TeX Quick Fix beside the caret. Click a row or
press its letter or number. Escape in a conversion list returns to Quick
Fix. Escape again dismisses it. Moving to another tab or window cancels
the entire choice.
Command-Option-Shift-F runs the enabled rules for the whole source.
Settings → Autofixing controls individual rules and has separate switches
for manual saves and autosave. Both switches start off. A rule marked
**review** may change typography or the interpretation of math.

The editor runs Badness on a private snapshot over stdin. It validates
the returned byte ranges before applying a group. Built-in rules handle
references, bracketed citations and blank lines in display math even if
the provider is unavailable. Diagnostic and combined off markers protect
source from fixes.

## Profiles and editing

Preferences live in `~/Library/Application Support/tiptoptyp-Blood/app.ron`. The Blood editor uses its own profile so the frozen build keeps its settings and last window session. It reads the existing string-to-string RON envelope with the `tiptoptyp.settings.v1` and `tiptoptyp.document_windows` JSON keys. Use `--check-settings [app.ron]` for a read-only preflight or `--data-dir DIR` to use a separate profile. Supplying a startup path skips session restore. Screenshot runs use transient settings.

Use Command-Comma to search settings, Command-Option-Comma to change shortcuts and Command-Shift-P to search both. Finder-style file actions are available from the Explorer context menu. Command-Option-F opens replacement fields. The regex option accepts ICU expressions and numbered replacements such as `$1`. Select a Tinymist mode with `--partial` or `--interactive` or use `--pdfium` for local PDF rendering.

Run `python3 tests/settings.py` for startup validation and `python3 tests/desktop.py --interactive` to repeat the native journeys with Tinymist.

## Markdown and PDF output

Open a Markdown file to preview it with Typst and PDFium. The editor uses the
document folder to resolve image paths. In Settings, search for Markdown
preamble to edit the shared Typst source. Define `render-markdown(body)` to
accept the Markdown string. Reset preamble restores the bundled cmarker and
miTeX setup. The field keeps incomplete groups local while you type. Check
Problems for diagnostics from Typst.

The PDF button and Command-R save a PDF beside the preview source in all
modes. The attached menu identifies the source, the resolved output name and
the preview engine. Use Export PDF As to choose another location or Refresh
preview only for a private render, even while paused. A green check marks
a confirmed save. An amber icon signals that the output is stale or a build
is in progress. A red warning means the attempt failed. Switching backends
and editing preferences only update private preview files.

In Commands, search for **Save PDF** or **Refresh preview only**. Assign a
shortcut to the latter in Settings or send `["command","build.refresh_preview"]`
in a private driver session. The bottom bar marks a stale preview with a
clock and paused updates with a pause symbol. The PDF button tracks the
saved file independently. A one-time refresh leaves automatic updates paused.

## Interactive preview

Hover over a reference in PDFium or Tinymist to see its destination
without leaving the current page. The first hover in a live Typst
preview shares the private PDF index used by Find and Outline. Scroll
in the card to zoom, drag to pan, double-click to fit, or press Escape
to close. Click the page number to navigate the preview.

A PDF opened on its own uses the links embedded in the file. Hover over
a linked reference, footnote or contents entry to see the destination.
Click the printed link, the card heading or the page number to go there.
This works without a TeX or Typst file. A printed reference without a
link annotation has no destination to preview.

In a compiled preview, a matching label shows its reference count. Click the label to jump to
its source. A hyperref citation heading opens a unique BibTeX entry in
the project. Links with an ambiguous target keep page navigation. Web
addresses appear as text without making a network request.

Right-click a source position and choose **Reveal in Preview**. Right-click
a page in the docked or detached preview and choose **Reveal in Source**.
Typst uses the live Tinymist connection and LaTeX uses the compiled SyncTeX
map. The mouse defaults are a double-click in the editor and a single
click in the preview. Each direction also supports Command-click or
Disabled. In Preview settings you can configure the source and page cues
separately with Rings, Pulse or Spotlight, a duration from 250 to 2000 ms,
and a size from 50 to 200%. Rings sends out two ripples in quick succession.
The explicit commands still work with cues
and mouse gestures disabled.

Editing LaTeX keeps the preview at your reading position by default.
Turn on **Follow LaTeX edits** to bring the edited line into view with
SyncTeX. **Follow Typst edits** is independently enabled by default in
Tinymist. Scrolling the preview cancels a pending automatic reveal.
Automatic navigation stays quiet and keeps the keyboard in the editor.

Zooming in can request a sharper Tinymist image of an individual page,
up to 360 ppi and 12 million pixels. The original page size stays fixed
so the text index and click targets still line up. At fit, new documents
start at 144 ppi.

Both Tinymist modes use live buffers, including edits to files included by a pinned document. The editor asks Tinymist for pages in a private directory. Partial mode requests up to two pages at a time. Interactive mode requests up to eight. A bounded texture cache serves repeat visits. Command-Shift-J reveals the source position. Click text on a page to return to the source. Location requests stay on the server’s loopback connection. The editor renders the returned pages in the same Metal scene as the source. The PDFium mode uses a separate compiler job and supports PDF text search, outlines and links.

Hold Command or Control while scrolling to zoom at the pointer. With the
preview focused, use Home and End for the first and last page, + and − for
zoom, 0 for fit, and Escape to return to the editor. Press T to invert
the current Tinymist preview temporarily. Drag the divider to change the
page size while keeping the same row at the top. The preview reuses the
current texture until release. Turn off **Use snapshot during zoom** to
request each Tinymist zoom step immediately and keep one size per page.

With the preview focused, Command-F opens the floating controls. Drag the
header to move them. Enter and Shift-Enter move between hits, including
matches on other pages. Use Outline for headings, or type a page number.
Search highlights are drawn above the rendered pages. For a Tinymist
preview, the first search or outline request compiles a private PDF from
the same revision. Search requires the PDF to match the visible page sizes.
The viewer reports up to 5,000 matches or 8,192 highlight rectangles.

Use Layout → Pop out or dock preview to view the paper in a separate
Blood UI window. Open a PDF or image alongside the designated paper in
Split view. Code shows the open file, and Preview shows the typeset paper.
The two viewers have independent search and navigation controls. The image
header can toggle fit width and dark colors. Opting in follows dark page
appearance and preserves the image’s alpha channel and original file. Return the paper to the split with Dock or close the detached
window. The CLI exposes both the active tab's `preview` and the typesetting
document’s `documentPreview` in `state`.

Hover over an image or PDF in Files for a thumbnail. The same preview
appears over a literal path in Typst `image` or `include`, and in LaTeX
`\includegraphics` or `\includepdf`. Command-Shift-K looks up the call
at the caret. Hovering keeps the active file, selection and pinned preview.
The reader stays within the workspace and limits hover reads to 32 MiB.
It shows the first PDF page and leaves ambiguous TeX paths unresolved.

Use TeX Documentation in Commands to search installed Texdoc manuals.
Select a result to open it in a new tab. The last two actions open an online
search in your browser or start a new local search.

## Caret

The insertion point blinks by default. It stays visible while you type or
move, then blinks every 530 ms. After a minute without movement it stays
solid to save power. Vim block cursors and composition marks stay steady.
Turn off **Settings → Editor → Blink caret** for a steady insertion point.
This setting is independent of editor effects.

## Action effects

Editor effects start on. Typing, indentation and copy send small stars
above the caret. Deleting and cutting draw sparks inward. Undo and redo
sweep in opposite directions. Pasting, commenting and starting a new line
scatter confetti. The effects stay inside the editor.

Open **Settings → Effects** to change these choices or turn off **Editor
effects**. Click the play icon beside an action to preview it without
editing a document. Click the sample below the list to replay it. **Same
effects for all actions** uses the Typing row and retains the other choices.
Cursor trails, lingering particles, shake, flash and glow are optional and
start off. Existing explicit choices are preserved.

Type a name in a style picker to filter the 27 burst, 6 lingering and
12 cursor styles. Each uses the current theme. Wake bends the text behind
the moving caret and Ripple sends rings across nearby glyphs. Select
**Pointer** or **Both** under **Follow** to enable motion from the mouse.
While a key repeats, the previous effect stays visible until the next
animation frame. Text and caret changes go straight to the next frame.

## Appearance

Choose **Light**, **Dark** or **Follow system** in **Settings → Appearance**.
Selecting a light or dark palette also activates that appearance. An explicit
selection here returns this window and project to the shared colors. It
keeps other projects' overrides. Change page appearance independently in
the same pane.

**Blood Light** pairs warm ivory with dark red ink. **Blood Dark** uses
a deep crimson background with amber and coral highlights. Both use Blood red
(`#DC1F3A`) for the active preview eye, build control, caret, selection,
error icons and diagnostic underlines. Small accent and error text uses
a higher-contrast red on the tinted panels and editor.

In Appearance choose **Icons**, **Text and icons** or **Text** and switch
title bar menus on or off. Turn off **Compact layout controls** for five
separate buttons. Narrow windows temporarily group the buttons and shorten
labels. **Editor → Independent dividers** keeps the preview edge in place
when you drag or hide Explorer, even across a visit to a single-pane view.

In **Editor → Custom highlighting rules**, add a word or phrase and
choose its colors, weight and decorations. Preview both appearances
without switching the app theme. The same rule applies in each. Disable
a rule to keep its style for later. Restore defaults brings back the
original TODO and FIXME rules after confirmation. The built-in rules use
bold accent text. Matching brackets, local uses, search matches and snippet
fields use shading. Diagnostics, broken delimiters, links and explicit
style rules can still use an underline.

Compiler errors use Blood red under the offending text. A short message
follows the last visual row. With wrapping off, a gutter marker stays in
view when the message is past the edge. Press **⌘→** to see the line end.
While a check runs, dimmed findings follow edits and folds. Only current
findings can jump to the source.

Imported Sublime and TextMate themes retain token foregrounds, local
backgrounds, bold, italic and underline styles. Scope selectors may
include dot prefixes, ordered ancestors, alternative scopes and exclusions.
Sublime colors can use variables, RGB, HSL, alpha and blends. The shared
interface palette lifts low contrast text toward a 4.5∶1 ratio. Explicit
syntax colors stay under the scheme's control. The global background
never fills individual generic tokens. Use `tests/imported_themes.py`
to check these properties in the rendered editor and Settings.

Open **Typst syntax → Customize** in Appearance to style any of 23 roles.
Select Light or Dark to edit that palette without switching the whole app.
The sample updates as you type a hex color, choose a swatch or drag the
red, green, blue and alpha controls. Return applies a valid draft.
Escape cancels an edit, then returns to Appearance. The editor stays
usable throughout. The same styles appear on pinned lines.
**Default** restores an inherited value. You can also reset the selected
role or confirm a reset of the selected palette. The profile stores weights
from 1 to 1000. With the bundled Hack faces, 600 and above renders bold.

In **Typography**, open **Editor font family** or **Interface font family**
and type to filter installed and project fonts. The menu previews the selected face.
Use Return to accept or Escape to cancel. **Use editor font** shares the
source family with the interface while keeping distinct weights. Choose
**System default** for the interface or **Hack (default)** for the editor
to clear the custom family. The renderer uses the closest available face
for the requested weight and slant. Proportional source fonts use Blood's
measured text positions for the caret, selection and inline hints.

To change the document itself, right-click the `font` argument in
`#set text(font: "Georgia")` or put the caret there and press Shift-F10.
Type to filter **Document font**, then press Return. This edits only the
family inside the quotes in one undo step. Computed values, fallback
lists and local `#text(...)` calls keep the normal editor menu.

For Typst and Markdown, the editor looks for OpenType and TrueType files
and collections inside the workspace. **Refresh Workspace** picks up
additions, removals and replacements. The menus, both Typst preview engines,
table samples and PDF exports share the discovered directories. The CLI
uses the input file's directory as its workspace. Existing font paths
remain available. These fonts stay local to the app.

Discovery skips symlinks and common caches. It stops at 100,000 entries,
2,048 faces or 64 KiB of directory names and ignores files over 128 MiB.
It skips the filesystem root and paths containing a colon, the path list
separator on macOS. Typst itself searches the supplied directories
recursively. A collection can supply multiple document families. For the
editor and interface, Blood UI can bind the first face of each local file.

The window tint is translucent by default. **Background opacity** adjusts
the tint. For **Window effect**, choose **Soft blur** for a frosted backdrop,
**Glass** for the system glass material or **Off** for plain transparency.
**Effect strength** controls the radius for Soft blur (0 to 50) and the
material opacity for Glass. Glass remains the default. The two fades can
run in different directions. An opaque window suspends both effects.

Soft blur uses optional macOS compositor interfaces, resolved at runtime
by the Blood UI host. Only the app's own window number is passed to the
system. No pixels behind the app are read. A missing variable blur filter
falls back to uniform blur at the stronger endpoint. If the system cannot
set that radius, the clear window keeps the requested tint alone.

Turn on **Settings → Appearance → Window → Reduce HDR highlights**
if bright windows show through too strongly. **Background white level**
starts at 80% and accepts 50–100%. The setting applies while Soft blur
or Glass is active. It requests standard dynamic range where supported,
limits bright colors in the shared tint and attenuates the background
behind it. At 100% the range request remains and attenuation stops.
The editor and matching Comfy paper, including the Appearance sample,
share this setting. Text, images and opaque document fills keep their
colors. Switching reduction off restores native presentation. This
control leaves display settings unchanged.

In **Settings → Appearance → Page appearance**, turn on **Separate
Comfy by theme** to choose **Off**, **Light**, **Dark** or **Both**
independently for background and text. The first time you enable this,
both themes inherit your shared switches. **Toggle comfy preview** then
changes only the current interface theme. Turn the option off to restore
your shared switches. Your separate choices stay saved.

With **Comfy background** and matching
light or dark pages the paper shares the editor’s window tint, including
its opacity and fade. Document ink and colored page fills stay visible.
Turning Comfy off or choosing the opposite page appearance restores
opaque paper.
Control-Command-F toggles full screen.
The editor temporarily uses an opaque background there and restores the
current choices on exit.

The editor shares tiptoptyp’s built-in theme palettes and Hack fonts. Click the small ttt button to switch the current window’s color scheme or import a Sublime or TextMate scheme. Use `--ui-theme catppuccin-latte` or `--ui-theme catppuccin-mocha` for reproducible light and dark launches. Use the Preview commands for zoom, fit, page changes and navigation history. Click a sidebar header to collapse or expand it.

Toggle a Typst, TeX or Markdown fold with Command-Option-L or its gutter
arrow. Command-Option-T toggles sticky context. Headings, enclosing blocks
and multiline function signatures stack at the top as you scroll. A wrapped
header keeps all its visual lines. Each row slides away at the end of its
scope. Click any visible header to jump to that line.

Right-click or Control-click in the source, or press Shift-F10 to open the editor menu. Add Shift to collapse all and use Command-Option-Shift-E to expand all. Type a snippet prefix such as `mk`, then Tab to expand it. Tab and Shift-Tab move between numbered fields. Escape ends linked editing. Presets and custom entries have separate lists. An enabled matching custom prefix takes precedence in the same context.

For the standard split fixture, `tests/alpha.m` compares the title, sidebar and status alpha against the maintained app-only gallery. It checks the editor and Comfy paper against the requested window tint. `tests/comfy.py` measures both surfaces at the same height, including during a fade. The blur effect belongs to the compositor and is not part of the captured framebuffer.

The first source with a preview stays visible as you open more tabs.
Click the eye beside another source to pin it or choose **Follow active
document** in Commands to change the preview as you change tabs. Closing the
preview source chooses the first remaining file that can be built.

Use two-finger scrolling over the tab strip or open **All tabs** to reach
hidden documents. Drag a title, its eye or its close button to move the
whole tab. The neighboring tabs slide aside to show where it will land.
Only a click in place activates a button. Pause near either edge
to scroll. Drag well away from the strip or press Escape to cancel.
Middle-click a title to close it. Double-click a title
to rename its file or choose where to save an untitled document.

The File, Edit, View, Help, Build, Layout, tabs and theme menus open
inside the editor. The command palette and Settings selectors use the
same controls. Type to filter, use the arrow keys to select a row, then
press Return. Escape or a click away dismisses the menu. Switching to
another tab or window drops any pending press. A terminal keeps keyboard
focus when you finish using the palette.

Snippet insertion, templates, local workspaces, file encodings, Git actions,
writing suggestions, definitions and TeX manuals also use inline menus.

**Import text using encoding** previews a legacy file in the current window.
Opening a file that fails UTF-8 validation also brings up this panel. Choose
a source encoding with the pointer or arrow keys. Page Up and Page Down
move through the read-only preview. A valid decoding can still be the wrong
one, so check the text before pressing Return. The resulting UTF-8 copy is
unsaved and has no path. The original bytes stay untouched. Run
`python3 tests/encoding.py` to check all twelve choices and the shared Rust
fixtures.

Click the status bar for a scrollable history. Copy or Return copies the
selected message and keeps the list open. Floating messages have a shadow
around the lettering. Hover to hold them and click × to dismiss the stack.
Inside a form, Escape dismisses the active dropdown first so you can continue
editing the draft. A modal question or form discards input sent to the
windows behind it. A new click or shortcut works as soon as the form closes.

Settings opens in a separate window. Command-F selects the search field.
Use Up and Down to choose a result, then Return to focus it. Press Space
to toggle a switch. Category changes retain the query and selection.
Entering a complete preference key such as `line_wrap` or
`tex.formatter` and pressing Return edits it directly.
**Comment controls** has separate off and on fields for both features,
formatting and diagnostics. Searching for a marker such as `%fmt:on`
also finds the section. Only distinct, valid markers are applied.

The braces button shows the shared settings JSON. Command-F searches
inside it and Command-S saves a valid draft. Switch to the form and
back without losing edits. If another change makes a draft stale, copy
your changes and use Reload to read the current preferences.

The Snippets and Templates sections support adding, editing, duplicating and removing entries, and restoring the bundled lists. For an isolated Settings viewport, add `--ui-snapshot-scene settings-window` to the screenshot command.

Control-Space opens completions at the caret. Typing a word also requests
suggestions after a short pause. Use the arrow keys, Page Up and Page Down
to navigate. Accept with Tab, Return or a click. Escape dismisses the list.
In TeX, a completion or snippet can add a required package to the preamble
in the same undo step as the inserted text.

In Typst, type inside the `font` argument of `text` or `#set text` to see
available families. Each visible name uses its own face when the UI can
load it. Enter `#sym.` to see glyphs and Unicode code points from Tinymist.
Tagged `tex` and `latex` blocks, miTeX input literals and projected dollars
also suggest TeX commands and macros defined in the document. A completion
in the middle of a name preserves the surrounding quotes or delimiters.

Enable Vim in Settings or use Toggle Vim Mode. See the [modal commands](../docs/keyboard-shortcuts.md#vim-mode). Typing a mapped prefix waits 750 ms for the next key. Vim mappings and other multiline JSON fields apply with Command-Return. Control-W followed by a direction moves between the sidebar, editor, preview and bottom panel.
## Terminal

Open View → Terminal with Control-Backtick. Command-5 hides or restores the
panel. Command-Option-5 maximizes it. The first pane opens a login shell in
the current workspace. Numbered buttons switch panes, plus adds one, power
closes the current shell and refresh replaces it. Each window has up to eight
sessions. Command-F searches scrollback, Enter steps through results and Escape
closes the search. Control-C interrupts a foreground process. Command-C copies
a selection. A multiline paste requires confirmation.

For a screenshot with synthetic terminal output, use
`--ui-snapshot-scene terminal-panel --ui-screenshot-exit`. For real PTY
input and output, see [Terminal sessions](CLI.md#terminal-sessions).
## Local Git

Expand Git in Explorer or press Command-Option-G. Setup changes only the
selected repository’s author, origin and private exclusion file. In an
existing repository, click the branch to see its upstream, fetch, pull
or push. Click or right-click a changed file for review and staging.
With a document open, short lists yield spare room to clipped rows, so
Git can show more changes and recent commits. With just a folder open,
Git also expands to fit recent commits, using at most half the available
height when Files is visible. Drag the divider to keep your preferred split.

In Files, a dot on a folder means it contains Git changes. A shaded letter
marks a staged change. Plain letters mark work still outside the index.
Both appear when a file also changed after staging. Hover a mark to read
its meaning.

Click anywhere on the colored strip left of the line numbers to review
that change. This works on wrapped lines and the visible end of a change
that starts above the viewport. Green means added, blue means modified
and a red dash marks a deletion. The same colors appear beside the editor
scrollbar. Click a mark on the right to jump there, or drag the top of
the thumb to the mark to see the change in context. The map accounts for
pinned headings, folded sections and the minimum thumb size on long files.

In the inline review, the left and right arrows step between changes.
Switch between unified and side-by-side review if there is enough room.
Press Escape to dismiss the review or Return to open the full comparison.
Double-clicking a changed text file also opens the full comparison.

Select and copy from the original on the left, or edit on the right.
Wrapped lines stay aligned as you scroll. Click or drag along the colored
strip on the right to jump between changes.
Command-Option-S stages the current change, Command-Option-U unstages it and
Command-Option-R reverts it as an undoable edit. Use the up and down arrows
with Command-Option to move between changes.

With an AI provider selected, focusing an empty message field requests a
suggestion after a short pause. Turn off **Suggest Git commit messages**
in **Settings → AI assistant** to keep Git entirely manual. This can be
done before selecting a provider.

* If something is staged, the request includes staged change types,
  workspace-relative names and bounded excerpts of changed lines from
  the reviewed Git blobs. Later edits to those files stay local.
* Otherwise it includes only saved change types and names. No working
  tree contents, author, commit log or remote URL are added.
* At most 32 names, 12 text files and 16 KiB of changed lines are used.
  Hidden and common private paths are excluded. The filters cannot
  detect every secret. Disable the feature for confidential projects.

If the diff exceeds Apple’s context window, Tiptoptyp retries once on this
Mac with only the same reviewed file names and statuses.

The faint text is a proposal. Use **Tab** or **Use suggestion** to put it
in the field. You can edit or undo this like any other insertion.
The circular arrow requests another message. Escape dismisses the
suggestion. Typing immediately cancels it. Nothing is staged or committed
by generating or accepting a suggestion.

Type a commit message at the top of Git. Return adds a line. The field
grows to four lines and scrolls for longer messages. Escape
returns to the editor and keeps the draft for this workspace. Check the
file count on the button, then click it or press Command-Return. If any
paths are staged, only those paths are committed. Otherwise the button
offers to stage and commit all eligible saved changes. Save edits before
whole-file operations. Fetch, push and pull are available in the Git menu. The [CLI guide](CLI.md#git) covers automated review and testing.
## GitHub setup

Choose Connect GitHub from the Git menu. The app verifies its own copy
of GitHub CLI using the repository's pinned manifest. Use Sign in to GitHub
and copy the device code from the Git section. Open GitHub to approve
access in your browser. Check the account shown in the panel before choosing
Create on GitHub. New repositories default to private. Creation connects
an empty remote. Commit and push are separate actions.

If a request is interrupted, choose Connect GitHub, then Retry connection.
The app verifies the original account and repository before connecting it.
It keeps credentials and recovery data outside the workspace.

For offline testing, run `make fixtures`, then `python3 tests/github.py` and
`python3 tests/github.py --ui` from this directory. The test binary uses only
the simulated provider. Development and release builds exclude that override.
## Tables and math grids

Use Edit → New table or put the caret in a literal table, array, matrix,
vector or cases expression and choose Edit table at cursor. The draft opens
in a separate Blood UI window. Apply replaces the original range in one
history step. Cancel discards the draft. Open documents keep their own state.
Locked cells use the configured compiler in a private project mirror.

Click the row or column heading to select it. Shift extends the rectangle.
Option-arrow moves between cells. Tab moves between Typst and math cells.
In ordinary TeX tables Tab inserts indentation. The format menu edits Typst
styles and spans. Use the Background menu to preview swatches, then choose
a color for the selected cells or the whole table. The footer identifies
the selected range, including selections made in reverse order. Press
Command-Return to apply the draft. Import Markdown accepts one table
and escapes Typst markup.
TeX layouts keep their original wrappers during cell edits. Required packages
are added at Apply. A fragment without a preamble reports missing imports.
