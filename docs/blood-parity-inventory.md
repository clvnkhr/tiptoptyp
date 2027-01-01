# Rust to Blood inventory

[Feature assessment and open items](blood-parity.md)

This is a reproducible source audit. A source reference or test name is not a test result.

## Desktop journeys

All 97 individual [Rust journey names](../scripts/test-desktop-ui.py), excluding the two group names `all` and `tex`. The closest Blood checks cover the behavior described in the feature assessment. No claim of identical event sequences is implied.

| Rust journey | Area | State | Closest Blood checks |
|---|---|---|---|
| `activity` | Problems and Activity | Port | [panels](../blood/tests/panels.py), [ltex](../blood/tests/ltex.py) |
| `arxiv_tables` | Tables, grids, samples and TeX math workbench | Port | [tables](../blood/tests/tables.py), [form_fields](../blood/tests/form_fields.py) |
| `background` | Theme choice, light and dark, imported and per-window themes | Port | [appearance](../blood/tests/appearance.py), [theme_gallery](../blood/tests/theme_gallery.py), [window_themes](../blood/tests/window_themes.py), [imported_themes](../blood/tests/imported_themes.py) |
| `background_fades` | Alpha, glass, soft blur and gradients | Native | [appearance](../blood/tests/appearance.py), [window_alignment](../blood/tests/window_alignment.py), [comfy](../blood/tests/comfy.py) |
| `citation_import` | Citation import, search and destination | Port | [citation](../blood/tests/citation.py), [providers](../blood/tests/providers.py) |
| `closing` | New windows, close, restore and window manager shortcuts | Native | [window_themes](../blood/tests/window_themes.py), [window_input](../blood/tests/window_input.py), [resize](../blood/tests/resize.py), [helper_shutdown](../blood/tests/helper_shutdown.py) |
| `command_palette` | Palette, selection context and aliases | Port | [palette](../blood/tests/palette.py), [menus](../blood/tests/menus.py), [action_menus](../blood/tests/action_menus.py), [ai_edits](../blood/tests/ai_edits.py), [ai_offline](../blood/tests/ai_offline.py), [apple_model](../blood/tests/apple_model.py), [settings_search](../blood/tests/settings_search.py), [overleaf_detach](../blood/tests/overleaf_detach.py) |
| `comment_controls` | Diagnostic and formatting controls | Port | [formatting](../blood/tests/formatting.py), [settings_search](../blood/tests/settings_search.py), [writing](../blood/tests/writing.py) |
| `comment_controls_settings` | Diagnostic and formatting controls | Port | [formatting](../blood/tests/formatting.py), [settings_search](../blood/tests/settings_search.py), [writing](../blood/tests/writing.py) |
| `completion` | Completions and snippet insertion | Port | [completions](../blood/tests/completions.py), [completion_details](../blood/tests/completion_details.py), [document_fonts](../blood/tests/document_fonts.py), [mitex](../blood/tests/mitex.py), [desktop](../blood/tests/desktop.py) |
| `context_menu` | Inline menus, right-click, flyouts and dismissal | Port | [menus](../blood/tests/menus.py), [action_menus](../blood/tests/action_menus.py), [window_input](../blood/tests/window_input.py), [context](../blood/tests/context.py), [scene_parity](../blood/tests/scene_parity.py) |
| `controls` | Preview controls, pop-out, fit, pages and history | Port | [previews](../blood/tests/previews.py), [resize](../blood/tests/resize.py), [preview_fields](../blood/tests/preview_fields.py), [gestures](../blood/tests/gestures.py) |
| `diagnostic_fix` | Liquid selection checks and suggested repairs | Deferred | — |
| `diagnostic_fix_setup` | Liquid selection checks and suggested repairs | Deferred | — |
| `diagnostics` | Successful compiler warnings, failures and output | Port | [compiler_warnings](../blood/tests/compiler_warnings.py), [retention](../blood/tests/retention.py), [tex_warnings](../blood/tests/tex_warnings.py), [tex_ui](../blood/tests/tex_ui.py) |
| `dialogs` | Inline menus, right-click, flyouts and dismissal | Port | [menus](../blood/tests/menus.py), [action_menus](../blood/tests/action_menus.py), [window_input](../blood/tests/window_input.py), [context](../blood/tests/context.py), [scene_parity](../blood/tests/scene_parity.py) |
| `dictionary_batch` | Harper and personal dictionary | Port | [writing](../blood/tests/writing.py) |
| `drawing` | Drawing and symbol recognition | Port | [handwriting](../blood/tests/handwriting.py), [recognition](../blood/tests/recognition.py) |
| `editing` | Keyboard input, selections, indentation and pairing | Port | [editor](../blood/tests/editor.py), [desktop](../blood/tests/desktop.py), [window_input](../blood/tests/window_input.py), [key_repeat](../blood/tests/key_repeat.py), [caret_resize](../blood/tests/caret_resize.py) |
| `editor_preferences` | Syntax, guides, local uses and literal highlights | Port | [syntax](../blood/tests/syntax.py), [editor](../blood/tests/editor.py) |
| `effects_pacing` | Action feedback and trails | Port | [effects](../blood/tests/effects.py), [effect_gallery](../blood/tests/effect_gallery.py), [effects_pacing](../blood/tests/effects_pacing.py), [water](../blood/tests/water.py), [water_pacing](../blood/tests/water_pacing.py), [input_latency](../blood/tests/input_latency.py), [key_repeat](../blood/tests/key_repeat.py) |
| `empty` | Launch, recent workspaces, empty workspace and switching roots | Port | [desktop](../blood/tests/desktop.py), [projects](../blood/tests/projects.py), [reload](../blood/tests/reload.py), [repository](../blood/tests/repository.py) |
| `explorer_files` | File and folder operations | Port | [explorer](../blood/tests/explorer.py), [shelves](../blood/tests/shelves.py), [chooser](../blood/tests/chooser.py), [inline_edits](../blood/tests/inline_edits.py) |
| `explorer_scroll` | Explorer panes, search, drag and file tree | Port | [explorer](../blood/tests/explorer.py), [desktop](../blood/tests/desktop.py), [shelves](../blood/tests/shelves.py), [rail_search](../blood/tests/rail_search.py), [toolbar](../blood/tests/toolbar.py), [repository](../blood/tests/repository.py), [scroll_tracks](../blood/tests/scroll_tracks.py) |
| `explorer_toggle` | Explorer panes, search, drag and file tree | Port | [explorer](../blood/tests/explorer.py), [desktop](../blood/tests/desktop.py), [shelves](../blood/tests/shelves.py), [rail_search](../blood/tests/rail_search.py), [toolbar](../blood/tests/toolbar.py), [repository](../blood/tests/repository.py), [scroll_tracks](../blood/tests/scroll_tracks.py) |
| `file_versions` | macOS version history and restoration | Native | [versions](../blood/tests/versions.py) |
| `find` | Find and replace | Port | [find](../blood/tests/find.py), [desktop](../blood/tests/desktop.py), [settings_search](../blood/tests/settings_search.py) |
| `focus` | Marked text, keyboard focus and input ownership | Native | [editor](../blood/tests/editor.py), [window_input](../blood/tests/window_input.py), [shelves](../blood/tests/shelves.py), [panels](../blood/tests/panels.py), [find](../blood/tests/find.py), [filters](../blood/tests/filters.py), [previews](../blood/tests/previews.py), [preview_fields](../blood/tests/preview_fields.py), [directional](../blood/tests/directional.py), [settings_fields](../blood/tests/settings_fields.py), [chooser](../blood/tests/chooser.py), [form_fields](../blood/tests/form_fields.py) |
| `folding` | Folding, sticky context, wrap and gutter | Port | [sticky](../blood/tests/sticky.py), [editor](../blood/tests/editor.py), [desktop](../blood/tests/desktop.py), [key_repeat](../blood/tests/key_repeat.py) |
| `git_github` | GitHub setup and sign-in | Native | [github](../blood/tests/github.py), [github_fixture](../blood/tests/github_fixture.py) |
| `git_hunks` | Git diff editor, hunks and undo comparisons | Port | [git_ui](../blood/tests/git_ui.py), [git_diff_ui](../blood/tests/git_diff_ui.py), [undo](../blood/tests/undo.py), [versions](../blood/tests/versions.py) |
| `git_setup` | Git setup, status, history and remotes | Port | [git](../blood/tests/git.py), [git_ui](../blood/tests/git_ui.py), [repository](../blood/tests/repository.py), [ai_commit](../blood/tests/ai_commit.py), [apple_model](../blood/tests/apple_model.py), [packaged](../blood/tests/packaged.py) |
| `harper_math_prose` | Harper and personal dictionary | Port | [writing](../blood/tests/writing.py) |
| `harper_settings` | Harper and personal dictionary | Port | [writing](../blood/tests/writing.py) |
| `images` | Opened images and PDF assets | Port | [assets](../blood/tests/assets.py), [preview_links](../blood/tests/preview_links.py) |
| `ime` | Marked text, keyboard focus and input ownership | Native | [editor](../blood/tests/editor.py), [window_input](../blood/tests/window_input.py), [shelves](../blood/tests/shelves.py), [panels](../blood/tests/panels.py), [find](../blood/tests/find.py), [filters](../blood/tests/filters.py), [previews](../blood/tests/previews.py), [preview_fields](../blood/tests/preview_fields.py), [directional](../blood/tests/directional.py), [settings_fields](../blood/tests/settings_fields.py), [chooser](../blood/tests/chooser.py), [form_fields](../blood/tests/form_fields.py) |
| `inactive_preview` | PDFium, full and partial Tinymist | Port | [previews](../blood/tests/previews.py), [live](../blood/tests/live.py), [preview_pixels](../blood/tests/preview_pixels.py), [resize](../blood/tests/resize.py) |
| `indentation` | Keyboard input, selections, indentation and pairing | Port | [editor](../blood/tests/editor.py), [desktop](../blood/tests/desktop.py), [window_input](../blood/tests/window_input.py), [key_repeat](../blood/tests/key_repeat.py), [caret_resize](../blood/tests/caret_resize.py) |
| `latexdiff` | LaTeXdiff | Port | [latexdiff](../blood/tests/latexdiff.py) |
| `layout` | Split layout, independent dividers and panel maximization | Port | [resize](../blood/tests/resize.py), [assets](../blood/tests/assets.py), [desktop](../blood/tests/desktop.py), [toolbar](../blood/tests/toolbar.py), [panels](../blood/tests/panels.py), [rail_search](../blood/tests/rail_search.py) |
| `liquid_selection` | Liquid selection checks and suggested repairs | Deferred | — |
| `liquid_streaming` | Liquid selection checks and suggested repairs | Deferred | — |
| `ltex` | LTeX+ and corrections | Port | [ltex](../blood/tests/ltex.py), [writing](../blood/tests/writing.py), [footprint](../blood/tests/footprint.py) |
| `markdown_preview` | Markdown preview and preamble | Port | [markdown](../blood/tests/markdown.py) |
| `math_grids` | Tables, grids, samples and TeX math workbench | Port | [tables](../blood/tests/tables.py), [form_fields](../blood/tests/form_fields.py) |
| `overleaf` | Overleaf authentication and session | Native | [overleaf](../blood/tests/overleaf.py), [overleaf_auth](../blood/tests/overleaf_auth.py), [overleaf_bridge](../blood/tests/overleaf_bridge.py) |
| `overleaf_link` | Overleaf two-way linking and removal | Port | [overleaf_link_ui](../blood/tests/overleaf_link_ui.py), [overleaf_link](../blood/tests/overleaf_link.py), [overleaf_detach](../blood/tests/overleaf_detach.py) |
| `overleaf_local_files` | Overleaf file sync, conflicts, offline work and peers | Port | [overleaf_files](../blood/tests/overleaf_files.py), [overleaf_remote](../blood/tests/overleaf_remote.py), [overleaf_sync](../blood/tests/overleaf_sync.py), [overleaf_queue](../blood/tests/overleaf_queue.py), [presence](../blood/tests/presence.py) |
| `overleaf_session` | Overleaf authentication and session | Native | [overleaf](../blood/tests/overleaf.py), [overleaf_auth](../blood/tests/overleaf_auth.py), [overleaf_bridge](../blood/tests/overleaf_bridge.py) |
| `panels` | Terminal | Port | [terminal](../blood/tests/terminal.py), [terminal_icons](../blood/tests/terminal_icons.py), [desktop](../blood/tests/desktop.py) |
| `parked_panes` | Parking inactive panes | Port | [parking](../blood/tests/parking.py) |
| `partial_cache_edges` | PDFium, full and partial Tinymist | Port | [previews](../blood/tests/previews.py), [live](../blood/tests/live.py), [preview_pixels](../blood/tests/preview_pixels.py), [resize](../blood/tests/resize.py) |
| `partial_dividers` | Split layout, independent dividers and panel maximization | Port | [resize](../blood/tests/resize.py), [assets](../blood/tests/assets.py), [desktop](../blood/tests/desktop.py), [toolbar](../blood/tests/toolbar.py), [panels](../blood/tests/panels.py), [rail_search](../blood/tests/rail_search.py) |
| `partial_preview` | PDFium, full and partial Tinymist | Port | [previews](../blood/tests/previews.py), [live](../blood/tests/live.py), [preview_pixels](../blood/tests/preview_pixels.py), [resize](../blood/tests/resize.py) |
| `partial_zoom_stress` | PDFium, full and partial Tinymist | Port | [previews](../blood/tests/previews.py), [live](../blood/tests/live.py), [preview_pixels](../blood/tests/preview_pixels.py), [resize](../blood/tests/resize.py) |
| `pdf_layout` | Opened images and PDF assets | Port | [assets](../blood/tests/assets.py), [preview_links](../blood/tests/preview_links.py) |
| `pdf_link_preview` | Search preview and inspect PDF links | Port | [preview_find](../blood/tests/preview_find.py), [preview_links](../blood/tests/preview_links.py), [equation_tags](../blood/tests/equation_tags.py), [preview_fields](../blood/tests/preview_fields.py), [preview_local_files](../blood/tests/preview_local_files.py) |
| `pdf_output` | PDF publication, preview versus export and receipts | Port | [pdf_output](../blood/tests/pdf_output.py), [projects](../blood/tests/projects.py), [toolbar](../blood/tests/toolbar.py), [palette](../blood/tests/palette.py), [shortcuts](../blood/tests/shortcuts.py) |
| `pdfium_resize` | PDFium, full and partial Tinymist | Port | [previews](../blood/tests/previews.py), [live](../blood/tests/live.py), [preview_pixels](../blood/tests/preview_pixels.py), [resize](../blood/tests/resize.py) |
| `preview` | PDFium, full and partial Tinymist | Port | [previews](../blood/tests/previews.py), [live](../blood/tests/live.py), [preview_pixels](../blood/tests/preview_pixels.py), [resize](../blood/tests/resize.py) |
| `preview_find` | Search preview and inspect PDF links | Port | [preview_find](../blood/tests/preview_find.py), [preview_links](../blood/tests/preview_links.py), [equation_tags](../blood/tests/equation_tags.py), [preview_fields](../blood/tests/preview_fields.py), [preview_local_files](../blood/tests/preview_local_files.py) |
| `preview_jump` | SyncTeX, source navigation, reveal and follow edits | Port | [preview_jump](../blood/tests/preview_jump.py), [preview_follow](../blood/tests/preview_follow.py), [synctex](../blood/tests/synctex.py) |
| `preview_keyboard` | Preview controls, pop-out, fit, pages and history | Port | [previews](../blood/tests/previews.py), [resize](../blood/tests/resize.py), [preview_fields](../blood/tests/preview_fields.py), [gestures](../blood/tests/gestures.py) |
| `print_pdf` | Print source or PDF | Native | [printing](../blood/tests/printing.py) |
| `problems_focus` | Problems and Activity | Port | [panels](../blood/tests/panels.py), [ltex](../blood/tests/ltex.py) |
| `rectangle` | New windows, close, restore and window manager shortcuts | Native | [window_themes](../blood/tests/window_themes.py), [window_input](../blood/tests/window_input.py), [resize](../blood/tests/resize.py), [helper_shutdown](../blood/tests/helper_shutdown.py) |
| `save_conflict` | Disk conflicts, three-way merge and local reload | Port | [reload](../blood/tests/reload.py), [save_conflict](../blood/tests/save_conflict.py), [undo](../blood/tests/undo.py) |
| `search` | Explorer panes, search, drag and file tree | Port | [explorer](../blood/tests/explorer.py), [desktop](../blood/tests/desktop.py), [shelves](../blood/tests/shelves.py), [rail_search](../blood/tests/rail_search.py), [toolbar](../blood/tests/toolbar.py), [repository](../blood/tests/repository.py), [scroll_tracks](../blood/tests/scroll_tracks.py) |
| `selection_wrap` | Keyboard input, selections, indentation and pairing | Port | [editor](../blood/tests/editor.py), [desktop](../blood/tests/desktop.py), [window_input](../blood/tests/window_input.py), [key_repeat](../blood/tests/key_repeat.py), [caret_resize](../blood/tests/caret_resize.py) |
| `settings_links` | Settings links and foreground browser activation | Native | [settings_links](../blood/tests/settings_links.py), [settings_search](../blood/tests/settings_search.py), [services](../blood/tests/services.py), [guide](../blood/tests/guide.py) |
| `settings_search` | Settings groups, search, JSON, keyboard and help | Port | [settings_search](../blood/tests/settings_search.py), [ai_settings](../blood/tests/ai_settings.py), [apple_model](../blood/tests/apple_model.py), [settings_fields](../blood/tests/settings_fields.py), [settings_hint](../blood/tests/settings_hint.py), [settings](../blood/tests/settings.py), [help](../blood/tests/help.py), [form_fields](../blood/tests/form_fields.py) |
| `snippets` | New documents, templates, snippets and demo files | Port | [desktop](../blood/tests/desktop.py), [completions](../blood/tests/completions.py) |
| `startup_preview` | Launch, recent workspaces, empty workspace and switching roots | Port | [desktop](../blood/tests/desktop.py), [projects](../blood/tests/projects.py), [reload](../blood/tests/reload.py), [repository](../blood/tests/repository.py) |
| `status_notifications` | Floating feedback and history | Port | [status](../blood/tests/status.py), [pdf_output](../blood/tests/pdf_output.py), [projects](../blood/tests/projects.py), [repository](../blood/tests/repository.py), [undo](../blood/tests/undo.py) |
| `tab_drag` | Tabs, drag, reopen and preview pin | Port | [tab_strip](../blood/tests/tab_strip.py), [explorer](../blood/tests/explorer.py), [tab_mouse](../blood/tests/tab_mouse.py), [desktop](../blood/tests/desktop.py), [projects](../blood/tests/projects.py), [editor_groups](../blood/tests/editor_groups.py), [save_io](../blood/tests/save_io.py) |
| `tables` | Tables, grids, samples and TeX math workbench | Port | [tables](../blood/tests/tables.py), [form_fields](../blood/tests/form_fields.py) |
| `tabs` | Tabs, drag, reopen and preview pin | Port | [tab_strip](../blood/tests/tab_strip.py), [explorer](../blood/tests/explorer.py), [tab_mouse](../blood/tests/tab_mouse.py), [desktop](../blood/tests/desktop.py), [projects](../blood/tests/projects.py), [editor_groups](../blood/tests/editor_groups.py), [save_io](../blood/tests/save_io.py) |
| `terminal_find` | Terminal | Port | [terminal](../blood/tests/terminal.py), [terminal_icons](../blood/tests/terminal_icons.py), [desktop](../blood/tests/desktop.py) |
| `terminal_load` | Terminal | Port | [terminal](../blood/tests/terminal.py), [terminal_icons](../blood/tests/terminal_icons.py), [desktop](../blood/tests/desktop.py) |
| `terminal_theme` | Terminal | Port | [terminal](../blood/tests/terminal.py), [terminal_icons](../blood/tests/terminal_icons.py), [desktop](../blood/tests/desktop.py) |
| `tex_autofix` | TeX autofix, rules, save triggers and quick fixes | Port | [autofix](../blood/tests/autofix.py), [action_menus](../blood/tests/action_menus.py) |
| `tex_backslash_closers` | Keyboard input, selections, indentation and pairing | Port | [editor](../blood/tests/editor.py), [desktop](../blood/tests/desktop.py), [window_input](../blood/tests/window_input.py), [key_repeat](../blood/tests/key_repeat.py), [caret_resize](../blood/tests/caret_resize.py) |
| `tex_documentation` | Hover, definition, references and documentation | Port | [tex_hints](../blood/tests/tex_hints.py), [references](../blood/tests/references.py) |
| `tex_editing` | Keyboard input, selections, indentation and pairing | Port | [editor](../blood/tests/editor.py), [desktop](../blood/tests/desktop.py), [window_input](../blood/tests/window_input.py), [key_repeat](../blood/tests/key_repeat.py), [caret_resize](../blood/tests/caret_resize.py) |
| `tex_intelligence` | TexLab, Badness and formatting | Port | [tex](../blood/tests/tex.py), [formatting](../blood/tests/formatting.py) |
| `tex_magic` | TeX magic comments, root and overlay builds | Port | [projects](../blood/tests/projects.py), [tex_builds](../blood/tests/tex_builds.py) |
| `tex_math_conversion` | Math conversions, arrows, brackets and format-after-conversion | Port | [equations](../blood/tests/equations.py) |
| `tex_preview_scroll` | Preview controls, pop-out, fit, pages and history | Port | [previews](../blood/tests/previews.py), [resize](../blood/tests/resize.py), [preview_fields](../blood/tests/preview_fields.py), [gestures](../blood/tests/gestures.py) |
| `tex_refactor` | Macros, labels, references and project renames | Port | [macros](../blood/tests/macros.py), [labels](../blood/tests/labels.py), [rename](../blood/tests/rename.py) |
| `tex_reference_hover` | Hover, definition, references and documentation | Port | [tex_hints](../blood/tests/tex_hints.py), [references](../blood/tests/references.py) |
| `tex_save` | TeX magic comments, root and overlay builds | Port | [projects](../blood/tests/projects.py), [tex_builds](../blood/tests/tex_builds.py) |
| `tool_defaults` | Provider presets and one-change diagnostics level | Port | [tool_profiles](../blood/tests/tool_profiles.py), [guide](../blood/tests/guide.py) |
| `typing_particles` | Action feedback and trails | Port | [effects](../blood/tests/effects.py), [effect_gallery](../blood/tests/effect_gallery.py), [effects_pacing](../blood/tests/effects_pacing.py), [water](../blood/tests/water.py), [water_pacing](../blood/tests/water_pacing.py), [input_latency](../blood/tests/input_latency.py), [key_repeat](../blood/tests/key_repeat.py) |
| `undo_history` | Undo, redo branches and history recovery | Port | [undo](../blood/tests/undo.py), [history_archive](../blood/tests/history_archive.py) |
| `vim_mode` | Vim motions, operators and remapping | Port | [desktop](../blood/tests/desktop.py), [shelves](../blood/tests/shelves.py), [save_io](../blood/tests/save_io.py) |
| `window_restore` | New windows, close, restore and window manager shortcuts | Native | [window_themes](../blood/tests/window_themes.py), [window_input](../blood/tests/window_input.py), [resize](../blood/tests/resize.py), [helper_shutdown](../blood/tests/helper_shutdown.py) |
| `workspace_switch` | Launch, recent workspaces, empty workspace and switching roots | Port | [desktop](../blood/tests/desktop.py), [projects](../blood/tests/projects.py), [reload](../blood/tests/reload.py), [repository](../blood/tests/repository.py) |

## Shortcuts

147 active [Rust IDs](../src/shortcuts.rs). The Rust enum reserves twelve math slots and publishes seven. This table checks all registered IDs and defaults. [Shortcut tests](../blood/tests/shortcuts.py) read them from Settings and exercise assignment, collisions, dialog routing and Quick Fix. Source lists live in [commands](../blood/commands.blood) and [shortcuts](../blood/shortcuts.blood).

| Scope | ID | Blood action | Rust (Mac) | Blood default |
|---|---|---|---|---|
| App | `application.settings` | Settings | `Primary+Comma` | `Primary+Comma` |
| App | `application.help` | Help & Tips | — | — |
| App | `application.command_palette` | Command palette | `Primary+Shift+P` | `Primary+Shift+P` |
| App | `file.new` | New document | `Primary+N` | `Primary+N` |
| App | `file.new_window` | New window | `Primary+Shift+N` | `Primary+Shift+N` |
| App | `file.new_from_template` | New from template | — | — |
| App | `file.make_demo_file` | Make demo file | — | — |
| App | `view.comfy_preview` | Toggle comfy preview | — | — |
| App | `file.open` | Open | `Primary+O` | `Primary+O` |
| App | `file.open_in_new_window` | Open in new window | `Primary+Alt+O` | `Primary+Alt+O` |
| App | `file.change_workspace_root` | Change workspace root | `Primary+Shift+O` | `Primary+Shift+O` |
| App | `file.overleaf` | Connect to Overleaf… | — | — |
| App | `file.save` | Save | `Primary+S` | `Primary+S` |
| App | `file.save_as` | Save as | `Primary+Shift+S` | `Primary+Shift+S` |
| App | `file.revert_to` | Revert to… | — | — |
| App | `file.rename` | Rename file | `F2` | `F2` |
| App | `view.packages` | Typst packages | `Primary+Alt+Shift+P` | `Primary+Alt+Shift+P` |
| App | `view.git` | Git | `Primary+Alt+G` | `Primary+Alt+G` |
| App | `git.stage_hunk` | Stage hunk | `Primary+Alt+S` | `Primary+Alt+S` |
| App | `git.unstage_hunk` | Unstage hunk | `Primary+Alt+U` | `Primary+Alt+U` |
| App | `git.revert_hunk` | Revert hunk | `Primary+Alt+R` | `Primary+Alt+R` |
| App | `git.previous_hunk` | Previous hunk | `Primary+Alt+ArrowUp` | `Primary+Alt+ArrowUp` |
| App | `git.next_hunk` | Next hunk | `Primary+Alt+ArrowDown` | `Primary+Alt+ArrowDown` |
| App | `file.export_pdf` | Export PDF As… | `Primary+Shift+E` | `Primary+Shift+E` |
| App | `file.print_pdf` | Print PDF | `Primary+P` | `Primary+P` |
| App | `edit.undo` | Undo | `Primary+Z` | `Primary+Z` |
| App | `edit.redo` | Redo | `Primary+Shift+Z` | `Primary+Shift+Z` |
| App | `edit.redo_alternate` | Redo alternate branch | — | — |
| App | `edit.cut` | Cut | `Primary+X` | `Primary+X` |
| App | `edit.copy` | Copy | `Primary+C` | `Primary+C` |
| App | `edit.paste` | Paste | `Primary+V` | `Primary+V` |
| App | `edit.select_all` | Select all | `Primary+A` | `Primary+A` |
| App | `edit.toggle_comment` | Toggle comment | `Primary+Slash` | `Primary+Slash` |
| App | `edit.new_table` | New table | — | — |
| App | `edit.edit_table` | Edit table at cursor | — | — |
| App | `file.latexdiff` | Create LaTeX Diff… | — | — |
| App | `file.texdoc` | TeX Documentation · Texdoc… | — | — |
| App | `file.import_citation` | Import citation… | — | — |
| App | `file.comment_unused_tex_labels` | Comment out unused labels… | — | — |
| App | `file.unnumber_unused_tex_equations` | Unnumber unused equations… | — | — |
| App | `file.add_missing_tex_labels` | Add missing labels in this file… | — | — |
| App | `edit.find` | Find | `Primary+F` | `Primary+F` |
| App | `edit.find_replace` | Find and replace | `Primary+Alt+F` | `Primary+Alt+F` |
| App | `edit.format` | Format document | `Alt+Shift+F` | `Alt+Shift+F` |
| App | `edit.format_tex_code_block` | Format TeX code block | — | — |
| App | `edit.autofix` | Autofix Document | `Primary+Alt+Shift+F` | `Primary+Alt+Shift+F` |
| App | `edit.tex_quick_fix` | TeX Quick Fix | `Primary+Period` | `Primary+Period` |
| App | `edit.sync_preview` | Reveal in preview | `Primary+Shift+J` | `Primary+Shift+J` |
| App | `view.panel` | Panel | `Primary+5` | `Primary+5` |
| App | `view.maximize_panel` | Maximize/Restore Panel | `Primary+Alt+5` | `Primary+Alt+5` |
| App | `view.terminal` | Terminal | `Ctrl+Backtick` | `Ctrl+Backtick` |
| App | `view.explorer` | Explorer | `Primary+1` | `Primary+1` |
| App | `view.undo_history` | Undo History | — | — |
| App | `view.compare_undo_versions` | Compare Undo Versions | — | — |
| App | `view.code` | Code view | `Primary+2` | `Primary+2` |
| App | `view.split` | Split view | `Primary+3` | `Primary+3` |
| App | `view.preview` | Preview view | `Primary+4` | `Primary+4` |
| App | `build.compile` | Save PDF | `Primary+R` | `Primary+R` |
| App | `build.toggle_automatic_compilation` | Pause or resume automatic preview updates | `Primary+Shift+R` | `Primary+Shift+R` |
| App | `editor.complete` | Show completions | `Ctrl+Space` | `Ctrl+Space` |
| App | `editor.pointer_tooltip` | Toggle tooltip under mouse | `Primary+Shift+Space` | `Primary+Shift+Space` |
| App | `editor.caret_tooltip` | Toggle tooltip at caret | `Primary+Shift+K` | `Primary+Shift+K` |
| App | `window.interface_scale_in` | Increase interface scale | `Primary+Plus` | `Primary+Plus` |
| App | `window.interface_scale_out` | Decrease interface scale | `Primary+Minus` | `Primary+Minus` |
| App | `preview.zoom_in` | Zoom preview in | `Primary+Alt+Plus` | `Primary+Alt+Plus` |
| App | `preview.zoom_out` | Zoom preview out | `Primary+Alt+Minus` | `Primary+Alt+Minus` |
| App | `preview.zoom_reset` | Reset preview zoom | `Primary+Alt+0` | `Primary+Alt+0` |
| App | `window.minimize` | Minimize window | `Primary+M` | `Primary+M` |
| App | `window.toggle_fullscreen` | Toggle full screen | `Primary+Ctrl+F` | `Primary+Ctrl+F` |
| App | `window.close` | Close window | `Primary+Shift+W` | `Primary+Shift+W` |
| App | `file.close_tab` | Close tab | `Primary+W` | `Primary+W` |
| App | `tabs.next` | Next tab | `Ctrl+Tab` | `Ctrl+Tab` |
| App | `tabs.previous` | Previous tab | `Ctrl+Shift+Tab` | `Ctrl+Shift+Tab` |
| App | `developer.capture_ui` | Capture application UI | `Primary+Shift+F12` | `Primary+Shift+F12` |
| App | `application.shortcuts` | Keyboard shortcuts | `Primary+Alt+Comma` | `Primary+Alt+Comma` |
| App | `editor.toggle_tex_mode` | Toggle miTeX notation | `Primary+Alt+M` | `Primary+Alt+M` |
| App | `tabs.use_for_preview` | Use active tab for preview | `Primary+Alt+P` | `Primary+Alt+P` |
| App | `editor.toggle_fold` | Toggle fold at caret | `Primary+Alt+L` | `Primary+Alt+L` |
| App | `editor.collapse_all` | Collapse all folds | `Primary+Alt+Shift+L` | `Primary+Alt+Shift+L` |
| App | `editor.expand_all` | Expand all folds | `Primary+Alt+Shift+E` | `Primary+Alt+Shift+E` |
| App | `edit.find_next` | Next match | `Primary+G` | `Primary+G` |
| App | `edit.find_previous` | Previous match | `Primary+Shift+G` | `Primary+Shift+G` |
| App | `edit.replace_one` | Replace current match | `Primary+Alt+Enter` | `Primary+Alt+Enter` |
| App | `edit.replace_all` | Replace all matches | `Primary+Alt+Shift+Enter` | `Primary+Alt+Shift+Enter` |
| App | `edit.find_case` | Toggle case-sensitive search | `Primary+Alt+C` | `Primary+Alt+C` |
| App | `edit.find_regex` | Toggle regular expressions | `Primary+Alt+X` | `Primary+Alt+X` |
| App | `preview.previous_page` | Previous preview page | `Primary+PageUp` | `Primary+PageUp` |
| App | `preview.next_page` | Next preview page | `Primary+PageDown` | `Primary+PageDown` |
| App | `preview.fit_width` | Toggle fit preview width | `Primary+Alt+W` | `Primary+Alt+W` |
| App | `workspace.search` | Search Explorer | `Primary+Alt+E` | `Primary+Alt+E` |
| App | `view.focus_editor` | Focus Editor | `F6` | `F6` |
| App | `editor.toggle_vim_mode` | Toggle Vim Mode | — | — |
| App | `workspace.refresh` | Refresh workspace | `Primary+Alt+Shift+R` | `Primary+Alt+Shift+R` |
| App | `view.status_history` | Status history | `Primary+Alt+Shift+H` | `Primary+Alt+Shift+H` |
| App | `editor.line_wrap` | Toggle line wrapping | `Primary+Alt+Z` | `Primary+Alt+Z` |
| App | `editor.line_numbers` | Toggle line numbers | `Primary+Alt+N` | `Primary+Alt+N` |
| App | `editor.sticky_context` | Toggle sticky context | `Primary+Alt+T` | `Primary+Alt+T` |
| App | `window.interface_scale_reset` | Reset interface scale | `Primary+0` | `Primary+0` |
| App | `window.color` | Window color | `Primary+Alt+B` | `Primary+Alt+B` |
| App | `window.theme` | Window Theme… | — | — |
| App | `menu.file` | File menu | `Primary+Alt+F1` | `Primary+Alt+F1` |
| App | `menu.edit` | Edit menu | `Primary+Alt+F2` | `Primary+Alt+F2` |
| App | `menu.view` | View menu | `Primary+Alt+F3` | `Primary+Alt+F3` |
| Dialog | `dialog.accept` | Accept dialog or review | `Enter` | `Enter` |
| Dialog | `dialog.cancel` | Cancel dialog or review | `Escape` | `Escape` |
| Dialog | `dialog.back` | Back in dialog | `Backspace` | `Backspace` |
| Quick Fix | `quick_fix.open_math` | Open math conversion submenu | `0` | `0` |
| Quick Fix | `quick_fix.rule.reference_ties` | Non-breaking spaces before references | `R` | `R` |
| Quick Fix | `quick_fix.rule.citation_ties` | Non-breaking spaces before bracketed citations | `C` | `C` |
| Quick Fix | `quick_fix.rule.display_math_paragraphs` | Blank lines inside display math | `P` | `P` |
| Quick Fix | `quick_fix.rule.blank_lines_in_key_values` | Blank lines in key-value arguments | `K` | `K` |
| Quick Fix | `quick_fix.rule.deprecated_commands` | Deprecated font commands | `F` | `F` |
| Quick Fix | `quick_fix.rule.primitive_scripts` | Primitive subscript and superscript commands | `S` | `S` |
| Quick Fix | `quick_fix.rule.dollar_display_math` | Convert double dollars to \[…\] | `D` | `D` |
| Quick Fix | `quick_fix.rule.text_ellipses` | Ellipses in text | `T` | `T` |
| Quick Fix | `quick_fix.rule.math_ellipses` | Ellipses in math | `M` | `M` |
| Quick Fix | `quick_fix.rule.redundant_script_braces` | Redundant script braces | `B` | `B` |
| Quick Fix | `quick_fix.rule.swallowed_spaces` | Spaces swallowed by TeX logo commands | `L` | `L` |
| Quick Fix | `quick_fix.rule.space_before_commands` | Unwanted spaces before footnotes and labels | `W` | `W` |
| Quick Fix | `quick_fix.rule.abbreviation_spacing` | Spacing after abbreviations and acronyms | `A` | `A` |
| Quick Fix | `quick_fix.rule.straight_quotes` | Straight quotation marks | `Q` | `Q` |
| Quick Fix | `quick_fix.rule.number_range_dashes` | Dashes in number ranges | `N` | `N` |
| Quick Fix | `quick_fix.rule.multiplication_signs` | Multiplication signs between numbers | `X` | `X` |
| Quick Fix | `quick_fix.rule.math_operator_names` | Backslashes before math operator names | `O` | `O` |
| Quick Fix | `quick_fix.rule.extra_math_linebreaks` | Empty final equation rows | `E` | `E` |
| Quick Fix | `quick_fix.rule.label_positions` | Labels before captions | `I` | `I` |
| Quick Fix | `quick_fix.rule.obsolete_environments` | Obsolete environments | `V` | `V` |
| Quick Fix | `quick_fix.rule.deprecated_suppressions` | Obsolete Badness suppression comments | `U` | `U` |
| Quick Fix | `quick_fix.inline` | Inline command | `1` | `1` |
| Quick Fix | `quick_fix.inline_all` | Inline all occurrences | `2` | `2` |
| Quick Fix | `quick_fix.extract` | Define command from selection | `3` | `3` |
| Quick Fix | `quick_fix.toggle_arrow` | Convert arrow | `4` | `4` |
| Quick Fix | `quick_fix.add_label` | Add label | `5` | `5` |
| Quick Fix | `quick_fix.convert_reference` | Convert reference command | `6` | `6` |
| Quick Fix | `quick_fix.unused_labels` | Comment out unused labels | `7` | `7` |
| Quick Fix | `quick_fix.unnumber_unused` | Unnumber unused equations | `8` | `8` |
| Quick Fix | `quick_fix.add_labels` | Add missing labels | `9` | `9` |
| Quick Fix | `quick_fix.rename_label` | Rename LaTeX label | `H` | `H` |
| Quick Fix | `quick_fix.rename_citation` | Rename citation key | `Y` | `Y` |
| Quick Fix | `quick_fix.size_brackets` | Convert brackets | `G` | `G` |
| Math | `quick_fix.math.option_1` | Math conversion option 1 | `1` | `1` |
| Math | `quick_fix.math.option_2` | Math conversion option 2 | `2` | `2` |
| Math | `quick_fix.math.option_3` | Math conversion option 3 | `3` | `3` |
| Math | `quick_fix.math.option_4` | Math conversion option 4 | `4` | `4` |
| Math | `quick_fix.math.option_5` | Math conversion option 5 | `5` | `5` |
| Math | `quick_fix.math.option_6` | Math conversion option 6 | `6` | `6` |
| Math | `quick_fix.math.option_7` | Math conversion option 7 | `7` | `7` |

Other Blood command IDs include actions that Rust exposes outside its shortcut registry.

`application.about`, `build.cancel`, `build.refresh_preview`, `edit.assistant`, `editor.convert_math`, `editor.definition`, `editor.goto_line`, `editor.handwriting`, `editor.insert_snippet`, `editor.references`, `file.cancel_save`, `file.duplicate`, `file.encoding`, `file.new_folder`, `file.new_md`, `file.new_tex`, `file.new_workspace`, `file.recent`, `file.reveal`, `file.save_all`, `git.commit`, `git.compare`, `git.fetch`, `git.github.cancel`, `git.github.copy`, `git.github.create`, `git.github.forget`, `git.github.inspect`, `git.github.login`, `git.github.open`, `git.github.retry`, `git.pull`, `git.push`, `git.refresh`, `git.revert`, `git.revert_line`, `git.select`, `git.setup`, `git.stage`, `git.stage_all`, `git.unstage`, `git.unstage_all`, `preview.back`, `preview.find`, `preview.forward`, `preview.goto`, `preview.outline`, `preview.popout`, `preview.unpin`, `quick_fix.math.option_$i`, `tabs.reopen`, `view.activity`, `view.contents`, `view.copy_tab`, `view.join_editors`, `view.move_tab`, `view.next_group`, `view.previous_group`, `view.problems`, `view.split_down`, `view.split_right`, `view.symbols`.

## Settings search destinations

92 [Rust targets](../src/app.rs). [Navigation checks](../blood/tests/settings_links.py) exercise 91 IDs, display labels, Return, compact deep links and the Rust search phrases. Use `setting TARGET` in a private driver session to reveal a row without changing it.

| Target | Rust title | Blood row | Implementation |
|---|---|---|---|
| `appearance` | Appearance | `interface_theme` | [settings_form](../blood/settings_form.blood) |
| `typst_syntax` | Typst syntax | `typst_overrides` | [syntax_editor](../blood/syntax_editor.blood) |
| `light_theme` | Light theme | `light_theme` | [settings_form](../blood/settings_form.blood) |
| `dark_theme` | Dark theme | `dark_theme` | [settings_form](../blood/settings_form.blood) |
| `invert_colors` | Invert colors | `theme_invert` | [settings_form](../blood/settings_form.blood) |
| `hue_shift` | Hue shift | `theme_hue_shift_degrees` | [settings_form](../blood/settings_form.blood) |
| `theme_colors` | Color adjustments | `theme_colors.luminosity` | [settings_form](../blood/settings_form.blood) |
| `page_theme` | Page | `document_theme` | [settings_form](../blood/settings_form.blood) |
| `dark_images` | Apply dark page appearance to images | `dark_images` | [settings_form](../blood/settings_form.blood) |
| `source_reveal_animation` | Reveal in source | `source_reveal_animation.enabled` | [preference_fields](../blood/preference_fields.blood) |
| `preview_reveal_animation` | Reveal in preview | `preview_reveal_animation.enabled` | [preference_fields](../blood/preference_fields.blood) |
| `editor_effects` | Editor effects | `editor_effects` | [effect_settings](../blood/effect_settings.blood) |
| `wrap_lines` | Wrap lines | `line_wrap` | [settings_form](../blood/settings_form.blood) |
| `vim_mode` | Vim mode | `vim_mode` | [preference_fields](../blood/preference_fields.blood) |
| `vim_key_bindings` | Vim key bindings | `vim_key_bindings` | [preference_fields](../blood/preference_fields.blood) |
| `independent_dividers` | Independent main dividers | `independent_main_dividers` | [layout](../blood/layout.blood) |
| `indentation_guides` | Indentation guides | `indentation_guides` | [settings_form](../blood/settings_form.blood) |
| `local_use_highlights` | Highlight uses of local definitions | `highlight_local_uses` | [settings_form](../blood/settings_form.blood) |
| `text_highlights` | Custom text highlights | `highlight_rules` | [preference_fields](../blood/preference_fields.blood) |
| `line_numbers` | Line numbers | `line_numbers` | [settings_form](../blood/settings_form.blood) |
| `sticky_context_rows` | Sticky context rows | `sticky_context_rows` | [settings_form](../blood/settings_form.blood) |
| `auto_pair_delimiters` | Auto-close delimiters | `auto_pair_delimiters` | [settings_form](../blood/settings_form.blood) |
| `indentation` | Tab inserts | `indent_spaces` | [settings_form](../blood/settings_form.blood) |
| `comment_controls` | Comment controls | `comment_controls` | [settings_comments](../blood/settings_comments.blood) |
| `ascii_punctuation` | Convert CJK punctuation to ASCII when typing | `ascii_punctuation` | [settings_form](../blood/settings_form.blood) |
| `english_grammar` | Harper spelling and grammar | `english_grammar` | [dictionary](../blood/dictionary.blood) |
| `harper_dictionary` | Personal dictionary | `harper_dictionary` | [dictionary](../blood/dictionary.blood) |
| `harper_rules` | Harper rule overrides | `harper_rule_overrides` | [tool_profiles](../blood/tool_profiles.blood) |
| `harper_capitalized_names` | Harper: ignore capitalized names | `harper_ignore_capitalized_names` | [dictionary](../blood/dictionary.blood) |
| `tex_prose_rules` | TeX prose rules | `tex_prose_rules` | [preference_fields](../blood/preference_fields.blood) |
| `ltex` | LTeX+ spelling and grammar | `ltex.enabled` | [ltex_controls](../blood/ltex_controls.blood) |
| `liquid_grammar` | — | `—` | Deferred |
| `liquid_fix` | — | `—` | Deferred |
| `autofix` | TeX autofixing | `autofix` | [autofix](../blood/autofix.blood) |
| `quick_fix_keys` | Quick Fix keys | `quick_fix_keys` | [shortcut_editor](../blood/shortcut_editor.blood) |
| `downloads` | Downloaded resources | `settings.downloads` | [download_page](../blood/download_page.blood) |
| `handwriting` | Handwriting recognition | `handwriting.engine` | [preference_fields](../blood/preference_fields.blood) |
| `unicode_warnings` | Flag invisible and confusable characters | `unicode_warnings` | [unicode](../blood/unicode.blood) |
| `mitex_dollars` | Auto-enable miTeX in compatible Typst documents | `mitex_auto_enable` | [preference_fields](../blood/preference_fields.blood) |
| `auto_format_math` | Format after math conversion | `format_after_math_conversion` | [preference_fields](../blood/preference_fields.blood) |
| `snippets` | Snippets | `library.snippets.new` | [library](../blood/library.blood) |
| `templates` | Document templates | `library.templates.new` | [library](../blood/library.blood) |
| `git_diff_style` | Git diff style | `git_diff_style` | [settings_form](../blood/settings_form.blood) |
| `rainbow_brackets` | Rainbow brackets | `rainbow_brackets` | [bracket_settings](../blood/bracket_settings.blood) |
| `auto_save` | Auto-save | `auto_save` | [settings_form](../blood/settings_form.blood) |
| `auto_save_delay` | Auto-save delay | `auto_save_delay_ms` | [settings_form](../blood/settings_form.blood) |
| `park_inactive_windows` | Reduce memory in inactive windows | `park_inactive_windows` | [settings_form](../blood/settings_form.blood) |
| `park_inactive_after_ms` | Reduce memory after | `park_inactive_after_ms` | [settings_form](../blood/settings_form.blood) |
| `keyboard_shortcuts` | Keyboard shortcuts… | `shortcut.application.settings` | [preferences_ui](../blood/preferences_ui.blood) |
| `explorer_order` | Explorer panel order | `explorer_order.files` | [shelf_order](../blood/shelf_order.blood) |
| `interface_scale` | Interface scale | `ui_scale_percent` | [settings_form](../blood/settings_form.blood) |
| `title_bar_menus` | Show title-bar menus | `titlebar_menus` | [controls](../blood/controls.blood) |
| `toolbar_style` | Toolbar buttons | `toolbar_style` | [controls](../blood/controls.blood) |
| `compact_layout_controls` | Compact layout controls | `compact_layout_controls` | [controls](../blood/controls.blood) |
| `floating_status_history` | Floating status history | `floating_status_history` | [settings_form](../blood/settings_form.blood) |
| `status_input` | Show shortcuts and clicks in status history | `status_input` | [settings_form](../blood/settings_form.blood) |
| `fixed_tab_width` | Fixed tab width | `fixed_tab_width` | [settings_form](../blood/settings_form.blood) |
| `ui_font` | UI font | `ui_font_family` | [font_menu](../blood/font_menu.blood) |
| `ui_font_weight` | UI font weight | `ui_font_weight` | [preference_fields](../blood/preference_fields.blood) |
| `code_font` | Code font | `code_font_family` | [font_menu](../blood/font_menu.blood) |
| `code_font_weight` | Code font weight | `code_font_weight` | [preference_fields](../blood/preference_fields.blood) |
| `preview_jump` | Source → preview gesture | `source_preview_trigger` | [settings_form](../blood/settings_form.blood) |
| `hover_delay` | Hover delay | `hover_delay_ms` | [settings_form](../blood/settings_form.blood) |
| `typst_compiler` | Typst compiler | `typst` | [tool_editor](../blood/tool_editor.blood) |
| `markdown_preamble` | Markdown preamble | `markdown_preamble` | [markdown](../blood/markdown.blood) |
| `tinymist_language_server` | Tinymist (Typst language server) | `tinymist` | [tool_editor](../blood/tool_editor.blood) |
| `tinymist_configuration` | Tinymist configuration (JSON) | `tinymist_configuration` | [preference_fields](../blood/preference_fields.blood) |
| `tex_services` | TeX tools | `tex.texlab_enabled` | [preference_fields](../blood/preference_fields.blood) |
| `tex_number_hints` | Reference and label numbers | `tex_number_hint_placement` | [preference_fields](../blood/preference_fields.blood) |
| `tex_citation_summaries` | Inline citation summaries | `tex_inline_hints.citation_summaries` | [preference_fields](../blood/preference_fields.blood) |
| `tex_label_counts` | Inline label usage counts | `tex_inline_hints.label_counts` | [preference_fields](../blood/preference_fields.blood) |
| `tex_resolved_paths` | Inline file hints | `tex_inline_hints.resolved_paths` | [preference_fields](../blood/preference_fields.blood) |
| `tex_label_prefixes` | TeX label prefixes | `tex_label_prefixes` | [preference_fields](../blood/preference_fields.blood) |
| `tex_build_engine` | TeX build engine | `tex.build_engine` | [preference_fields](../blood/preference_fields.blood) |
| `tex_formatter` | TeX formatter | `tex.formatter` | [preference_fields](../blood/preference_fields.blood) |
| `tex_diagnostics` | TeX diagnostics | `tex.diagnostics` | [preference_fields](../blood/preference_fields.blood) |
| `embedded_tex_tools` | TeX tools in auto-miTeX | `tex.embedded_diagnostics` | [embedded_tex](../blood/embedded_tex.blood) |
| `bibtex_editor` | BibTeX editor | `bibliography.lint` | [preference_fields](../blood/preference_fields.blood) |
| `biber_options` | Biber options | `tex.biber` | [tool_editor](../blood/tool_editor.blood) |
| `biber_cache` | Clear Biber cache | `settings.biber.clear` | [biber_cache](../blood/biber_cache.blood) |
| `latexdiff_settings` | LaTeXdiff settings | `latexdiff` | [tool_editor](../blood/tool_editor.blood) |
| `texlab_configuration` | TexLab configuration (JSON) | `tex.texlab_configuration` | [preference_fields](../blood/preference_fields.blood) |
| `badness_configuration` | Badness configuration (JSON) | `tex.badness_configuration` | [preference_fields](../blood/preference_fields.blood) |
| `refresh_binary_status` | Refresh binary status | `settings.refresh_binary_status` | [service_status](../blood/service_status.blood) |
| `browse_typst_packages` | Browse Typst packages… | `settings.packages` | [package_page](../blood/package_page.blood) |
| `preview_backend` | Typst preview backend | `preview_preference` | [settings_form](../blood/settings_form.blood) |
| `preview_zoom_snapshot` | Smooth Tinymist zoom | `preview_zoom_snapshot` | [settings_form](../blood/settings_form.blood) |
| `preview_follow_edits` | Follow Typst edits in preview | `preview_follow_edits` | [settings_form](../blood/settings_form.blood) |
| `tex_preview_follow_edits` | Follow TeX edits in preview | `tex_preview_follow_edits` | [settings_form](../blood/settings_form.blood) |
| `toolchain_status` | Service status | `settings.toolchain_status` | [service_status](../blood/service_status.blood) |
| `project_root` | Project root | `settings.project_root` | [service_status](../blood/service_status.blood) |
| `ui_screenshots` | UI screenshots | `settings.ui_screenshots` | [service_status](../blood/service_status.blood) |

## Additional command palette operations

81 additional stable IDs in [Commands](../blood/palette.blood), plus the Settings destinations above. The audit checks 67 shortcut aliases, the workspace and view metadata, refactor aliases, math labels and rule descriptions against Rust. It also verifies search terms for Compile PDF, Refresh preview only and Ask AI at cursor. The [palette tests](../blood/tests/palette.py) cover selected paths, file replacement, terminal focus, preview windows, Settings, direct conversions and one-rule fixes. The [Overleaf tests](../blood/tests/overleaf_detach.py) use disposable records and a local server. The folder and move captions also adapt to local projects.

| Category | Command ID | Blood label |
|---|---|---|
| Workspace | `workspace.overleaf_link` | Sync workspace with Overleaf… |
| Workspace | `workspace.overleaf_forget` | Forget Overleaf sync… |
| Workspace | `workspace.new` | New workspace… |
| Workspace | `workspace.setup_git` | Set up Git… |
| Workspace | `workspace.show_files` | Show workspace files |
| Workspace | `workspace.show_outline` | Show document outline |
| Workspace | `workspace.show_subfiles` | Show included files |
| Workspace | `workspace.show_symbols` | Show document symbols |
| Workspace | `workspace.show_packages` | Show packages used in this project |
| Workspace | `workspace.show_labels` | Show document labels |
| Workspace | `workspace.show_references` | Show document references |
| Workspace | `workspace.draw_symbol` | Draw a symbol |
| Workspace | `workspace.toggle_reference_panel` | Show or hide references at caret |
| Workspace | `workspace.review_disk_changes` | Review changes on disk… |
| Workspace | `workspace.overleaf_refresh` | Refresh Overleaf project |
| Workspace | `workspace.overleaf_disconnect` | Disconnect from Overleaf |
| Workspace | `workspace.overleaf_reconnect` | Reconnect to Overleaf project |
| Workspace | `workspace.new_file` | New workspace file… |
| Workspace | `workspace.open_selection` | Open selected workspace file |
| Workspace | `workspace.open_selection_new_window` | Open selected file in new window |
| Workspace | `workspace.use_selection_for_preview` | Use selected file for preview |
| Workspace | `workspace.new_file_at_selection` | New file at Explorer selection… |
| Workspace | `workspace.new_folder_at_selection` | New Overleaf folder at Explorer selection… |
| Workspace | `workspace.duplicate_selection` | Duplicate selected workspace entry… |
| Workspace | `workspace.rename_selection` | Rename selected workspace entry… |
| Workspace | `workspace.move_selection` | Move selected Overleaf entry… |
| Workspace | `workspace.delete_selection` | Delete selected workspace entry… |
| Workspace | `workspace.copy_selection_name` | Copy selected file name |
| Workspace | `workspace.copy_selection_path` | Copy selected absolute path |
| Workspace | `workspace.copy_selection_relative_path` | Copy selected relative path |
| Workspace | `workspace.reveal_selection` | Reveal selected entry in file manager |
| Panels and preview | `panel.problems` | Show Problems |
| Panels and preview | `panel.activity` | Show Activity |
| Panels and preview | `preview.controls` | Show preview controls |
| Panels and preview | `preview.find` | Find in preview |
| Panels and preview | `preview.outline` | Show preview outline |
| Panels and preview | `preview.detach` | Detach preview |
| Panels and preview | `preview.restore` | Return preview to document |
| TeX refactor | `tex_refactor.inline` | Inline command… |
| TeX refactor | `tex_refactor.inline_all` | Inline all uses in this file… |
| TeX refactor | `tex_refactor.extract` | Define command from selection… |
| TeX refactor | `tex_refactor.arrow` | Toggle arrow notation… |
| TeX refactor | `tex_refactor.brackets` | Convert brackets… |
| TeX refactor | `tex_refactor.labels` | Comment out unused labels… |
| TeX refactor | `tex_refactor.unnumber` | Unnumber unused equations… |
| TeX refactor | `tex_refactor.add_label` | Add label at cursor… |
| TeX refactor | `tex_refactor.add_labels` | Add missing labels in this file… |
| TeX refactor | `tex_refactor.convert_reference` | Convert numbered reference… |
| TeX refactor | `tex_refactor.rename_label` | Rename LaTeX label… |
| TeX refactor | `tex_refactor.rename_citation` | Rename citation key… |
| Math | `editor.convert_math.inline` | Convert to inline math |
| Math | `editor.convert_math.display` | Convert to display math |
| Math | `editor.convert_math.align` | Convert to align |
| Math | `editor.convert_math.align_star` | Convert to align* |
| Math | `editor.convert_math.gather` | Convert to gather |
| Math | `editor.convert_math.gather_star` | Convert to gather* |
| Math | `editor.convert_math.equation` | Convert to equation |
| Math | `editor.convert_math.equation_star` | Convert to equation* |
| TeX autofix | `tex_autofix.reference-ties` | Non-breaking spaces before references |
| TeX autofix | `tex_autofix.citation-ties` | Non-breaking spaces before bracketed citations |
| TeX autofix | `tex_autofix.display-math-paragraphs` | Blank lines inside display math |
| TeX autofix | `tex_autofix.blank-lines-in-key-values` | Blank lines in key-value arguments |
| TeX autofix | `tex_autofix.deprecated-commands` | Deprecated font commands |
| TeX autofix | `tex_autofix.primitive-scripts` | Primitive subscript and superscript commands |
| TeX autofix | `tex_autofix.dollar-display-math` | Convert double dollars to \[…\] |
| TeX autofix | `tex_autofix.text-ellipses` | Ellipses in text |
| TeX autofix | `tex_autofix.math-ellipses` | Ellipses in math |
| TeX autofix | `tex_autofix.redundant-script-braces` | Redundant script braces |
| TeX autofix | `tex_autofix.swallowed-spaces` | Spaces swallowed by TeX logo commands |
| TeX autofix | `tex_autofix.space-before-commands` | Unwanted spaces before footnotes and labels |
| TeX autofix | `tex_autofix.abbreviation-spacing` | Spacing after abbreviations and acronyms |
| TeX autofix | `tex_autofix.straight-quotes` | Straight quotation marks |
| TeX autofix | `tex_autofix.number-range-dashes` | Dashes in number ranges |
| TeX autofix | `tex_autofix.multiplication-signs` | Multiplication signs between numbers |
| TeX autofix | `tex_autofix.math-operator-names` | Backslashes before math operator names |
| TeX autofix | `tex_autofix.extra-math-linebreaks` | Empty final equation rows |
| TeX autofix | `tex_autofix.label-positions` | Labels before captions |
| TeX autofix | `tex_autofix.obsolete-environments` | Obsolete environments |
| TeX autofix | `tex_autofix.deprecated-suppressions` | Obsolete Badness suppression comments |
| Editor and application | `editor.open_link` | Open link in browser |
| Editor and application | `application.quit` | Quit tiptoptyp |
| Liquid | `editor.check_selection`, `editor.suggest_fix` | Deferred |

## Profile fields

Each reference is a place to inspect behavior. A form entry can be inert. Some controls use separate pickers, generated font keys or a JSON editor. The two builds keep separate profiles. This inventory does not promise byte-for-byte migration.

| [AppSettings](../src/settings.rs) · 103 | Form field | Blood route or gap |
|---|---|---|
| `interface_theme` | Direct | [themes](../blood/themes.blood) |
| `window_background` | Group | [backdrop](../blood/backdrop.blood) |
| `source_reveal_animation` | Group | [reveal](../blood/reveal.blood) |
| `preview_reveal_animation` | Group | [paper](../blood/paper.blood) |
| `editor_effects` | Direct | [effect_options](../blood/effect_options.blood) |
| `light_theme` | — | [themes](../blood/themes.blood) |
| `dark_theme` | — | [themes](../blood/themes.blood) |
| `theme_invert` | Direct | [theme_transform](../blood/theme_transform.blood) |
| `theme_hue_shift_degrees` | Direct | [theme_transform](../blood/theme_transform.blood) |
| `theme_colors` | Group | [theme_transform](../blood/theme_transform.blood) |
| `workspace_themes` | — | [themes](../blood/themes.blood) |
| `document_theme` | Direct | [paper](../blood/paper.blood) |
| `dark_images` | Direct | [paper](../blood/paper.blood) |
| `comfy_background` | Direct | [paper](../blood/paper.blood) |
| `comfy_text` | Direct | [paper](../blood/paper.blood) |
| `preview_preference` | Direct | [process](../blood/process.blood) |
| `preview_zoom_snapshot` | Direct | [paper](../blood/paper.blood) |
| `git_diff_style` | Direct | [review](../blood/review.blood) |
| `line_wrap` | Direct | [text_area](../blood/text_area.blood) |
| `vim_mode` | Direct | [vim_input](../blood/vim_input.blood) |
| `vim_key_bindings` | Direct | [vim_input](../blood/vim_input.blood) |
| `independent_main_dividers` | Direct | [layout](../blood/layout.blood) |
| `park_inactive_windows` | Direct | [parking](../blood/parking.blood) |
| `park_inactive_after_ms` | Direct | [parking](../blood/parking.blood) |
| `indentation_guides` | Direct | [structure_view](../blood/structure_view.blood) |
| `indentation_guide_character` | Direct | [structure_view](../blood/structure_view.blood) |
| `highlight_local_uses` | Direct | [decoration](../blood/decoration.blood) |
| `highlight_rules` | Direct | [emphasis](../blood/emphasis.blood) |
| `line_numbers` | Direct | [text_area](../blood/text_area.blood) |
| `english_grammar` | Direct | [writing](../blood/writing.blood) |
| `snippets` | Direct | [library](../blood/library.blood) |
| `snippet_presets` | Direct | [library](../blood/library.blood) |
| `templates` | Direct | [templates](../blood/templates.blood) |
| `writing_language` | Direct | [writing_rules](../blood/writing_rules.blood) |
| `harper_dictionary` | Direct | [writing_rules](../blood/writing_rules.blood) |
| `harper_ignore_capitalized_names` | Direct | [writing_rules](../blood/writing_rules.blood) |
| `harper_rule_overrides` | Direct | [writing_rules](../blood/writing_rules.blood) |
| `tex_prose_rules` | Direct | [writing_rules](../blood/writing_rules.blood) |
| `tex_label_prefixes` | Direct | [labels](../blood/labels.blood) |
| `tex_number_hint_placement` | Direct | [inline_hints](../blood/inline_hints.blood) |
| `tex_inline_hints` | Group | [inline_hints](../blood/inline_hints.blood) |
| `ltex` | Group | [ltex](../blood/ltex.blood) |
| `liquid_cache_directory` | — | Deferred |
| `liquid_threads` | — | Deferred |
| `liquid_input` | — | Deferred |
| `handwriting` | Group | [handwriting](../blood/handwriting.blood) |
| `unicode_warnings` | Direct | [unicode](../blood/unicode.blood) |
| `sticky_context_rows` | Direct | [sticky](../blood/sticky.blood) |
| `auto_pair_delimiters` | Direct | [editing](../blood/editing.blood) |
| `indent_spaces` | Direct | [text_area](../blood/text_area.blood) |
| `ascii_punctuation` | Direct | [editing](../blood/editing.blood) |
| `format_after_math_conversion` | Direct | [equations](../blood/equations.blood) |
| `comment_controls` | Direct | [directives](../blood/directives.blood) |
| `autofix` | Direct | [autofix](../blood/autofix.blood) |
| `autofix_on_manual_save` | Direct | [actions](../blood/actions.blood) |
| `autofix_ltex` | Direct | [ltex_autofix](../blood/ltex_autofix.blood) |
| `ltex_autofix_rules` | Group | [ltex_autofix](../blood/ltex_autofix.blood) |
| `bibliography` | Group | [bib_format](../blood/bib_format.blood) |
| `citation_canonical_keys` | Direct | [citation](../blood/citation.blood) |
| `citation_key_pattern` | Direct | [citation](../blood/citation.blood) |
| `autofix_on_autosave` | Direct | [actions](../blood/actions.blood) |
| `mitex_auto_enable` | Direct | [mitex_document](../blood/mitex_document.blood) |
| `mitex_version` | Direct | [mitex_document](../blood/mitex_document.blood) |
| `rainbow_brackets` | Direct | [bracket_settings](../blood/bracket_settings.blood) |
| `explorer_order` | — | [shelf_order](../blood/shelf_order.blood) |
| `source_preview_trigger` | Direct | [interaction](../blood/interaction.blood) |
| `preview_source_trigger` | Direct | [paper](../blood/paper.blood) |
| `preview_reading_mode` | Direct | [reading](../blood/reading.blood) |
| `preview_follow_edits` | Direct | [preview_follow](../blood/preview_follow.blood) |
| `tex_preview_follow_edits` | Direct | [preview_follow](../blood/preview_follow.blood) |
| `auto_save` | Direct | [actions](../blood/actions.blood) |
| `auto_save_delay_ms` | Direct | [actions](../blood/actions.blood) |
| `hover_delay_ms` | Direct | [source_tip](../blood/source_tip.blood) |
| `ui_scale_percent` | Direct | [screen](../blood/screen.blood) |
| `ui_font_monospace` | Direct | [typography](../blood/typography.blood) |
| `ui_font_path` | — | [typography](../blood/typography.blood) |
| `ui_font_family` | Direct | [typography](../blood/typography.blood) |
| `ui_font_face_index` | — | [typography](../blood/typography.blood) |
| `ui_font_weight` | Direct | [typography](../blood/typography.blood) |
| `code_font_path` | — | [typography](../blood/typography.blood) |
| `code_font_family` | Direct | [typography](../blood/typography.blood) |
| `code_font_face_index` | — | [typography](../blood/typography.blood) |
| `code_font_weight` | Direct | [typography](../blood/typography.blood) |
| `titlebar_menus` | Direct | [controls](../blood/controls.blood) |
| `toolbar_style` | Direct | [controls](../blood/controls.blood) |
| `compact_layout_controls` | Direct | [controls](../blood/controls.blood) |
| `floating_status_history` | Direct | [status](../blood/status.blood) |
| `floating_status` | Group | [status](../blood/status.blood) |
| `status_input` | Direct | [status](../blood/status.blood) |
| `fixed_tab_width` | Direct | [controls](../blood/controls.blood) |
| `shortcut_overrides` | — | [settings](../blood/settings.blood) |
| `typst_overrides` | Direct | [typst_styles](../blood/typst_styles.blood) |
| `overleaf_projects` | — | [overleaf](../blood/overleaf.blood) |
| `detached_overleaf_copies` | — | [overleaf](../blood/overleaf.blood) |
| `overleaf_storage` | — | [overleaf](../blood/overleaf.blood) |
| `recent_workspaces` | — | [projects](../blood/projects.blood) |
| `last_opened_files` | — | [projects](../blood/projects.blood) |
| `typst` | Direct | [build](../blood/build.blood) |
| `markdown_preamble` | Direct | [markdown](../blood/markdown.blood) |
| `tinymist` | Direct | [language](../blood/language.blood) |
| `tinymist_configuration` | Direct | [protocol](../blood/protocol.blood) |
| `tex` | Direct | [build](../blood/build.blood) |
| `latexdiff` | Direct | [latexdiff](../blood/latexdiff.blood) |

| [TexSettings](../src/tex/settings.rs) · 31 | Form field | Blood route or gap |
|---|---|---|
| `tex.build_enabled` | Direct | [build](../blood/build.blood) |
| `tex.build_engine` | Direct | [build](../blood/build.blood) |
| `tex.build_driver` | Direct | [tex_system](../blood/tex_system.blood) |
| `tex.bibliography_enabled` | Direct | [tex_system](../blood/tex_system.blood) |
| `tex.system_command` | Direct | [tex_system](../blood/tex_system.blood) |
| `tex.latexmk` | Direct | [tex_system](../blood/tex_system.blood) |
| `tex.bibtex` | Direct | [tex_system](../blood/tex_system.blood) |
| `tex.biber` | Direct | [tex_system](../blood/tex_system.blood) |
| `tex.only_cached` | Direct | [build](../blood/build.blood) |
| `tex.synctex` | Direct | [build](../blood/build.blood) |
| `tex.show_underfull_box_warnings` | Direct | [tex_warnings](../blood/tex_warnings.blood) |
| `tex.texlab_enabled` | Direct | [language](../blood/language.blood) |
| `tex.completion` | Direct | [completions](../blood/completions.blood) |
| `tex.hover` | Direct | [source_tip](../blood/source_tip.blood) |
| `tex.diagnostics` | Direct | [diagnostics](../blood/diagnostics.blood) |
| `tex.formatter` | Direct | [formatting](../blood/formatting.blood) |
| `tex.preserve_line_breaks` | Direct | [format_text](../blood/format_text.blood) |
| `tex.align_ampersands` | Direct | [format_text](../blood/format_text.blood) |
| `tex.align_first_column_limit` | Direct | [tex_align](../blood/tex_align.blood) |
| `tex.align_row_breaks` | Direct | [tex_align](../blood/tex_align.blood) |
| `tex.lint` | Direct | [diagnostics](../blood/diagnostics.blood) |
| `tex.embedded_diagnostics` | Direct | [embedded_tex](../blood/embedded_tex.blood) |
| `tex.embedded_formatting` | Direct | [embedded_tex](../blood/embedded_tex.blood) |
| `tex.tectonic` | Direct | [build](../blood/build.blood) |
| `tex.texlab` | Direct | [language](../blood/language.blood) |
| `tex.badness` | Direct | [language](../blood/language.blood) |
| `tex.tex_fmt` | Direct | [formatting](../blood/formatting.blood) |
| `tex.texlab_ignored_codes` | Direct | [diagnostics](../blood/diagnostics.blood) |
| `tex.badness_ignored_codes` | Direct | [diagnostics](../blood/diagnostics.blood) |
| `tex.texlab_configuration` | Direct | [protocol](../blood/protocol.blood) |
| `tex.badness_configuration` | Direct | [protocol](../blood/protocol.blood) |

### Nested records

Repeated fields share a row. An asterisk denotes each applicable parent.

| Parent keys | Rust type | Fields | Blood entry point |
|---|---|---|---|
| `window_background` | [Settings](../src/window_background.rs) | `enabled`, `opacity_percent`, `opacity_end_percent`, `blur`, `blur_radius`, `blur_end_radius`, `blur_fade`, `transparency_fade` | [backdrop](../blood/backdrop.blood) |
| `source_reveal_animation`, `preview_reveal_animation` | [RevealAnimation](../src/settings.rs) | `enabled`, `style`, `duration_ms`, `size_percent` | [reveal](../blood/reveal.blood) |
| `theme_colors` | [ThemeColorAdjustments](../src/theme_transform.rs) | `luminosity`, `brightness`, `contrast`, `saturation` | [theme_transform](../blood/theme_transform.blood) |
| `editor_effects` | [EditorEffectSettings](../src/settings.rs) | `enabled`, `same_for_all`, `cursor_afterburner`, `cursor_trail`, `scale_with_edit`, `density`, `actions` | [effect_options](../blood/effect_options.blood) |
| `editor_effects.actions` | [EditorActionEffects](../src/settings.rs) | `typing`, `newline`, `indent`, `delete`, `comment`, `undo`, `redo`, `copy`, `cut`, `paste` | [effect_options](../blood/effect_options.blood) |
| `editor_effects.actions.*` | [ActionEffectSettings](../src/settings.rs) | `particles`, `lingering`, `shake`, `flash`, `glow` | [effect_options](../blood/effect_options.blood) |
| `handwriting` | [HandwritingSettings](../src/settings.rs) | `engine`, `prefer_typst_names`, `prefer_math_mode` | [handwriting](../blood/handwriting.blood) |
| `tex_inline_hints` | [TexInlineHintSettings](../src/settings.rs) | `citation_summaries`, `label_counts`, `resolved_paths` | [inline_hints](../blood/inline_hints.blood) |
| `floating_status` | [FloatingStatus](../src/settings.rs) | `max_lines`, `max_opacity_percent`, `hold_seconds`, `fade_seconds`, `rise_px` | [status](../blood/status.blood) |
| `overleaf_storage` | [OverleafStoragePreference](../src/settings.rs) | `keep_local_copy`, `directory` | [overleaf](../blood/overleaf.blood) |
| `ltex` | [LtexSettings](../src/ltex/settings.rs) | `enabled`, `follow_document_language`, `oxford_spelling`, `mode`, `idle_timeout_seconds`, `executable`, `command`, `configuration` | [ltex_settings](../blood/ltex_settings.blood) |
| `typst`, `tinymist`, `tex.tectonic`, `tex.texlab`, `tex.badness`, `tex.tex_fmt` | [ToolPreference](../src/settings.rs) | `command`, `mode`, `custom_path` | [tool_settings](../blood/tool_settings.blood) |
| `*.command`, `tex.system_command` | [CommandCustomization](../src/tool_command.rs) | `arguments`, `environment`, `directory` | [tool_settings](../blood/tool_settings.blood) |
| `tex.latexmk`, `tex.bibtex`, `tex.biber` | [SystemTool](../src/tex/settings.rs) | `executable`, `arguments` | [tool_settings](../blood/tool_settings.blood) |
| `bibliography` | [EditorSettings](../src/citation_import/bibtex.rs) | `lint`, `format_on_manual_save`, `sort_entries`, `sort_fields` | [bib_format](../blood/bib_format.blood) |
| `comment_controls` | [Settings](../src/comment_controls.rs) | `both`, `formatting`, `diagnostics` | [directives](../blood/directives.blood) |
| `autofix` | [Settings](../src/tex/autofix.rs) | `enabled` | [fix_rules](../blood/fix_rules.blood) |
| `rainbow_brackets` | [RainbowBrackets](../src/rainbow.rs) | `enabled`, `palettes` | [bracket_settings](../blood/bracket_settings.blood) |
| `highlight_rules[]` | [HighlightRule](../src/editor_decoration.rs) | `text`, `enabled`, `style` | [emphasis](../blood/emphasis.blood) |
| `snippets[]`, `snippet_presets[]` | [Snippet](../src/snippets.rs) | `prefix`, `description`, `language`, `body`, `enabled`, `placeholder_open`, `placeholder_close`, `scope`, `line_start` | [snippets](../blood/snippets.blood) |
| `templates[]` | [Template](../src/document_templates.rs) | `name`, `language`, `source` | [templates](../blood/templates.blood) |
| `tex_prose_rules` | [TexProseRules](../src/writing/prose_rules.rs) | `commands`, `environments` | [writing_rules](../blood/writing_rules.blood) |
| `typst_overrides` | [TypstOverrideThemes](../src/syntax_theme.rs) | `light`, `dark` | [typst_styles](../blood/typst_styles.blood) |

## Test scenes and launch options

All 74 [Rust scenes](../src/screenshot.rs) have a [Blood capture](../blood/snapshot_setup.blood). 73 use the same name. The [comparison gallery](../blood/tests/reference_gallery.py) pairs the original Rename dialog with the in-place name editor. The [scene journey](../blood/tests/scene_inventory.py) runs real windows with private input.

| Viewport scene | Blood capture |
|---|---|
| `activity-panel` | Registered |
| `alert-dialog` | Registered |
| `asset-preview` | Registered |
| `bracket-settings` | Registered |
| `build-menu` | Additional |
| `commands` | Additional |
| `delimiter-match` | Registered |
| `diagnostic-tooltip` | Registered |
| `diff-reveal` | Registered |
| `document-font-selector` | Registered |
| `draw-symbol` | Registered |
| `edit-menu` | Registered |
| `editor-context-menu` | Registered |
| `empty-workspace` | Registered |
| `encoding-import` | Registered |
| `explorer-context-menu` | Registered |
| `explorer-drop` | Registered |
| `explorer-maximized` | Registered |
| `file-menu` | Registered |
| `find-replace` | Registered |
| `find-sticky-context` | Registered |
| `folding` | Registered |
| `font-completion` | Registered |
| `function-tooltip` | Registered |
| `git-chunk` | Registered |
| `git-editor` | Registered |
| `git-panel` | Registered |
| `help-menu` | Additional |
| `highlight-settings` | Additional |
| `icons` | Registered |
| `latexdiff` | Registered |
| `layout-menu` | Additional |
| `main` | Registered |
| `mitex-dollars` | Registered |
| `overwrite-dialog` | Registered |
| `packages` | Registered |
| `pdfium-preview` | Registered |
| `pdfium-reveal` | Registered |
| `preview-compiling` | Registered |
| `preview-controls` | Registered |
| `preview-native-window` | Registered |
| `preview-window` | Registered |
| `problems-panel` | Registered |
| `rainbow-brackets` | Registered |
| `rename-dialog` | Replaced by `rename-inline` |
| `save-dialog` | Registered |
| `settings-colors` | Registered |
| `settings-compiler` | Additional |
| `settings-dark-theme-picker` | Registered |
| `settings-editor` | Registered |
| `settings-font-picker` | Registered |
| `settings-status` | Registered |
| `settings-theme-picker` | Registered |
| `settings-tools` | Registered |
| `settings-tooltip` | Registered |
| `settings-window` | Registered |
| `shortcuts` | Registered |
| `snippets` | Registered |
| `source-reveal` | Registered |
| `status-log` | Registered |
| `sticky-context` | Registered |
| `table-editor` | Registered |
| `table-editor-narrow` | Registered |
| `table-editor-tex` | Registered |
| `table-editor-tex-merged` | Registered |
| `table-editor-tex-narrow` | Registered |
| `tabs` | Registered |
| `tabs-image` | Registered |
| `tabs-pdf` | Registered |
| `templates` | Registered |
| `terminal-icons` | Registered |
| `terminal-maximized` | Registered |
| `terminal-panel` | Registered |
| `tex-display-math-menu` | Registered |
| `tex-inline-math-menu` | Registered |
| `typst-overrides-window` | Registered |
| `unicode-completion` | Registered |
| `view-menu` | Additional |
| `window-color` | Registered |
| `workspace-chooser` | Registered |
| `writing-checks` | Registered |

### Interface icons

The [icon sheet](../blood/snapshot_icons.blood) renders the [reference inventory](../src/app/icons.rs) with Blood UI at 14 and 56 points. The final row shows both application icons at two sizes.

| Rust icon | Blood symbol |
|---|---|
| `Check` | `checkmark` |
| `Save` | `square.and.arrow.down` |
| `Document` | `doc.text` |
| `Copy` | `doc.on.doc` |
| `Trash` | `trash` |
| `Link` | `link` |
| `Close` | `xmark` |
| `Down` | `chevron.down` |
| `FitWidth` | `arrow.left.and.right` |
| `Search` | `magnifyingglass` |
| `Explorer` | `sidebar.left` |
| `Code` | `chevron.left.forwardslash.chevron.right` |
| `Split` | `rectangle.split.2x1` |
| `Preview` | `doc.richtext` |
| `Contrast` | `circle.lefthalf.filled` |
| `Stage` | `plus` |
| `Unstage` | `minus` |
| `Diff` | `plus.forwardslash.minus` |
| `DiffAll` | `rectangle.split.2x1.fill` |
| `Commit` | `checkmark.circle` |
| `Push` | `arrow.up` |
| `Pull` | `arrow.down` |
| `Fetch` | `arrow.triangle.2.circlepath` |
| `Revert` | `arrow.uturn.backward` |
| `InitializeGit` | `arrow.triangle.branch` |
| `Pause` | `pause.fill` |
| `Play` | `play.fill` |
| `Plus` | `plus.circle` |
| `Compile` | `hammer` |
| `CompileFilled` | `hammer.fill` |
| `Spanner` | `wrench.and.screwdriver` |
| `Maximize` | `arrow.up.left.and.arrow.down.right` |
| `Restore` | `arrow.down.right.and.arrow.up.left` |
| `Panel` | `rectangle.bottomthird.inset.filled` |
| `Menu` | `line.3.horizontal` |
| `Next` | `chevron.right` |
| `Previous` | `chevron.left` |
| `Refresh` | `arrow.clockwise` |
| `Power` | `power` |
| `Eye` | `eye` |
| `EyeClosed` | `eye.slash` |
| `Up` | `chevron.up` |
| `Warning` | `exclamationmark.triangle` |
| `Waiting` | `clock` |
| `ZoomIn` | `plus.magnifyingglass` |
| `ZoomOut` | `minus.magnifyingglass` |
| `Folder` | `folder` |
| `File` | `doc` |

| Rust launch option | Blood parser |
|---|---|
| `--check-runtime` | Recognized |
| `--check-settings` | Recognized |
| `--check-toolchain` | Recognized |
| `--no-ui-screenshot-exit` | Recognized |
| `--no-ui-screenshots` | Recognized |
| `--no-ui-theme-invert` | Recognized |
| `--ui-screenshot` | Recognized |
| `--ui-screenshot-exit` | Recognized |
| `--ui-screenshot-latest` | Recognized |
| `--ui-screenshot-settle` | Recognized |
| `--ui-screenshot-shortcut` | Recognized |
| `--ui-screenshot-step` | Recognized |
| `--ui-screenshot-subdir` | Recognized |
| `--ui-screenshots` | Recognized |
| `--ui-snapshot-scene` | Recognized |
| `--ui-theme` | Recognized |
| `--ui-theme-hue-shift` | Recognized |
| `--ui-theme-invert` | Recognized |
| `--version` | Recognized |

The [Blood CLI](../blood/CLI.md) also supports compile, drive, scenes and renderer selection.

## Local tool reference

The command form, diagnostic preset and offline reference are separate features.

| Rust tool | Blood reference | Diagnostic presets |
|---|---|---|
| typst | 0.15.1 · 2 examples · 2 links | — |
| tinymist | 0.15.14 · 3 examples · 2 links | Available |
| tectonic | 0.17.0 · 4 examples · 2 links | Available |
| texlab | 5.26.0 · 3 examples · 2 links | Available |
| badness | 1.0.0 · 4 examples · 3 links | Available |
| tex-fmt | 0.6.0 · 4 examples · 1 link | — |
| ltex | 19.0.0 / jdk-25.0.5.1+2 · 3 examples · 3 links | Available |
| harper | 3.2.0 · 3 examples · 2 links | Available |
| liquid | Deferred | Deferred |
| tex-engine | TeX Live 2025: pdfTeX 1.40.27 / XeTeX 0.999997 / LuaHBTeX 1.21.0 · 2 examples · 2 links | Available |
| latexmk | 4.86a (TeX Live 2025) · 2 examples · 1 link | — |
| bibtex | 0.99d (TeX Live 2025) · 2 examples · 1 link | — |
| biber | 2.20 (TeX Live 2025) · 2 examples · 1 link | — |
| latexdiff | 1.3.4 · 3 examples · 1 link | — |
| texdoc | 4.1.1 (TeX Live 2025) · 3 examples · 2 links | — |

## Source grammars

The [offline importer](../blood/grammar_data.py) reads the syntax data pinned by the Rust build. The [editor checks](../blood/tests/source_languages.py) exercise all 189 generic suffixes and 19 first-line recognizers. Dedicated document modes keep their own routing. The last definition of a suffix wins. The catalog also contains helpers used inside other languages.

| Grammar or tag | File suffixes after precedence | First-line detection |
|---|---|---|
| ActionScript | `as` | — |
| AppleScript | `applescript`, `script editor` | Yes |
| ASP | `asa` | — |
| Batch File | `bat`, `cmd` | — |
| BibTeX | — | — |
| Bourne Again Shell (bash) | `bash`, `fish`, `sh`, `zsh` | Yes |
| C | `c` | Yes |
| C# | `cs`, `csx` | — |
| C++ | `c++`, `cc`, `cp`, `cpp`, `cxx`, `h++`, `hh`, `hpp`, `hxx`, `inl`, `ipp` | Yes |
| camlp4 | — | — |
| Cargo Build Results | — | — |
| Clojure | `clj` | — |
| commands-builtin-shell-bash | — | — |
| CSS | `css` | — |
| D | `d`, `di` | Yes |
| Diff | `diff`, `patch` | Yes |
| Erlang | `emakefile`, `erl`, `hrl` | — |
| Go | `go` | Yes |
| Graphviz (DOT) | `dot`, `gv` | — |
| Groovy | `gradle`, `groovy`, `gvy` | — |
| Haskell | `hs` | — |
| HTML | `htm`, `html`, `inc`, `shtml`, `tmpl`, `tpl`, `xhtml` | Yes |
| HTML (ASP) | `asp` | — |
| HTML (Erlang) | `yaws` | — |
| HTML (Rails) | `erb`, `rails`, `rhtml` | — |
| HTML (Tcl) | `adp` | — |
| Java | `bsh`, `java` | — |
| Java Properties | `properties` | — |
| Java Server Page (JSP) | `jsp` | — |
| JavaDoc | — | — |
| JavaScript | `htc`, `js` | Yes |
| JavaScript (Rails) | — | — |
| JSON | `sublime-build`, `sublime-color-scheme`, `sublime-commands`, `sublime-completions`, `sublime-keymap`, `sublime-macro`, `sublime-menu`, `sublime-mousemap`, `sublime-project`, `sublime-settings`, `sublime-theme` | — |
| LaTeX | — | — |
| LaTeX Log | — | Yes |
| Lisp | `cl`, `clisp`, `el`, `fasl`, `l`, `lisp`, `lsp`, `mud`, `scm`, `ss` | — |
| Literate Haskell | `lhs` | — |
| Lua | `lua` | — |
| Make Output | — | — |
| Makefile | `gnumakefile`, `mak`, `make`, `makefile`, `mk`, `ocamlmakefile` | Yes |
| Markdown | `markdn` | — |
| MATLAB | `matlab` | — |
| MultiMarkdown | — | Yes |
| NAnt Build File | `build` | — |
| Objective-C | `h`, `m` | — |
| Objective-C++ | `mm` | — |
| OCaml | `ml`, `mli` | — |
| OCamllex | `mll` | — |
| OCamlyacc | `mly` | — |
| Pascal | `dpr`, `p`, `pas` | — |
| Perl | `pl`, `pm`, `pod`, `t` | Yes |
| PHP | `php`, `php3`, `php4`, `php5`, `php7`, `phps`, `phpt`, `phtml` | Yes |
| PHP Source | — | — |
| Plain Text | `txt` | — |
| Python | `cpy`, `gyp`, `gypi`, `pxd`, `pxi`, `py`, `py3`, `pyi`, `pyw`, `pyx`, `rpy`, `sconscript`, `sconstruct`, `snakefile`, `wscript` | Yes |
| R | `r`, `rprofile`, `s` | — |
| R Console | — | — |
| Rd (R Documentation) | `rd` | — |
| Regular Expression | `re` | — |
| Regular Expressions (Javascript) | — | — |
| Regular Expressions (Python) | — | — |
| reStructuredText | `rest`, `rst` | — |
| Ruby | `appfile`, `appraisals`, `berksfile`, `brewfile`, `capfile`, `cgi`, `cheffile`, `deliverfile`, `fastfile`, `fcgi`, `gemfile`, `gemspec`, `guardfile`, `irbrc`, `jbuilder`, `podspec`, `prawn`, `rabl`, `rake`, `rakefile`, `rantfile`, `rb`, `rbx`, `rjs`, `scanfile`, `simplecov`, `snapfile`, `thor`, `thorfile`, `vagrantfile` | Yes |
| Ruby Haml | `haml`, `sass` | — |
| Ruby on Rails | `builder`, `rxml` | — |
| Rust | `rs` | — |
| Scala | `sbt`, `scala` | — |
| Shell-Unix-Generic | — | — |
| SQL | `ddl`, `dml`, `sql` | — |
| SQL (Rails) | `erbsql` | — |
| Tcl | `tcl` | — |
| TeX | — | — |
| Textile | `textile` | Yes |
| XML | `dtml`, `opml`, `rss`, `tld`, `xml`, `xsd`, `xslt` | Yes |
| YAML | `sublime-syntax`, `yaml`, `yml` | Yes |
