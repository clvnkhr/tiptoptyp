# Keyboard coverage (todo 176)

There are 79 configurable application actions. The original 76 and Terminal have
collision-free defaults on macOS and other platforms; New Table and Edit Table
are initially unbound and available in the Edit menu. Open **Settings → Keyboard shortcuts**
or press Primary+Alt+, to search, change, disable or reset bindings. Primary
means Command on macOS and Control elsewhere; Alt means Option on macOS.
Existing saved overrides still take precedence, including intentionally
disabled actions. Native menu equivalents use the same effective bindings.

This item covers application/document/workspace commands, not a separate
global chord for every Settings checkbox or every per-item dialog button.

New bindings (modifier order is interchangeable):

| Action | Default |
| --- | --- |
| Toggle Panel (Problems / Terminal) | Primary+5 |
| Toggle Terminal | Control+` |
| Keyboard shortcuts | Primary+Alt+, |
| Toggle miTeX notation | Primary+Alt+M |
| Use active tab for preview | Primary+Alt+P |
| Toggle fold at caret | Primary+Alt+L |
| Collapse all folds | Primary+Alt+Shift+L |
| Expand all folds | Primary+Alt+Shift+E |
| Next match | Primary+G |
| Previous match | Primary+Shift+G |
| Replace current match | Primary+Alt+Enter |
| Replace all matches | Primary+Alt+Shift+Enter |
| Toggle case-sensitive search | Primary+Alt+C |
| Toggle regular expressions | Primary+Alt+X |
| Previous preview page | Primary+PageUp |
| Next preview page | Primary+PageDown |
| Toggle fit preview width | Primary+Alt+W |
| Search Explorer | Primary+Alt+E |
| Focus Editor | F6 |
| Refresh workspace | Primary+Alt+Shift+R |
| Status history | Cmd+Option+Shift+H on macOS, Ctrl+Alt+H on Windows and Linux |
| Toggle line wrapping | Primary+Alt+Z |
| Toggle line numbers | Primary+Alt+N |
| Toggle sticky context | Primary+Alt+T |
| Reset interface scale | Primary+0 |
| Window color | Primary+Alt+B |
| File menu | Primary+Alt+F1 |
| Edit menu | Primary+Alt+F2 |
| View menu | Primary+Alt+F3 |

Previously unassigned commands now also have defaults: Rename uses F2,
Packages uses Primary+Alt+Shift+P, Git uses Primary+Alt+G, and Reveal in preview
uses Primary+Shift+J. Fullscreen uses Control+Command+F on macOS and F11 on
other platforms. All of the original file, edit, build, window, tab and hunk
bindings remain available.

## Routing and availability

New actions resolve the most-specific binding against the whole catalog
before dispatch: for example Packages must not become Use active tab for
preview. Commands are consumed once, respect current bindings and do not
fall through into text editing. Document actions do not run behind child
windows, a file transaction or a pending process close. Shortcut-editor access
and interface-scale reset remain usable from child windows.

- Preview-source selection applies only to Typst tabs. Re-selecting the
  explicit preview source does not restart Tinymist or compile again.
- Folding requires a Typst editor with line numbers enabled. The nearest
  enclosing fold is toggled; collapsing moves a hidden caret to its visible
  header. Folding never changes the source or undo history.
- Find navigation uses the current query. With no query it opens Find.
  Replace shortcuts first expose hidden Find/Replace fields; a subsequent
  invocation performs the visible replacement through the same edit path as
  the buttons. Case and regular-expression toggles invalidate search results.
- Page navigation and fit-width apply to the raster/PDF/image viewer. When
  an asset tab is active, these controls affect that asset, not pinned Typst
  output. The interactive web preview retains its own controls.
- Explorer search opens the panel and requests focus once. Display toggles
  use the normal persisted/shared Settings update path.

New dispatch only examines actual key events, with a fixed-size action
catalog. No idle repaint timer, background worker or per-frame disk I/O was
added. Folding prepares cached source structure only on command invocation.
These changes are not expected to have a material performance impact; no
unrelated benchmark was used to claim a speedup.

Regression tests cover catalog uniqueness and defaults on both platforms,
effective overrides, cross-action chord specificity, modal/empty guards,
Find/Replace safety, fold/caret/source invariants, and bounded independent
asset page navigation. See also [tab and gutter verification](tabs-and-git-hunks.md).

When Terminal input has focus, raw Control keys (including Ctrl+C, Ctrl+D,
Ctrl+R and Ctrl+Z), Tab, Escape and arrows go to the shell. The Panel and Terminal
toggles remain available. macOS Command menu actions remain host commands. Copy/paste
uses Command+C/V on macOS and Ctrl+Shift+C/V elsewhere.

## Vim mode

Enable **Vim mode** in **Settings → Editor**, or run **Toggle Vim Mode** from
the command palette. The label at the far left of the status bar shows the
active mode. Vim keys apply to the focused source editor. Configure global
shortcuts under **Shortcuts** and modal sequences under **Editor → Vim key bindings**.

| Task | Keys |
| --- | --- |
| Enter Insert, append, or open a line | `i`, `I`, `a`, `A`, `o`, `O` |
| Replace characters or return to Normal | `r{char}`, `R`, `Esc`, `Ctrl+[` |
| Move, with an optional count | `h j k l`, `w b e`, `W B E`, `0 ^ $`, `gg G`, `%` |
| Find a character on the line, then repeat | `f t F T`, `;`, `,` |
| Select characters or lines | `v`, `V` |
| Delete, change, or yank | `d c y` with a motion or text object, or `dd cc yy` for whole lines |
| Edit around the caret | `x`, `X`, `D`, `C`, `p`, `P`, `J`, `gJ`, `~` |
| Undo, redo, or repeat a change | `u`, `Ctrl+R`, `.` |
| Find text or the word at the caret | `/`, `?`, `n`, `N`, `*`, `#` |
| Switch tabs | `gt`, `gT`, `:bn`, `:bp` |
| Jump to an indexed definition, references, a file, or hover help | `gd`, `gr`, `gf`, `K` |
| Visit diagnostics or Git changes | `[d`, `]d`, `[c`, `]c` |
| Comment, format, or fold | `gcc` or Visual `gc`, `gq`, `za`, `zM`, `zR` |
| Page or position the current line | `Ctrl+F/B/D/U`, `zt zz zb` |
| Move focus left, down, up, or right | `Ctrl+W` then `h/j/k/l` or the arrow keys |
| Cycle visible panels forward or backward | `Ctrl+W w`, `Ctrl+W W` |
| Write, close a tab, or quit tiptoptyp | `:w`, `:q`, `:wq`, `:qa` |
| Open a file, jump to a line, or compile | `:e path`, `:42`, `:make` |

Use `iw` and `aw` for words, `ip` and `ap` for paragraphs, or `i` and `a`
with delimiters such as `(`, `{`, `[`, and quotes. For example, `ci{` changes
the contents of a brace pair. The unnamed register follows you between tabs.
Source searches use regular expressions and wrap. File and tab commands use
tiptoptyp’s usual save and close flows.

In Explorer, `Ctrl+W j/k` moves through section headers in your configured
order. Enter toggles the focused section and Tab reaches its controls.
In the bottom panel, `Ctrl+W h/l` moves between Problems, Terminal, and
Activity. `Ctrl+W k` returns to the main area. In Terminal, `Ctrl+W .` sends
a literal Control+W to the shell. Normal mappings that start with `<C-w>`
also apply in the panels.

Key mappings use a mode prefix and the replacement key sequence. For example,
`{"insert:jk":"<Esc>","normal:H":"0","normal:L":"$"}`. Mappings are
nonrecursive. Map a sequence to an empty string to disable it. Multi-key
prefixes wait briefly before falling back to the original keys. The keymap
accepts `normal:`, `insert:`, `visual:`, `operator:`, and `replace:`.

## References and disk changes

Click a TeX label’s reference-count hint to find its uses. Click it again
to restore Explorer. The Command Palette also offers **Show or hide
references at caret**.

Right-click a TeX label, reference, citation, or BibTeX key and choose the
rename action. The same actions are in Quick Fix and the Command Palette.
Review the changes per file and save the affected tabs after accepting.

**Review changes on disk** opens the same comparison as a conflicting
manual save. Choose the disk version, keep the editor version, or review
and edit a merge. The merge uses the last saved text as its common base.
