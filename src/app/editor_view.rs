//! Source editor widgets and completion rendering.
use super::*;

use eframe::egui::text::{ByteIndex, LayoutJob, LayoutSection};
use tiptoptyp_core::document::{EditorHistoryInput, EditorStroke};

impl EditorApp {
    pub(super) fn focus_source_editor(&mut self, context: &egui::Context) {
        self.auto_pair_input.cancel();
        if self.document().kind().preview_only() {
            return;
        }
        if self.view_mode == ViewMode::Preview {
            self.view_mode = ViewMode::Split;
        }
        self.explorer.clear_keyboard_focus();
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if let Some(webview) = &self.webview {
            let _ = webview.focus_parent();
        }
        crate::window_host::focus(
            context,
            context.viewport_id(),
            crate::window_host::FocusCause::UserAction,
        );
        let editor = source_editor_id(context);
        context.memory_mut(|m| m.request_focus(editor));
        context.request_repaint();
    }

    pub(super) fn insert_editor_text(&mut self, context: &egui::Context, text: &str) {
        if self.reject_read_only_edit(context) {
            return;
        }
        let snapshot = self.editor_snapshot(context);
        let range = snapshot.cursor.as_sorted_char_range();
        let start = snapshot
            .source
            .char_indices()
            .nth(range.start.0)
            .map_or(snapshot.source.len(), |(i, _)| i);
        let end = snapshot
            .source
            .char_indices()
            .nth(range.end.0)
            .map_or(snapshot.source.len(), |(i, _)| i);
        self.document_mut().edit(snapshot.cursor, |source| {
            source.replace_range(start..end, text)
        });
        let cursor = CCursorRange::one(CCursor::new(range.start.0 + text.chars().count()));
        self.store_editor_cursor(context, cursor);
        self.mark_edited();
        let editor = source_editor_id(context);
        context.memory_mut(|m| m.request_focus(editor));
    }
    pub(super) fn insert_generated_symbol(
        &mut self,
        context: &egui::Context,
        symbol: &crate::handwriting::Insertion,
    ) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if self.document().kind() != DocumentKind::Tex {
            self.insert_editor_text(context, &symbol.text);
            return;
        }
        let snapshot = self.editor_snapshot(context);
        let range = snapshot.cursor.as_sorted_char_range();
        let Some(bytes) = char_range_to_byte_range(&snapshot.source, range.start.0..range.end.0)
        else {
            return;
        };
        let required =
            crate::tex::imports::Requirements::symbol(&symbol.text, symbol.package.as_deref());
        let edit = match crate::tex::imports::prepare_edit(
            &snapshot.source,
            bytes,
            &symbol.text,
            range.start.0 + symbol.text.chars().count(),
            &required,
        ) {
            Ok(edit) => edit,
            Err(error) => {
                self.show_file_error(error);
                return;
            }
        };
        self.document_mut().edit(snapshot.cursor, |source| {
            source.replace_range(edit.byte_range, &edit.replacement)
        });
        self.store_editor_cursor(context, CCursorRange::one(CCursor::new(edit.cursor)));
        self.mark_edited();
        let editor = source_editor_id(context);
        context.memory_mut(|m| m.request_focus(editor));
    }

    pub(super) fn show_find_bar(&mut self, ui: &mut egui::Ui) {
        let source = self.tabs.current_record().document.source();
        let document_key = self.document().key();
        let enabled = !self.source_edit_blocked();
        let actions = {
            let _queued = crate::child_view::begin_queued_edit_events(
                ui.ctx(),
                &mut self.find_bar.edit_events,
            );
            find_bar::show(ui, &mut self.find_bar, source, document_key, enabled)
        };
        self.apply_find_actions(
            ui.ctx(),
            actions.previous,
            actions.next,
            actions.replace_one,
            actions.replace_all,
        );
    }

    pub(super) fn apply_find_actions(
        &mut self,
        context: &egui::Context,
        find_previous: bool,
        find_next: bool,
        replace_one: bool,
        replace_all: bool,
    ) {
        let search_revision = self.document().key();
        if find_previous {
            let source = self.tabs.current_record().document.source();
            self.pending_editor_selection = self
                .find_bar
                .search
                .previous(
                    source,
                    search_revision,
                    &self.find_bar.query,
                    self.find_bar.case_sensitive,
                    self.find_bar.regex,
                )
                .map(|matched| EditorSelection::Search(matched.char_range.clone()));
        }
        if find_next {
            let source = self.tabs.current_record().document.source();
            self.pending_editor_selection = self
                .find_bar
                .search
                .next(
                    source,
                    search_revision,
                    &self.find_bar.query,
                    self.find_bar.case_sensitive,
                    self.find_bar.regex,
                )
                .map(|matched| EditorSelection::Search(matched.char_range.clone()));
        }
        if (replace_one || replace_all) && self.reject_read_only_edit(context) {
            return;
        }
        if replace_one {
            let snapshot = self.editor_snapshot(context);
            let find_query = &self.find_bar.query;
            let replacement = &self.find_bar.replacement;
            let find_case_sensitive = self.find_bar.case_sensitive;
            let find_regex = self.find_bar.regex;
            let search = &mut self.find_bar.search;
            let document = &mut self.tabs.current_record_mut().document;
            let replaced = document.edit(snapshot.cursor, |source| {
                search.replace_one(
                    source,
                    search_revision,
                    find_query,
                    replacement,
                    find_case_sensitive,
                    find_regex,
                )
            });
            let changed = document.key() != search_revision;
            if replaced {
                self.pending_editor_selection = self
                    .find_bar
                    .search
                    .selected()
                    .map(|matched| EditorSelection::Search(matched.char_range.clone()));
                if changed {
                    self.mark_edited();
                    self.report_action(NoticeKind::Success, "Replaced 1 match");
                } else {
                    self.report_action(NoticeKind::Info, "Replacement matches the current text");
                }
            } else {
                self.report_action(NoticeKind::Info, "No match to replace");
            }
        }
        if replace_all {
            let snapshot = self.editor_snapshot(context);
            let find_query = &self.find_bar.query;
            let replacement = &self.find_bar.replacement;
            let find_case_sensitive = self.find_bar.case_sensitive;
            let find_regex = self.find_bar.regex;
            let search = &mut self.find_bar.search;
            let document = &mut self.tabs.current_record_mut().document;
            let count = document.edit(snapshot.cursor, |source| {
                search.replace_all(
                    source,
                    search_revision,
                    find_query,
                    replacement,
                    find_case_sensitive,
                    find_regex,
                )
            });
            let changed = document.key() != search_revision;
            if changed {
                self.mark_edited();
                let matches = count_label(count, "match", "matches");
                self.report_action(NoticeKind::Success, format!("Replaced {matches}"));
            } else if count == 0 {
                self.report_action(NoticeKind::Info, "No matches to replace");
            } else {
                self.report_action(NoticeKind::Info, "Replacement matches the current text");
            }
        }
    }

    pub(super) fn compact_parked_source_scroll(&self, context: &egui::Context) {
        let editor = source_editor_id(context);
        let snapshot_id = editor.with("resize-anchor");
        let caret = egui::text_edit::TextEditState::load(context, editor)
            .and_then(|state| state.cursor.char_range())
            .map(|range| range.primary);
        let document = self.document().key();
        context.data_mut(|data| {
            if let Some(snapshot) = data.get_temp::<editor_scroll::Snapshot>(snapshot_id) {
                data.remove::<editor_scroll::Snapshot>(snapshot_id);
                if snapshot.document == document {
                    data.insert_temp(
                        snapshot_id,
                        snapshot.compact(caret.unwrap_or_else(|| snapshot.galley.end())),
                    );
                }
            }
        });
    }

    pub(super) fn show_editor(&mut self, ui: &mut egui::Ui) {
        if self.source_edit_blocked() {
            self.editor_completion = None;
            self.snippet_session = None;
        }
        if self.overleaf.review.is_some() {
            self.show_overleaf_review_panel(ui);
            return;
        }
        if self.version_history.is_some() {
            self.show_version_history_panel(ui);
            return;
        }
        if self.document_diff.is_some()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            let cursor = self.editor_snapshot(ui.ctx()).cursor.as_sorted_char_range();
            self.close_document_diff();
            self.pending_editor_selection =
                Some(EditorSelection::Focus(cursor.start.0..cursor.end.0));
            self.focus_source_editor(ui.ctx());
            // Render the normal editor in this same pass. An empty return
            // lets egui shrink the resizable side panel to its minimum.
        }
        if self.document_diff.is_some() && !self.source_edit_blocked() {
            self.show_document_diff(ui);
            return;
        }

        if let Some(path) = self.document().path().clone()
            && !path.starts_with(&self.workspace_root)
        {
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!(
                    "Outside this workspace: {}",
                    self.overleaf_workspace_label()
                        .unwrap_or_else(|| self.workspace_root.display().to_string())
                ));
                if ui
                    .button("Switch to this workspace root")
                    .on_hover_text(self.document_location_label(path.parent().unwrap_or(&path)))
                    .clicked()
                {
                    let root = discover_project_root(path.parent().unwrap_or(&path));
                    self.finish_open_folder_selection(root, ui.ctx());
                }
            });
        }
        let drop_id = viewport_scoped_id(ui.ctx(), "explorer-source-drop");
        if let Some((path, position)) = ui
            .ctx()
            .data_mut(|data| data.remove_temp::<(PathBuf, Pos2)>(drop_id))
            && ui.max_rect().contains(position)
            && !self.reject_read_only_edit(ui.ctx())
        {
            let text = self
                .document()
                .path()
                .as_deref()
                .and_then(Path::parent)
                .and_then(|base| path.strip_prefix(base).ok())
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            self.insert_editor_text(ui.ctx(), &text);
        }

        let _span = crate::performance::span("ui.source");
        let read_only = self.source_edit_blocked();
        if self.overleaf_source_locked() {
            let open = ui
                .horizontal(|ui| {
                    ui.weak("Overleaf · read-only until synced");
                    ui.small_button("Open Overleaf").clicked()
                })
                .inner;
            if open {
                self.begin_overleaf(ui.ctx());
            }
        }
        if self.table_editor.is_some() {
            egui::Frame::new()
                .fill(ui.visuals().selection.bg_fill.gamma_multiply(0.15))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Read-only · Table editor open");
                        ui.label("Scroll, select and copy code. Apply or cancel the table draft to resume editing.");
                    });
                });
        }
        offer_file_drop_target(ui, ui.max_rect(), FileDropTarget::Editor);
        ui.set_min_width(ui.available_width());
        if self.document().reset_editor_history {
            let mut state =
                egui::text_edit::TextEditState::load(ui.ctx(), source_editor_id(ui.ctx()))
                    .unwrap_or_default();
            reset_source_widget_undo(&mut state);
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
            state.store(ui.ctx(), source_editor_id(ui.ctx()));
            self.document_mut().set_history_reset(false);
        }
        let vim_source = source_editor_id(ui.ctx());
        if self
            .vim_source_mode()
            .is_some_and(|mode| mode != vim::Mode::Insert)
            && self.vim_editor.suppresses_text_edit()
            && ui.memory(|memory| memory.has_focus(vim_source))
        {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    matches!(event, egui::Event::Paste(_)) || !source_mutating_event(event)
                });
            });
        }
        let vim_reveal = self.vim_editor.take_reveal();
        self.prepare_editor_data();
        let inline_hints = self.prepare_tex_inline_hints(ui);
        self.refresh_diagnostic_tooltip(ui.ctx());
        let diagnostic_source = self.diagnostic_presentation();
        let diagnostic_tab = self.tabs.active_id();
        let source_metrics = self.editor_data.source_metrics();
        let line_diagnostics = self.editor_data.line_diagnostics();
        let available_width = ui.available_width();
        let line_count = source_metrics.line_count;
        let longest_line = source_metrics.longest_line_chars;
        let longest_diagnostic = self.editor_data.longest_diagnostic_chars();
        let unwrapped_editor_width = available_width
            .max(
                (longest_line as f32 * METRICS.editor.source_character_width)
                    + (longest_diagnostic as f32 * METRICS.editor.diagnostic_character_width)
                    + METRICS.editor.unwrapped_width_padding,
            )
            .max(METRICS.editor.unwrapped_minimum_width);
        let sticky_context_snapshot = matches!(
            self.snapshot_scene,
            Some(UiSnapshotScene::StickyContext | UiSnapshotScene::FindStickyContext)
        );
        let folding_snapshot = self.snapshot_scene == Some(UiSnapshotScene::Folding);
        let line_wrap = sticky_context_snapshot || folding_snapshot || self.settings.line_wrap;
        let line_numbers =
            sticky_context_snapshot || folding_snapshot || self.settings.line_numbers;
        let git_gutter = self
            .git_editor
            .has_gutter(self.document().path().as_deref());
        let line_number_width =
            line_numbers.then(|| line_number_column_width(ui, line_count, &theme::editor_font()));
        let gutter_width = editor_gutter_width(line_number_width, git_gutter);
        let dark_mode = ui.visuals().dark_mode;
        let document_kind = self.document().kind();
        let contexts = if document_kind.is_typst_or_tex() {
            self.editor_data.context_regions()
        } else {
            Arc::from([])
        };
        let document_key = self.document().key();
        let source_snapshot = self.editor_data.source_snapshot();
        self.folding_mut()
            .prepare(document_key, source_snapshot, &contexts);
        if !line_numbers {
            self.folding_mut().expand_all();
        }
        if let Some(reveal) = vim_reveal {
            self.folding_mut().reveal(reveal.at);
        }
        let fold_marker = ui.painter().layout_no_wrap(
            "...".into(),
            theme::editor_font(),
            ui.visuals().weak_text_color(),
        );
        let fold_marker_width = fold_marker.size().x + 8.0;
        self.folding_mut().set_marker_width(fold_marker_width);
        let highlight_path = (!document_kind.is_typst())
            .then(|| self.document().path().clone())
            .flatten()
            .or_else(|| {
                // A syntax hint only: an unsaved TeX tab already has a language.
                (document_kind == DocumentKind::Tex).then(|| PathBuf::from("Untitled.tex"))
            });
        let asset_source_path = document_kind
            .is_typst_or_tex()
            .then(|| self.document().path().clone())
            .flatten();
        let asset_workspace_root = asset_source_path
            .as_ref()
            .map(|_| self.workspace_root.clone());
        let source_preview_trigger = self.settings.source_preview_trigger;
        let preview_jump_enabled = (document_kind.is_typst() && self.interactive_preview_active())
            || (document_kind == DocumentKind::Tex && self.synctex.artifact.is_some());
        let sticky_context_enabled = document_kind.is_typst_or_tex()
            && (sticky_context_snapshot || self.settings.sticky_context_rows);
        let snapshot_scroll_offset = source_editor_snapshot_scroll_offset(self.snapshot_scene);
        let (search_highlight_matches, selected_search_match) = if self.find_bar.visible {
            let document_key = self.document().key();
            let source = self.tabs.current_record().document.source();
            let matches = self
                .find_bar
                .search
                .results(
                    source,
                    document_key,
                    &self.find_bar.query,
                    self.find_bar.case_sensitive,
                    self.find_bar.regex,
                )
                .iter()
                .map(|matched| matched.byte_range.clone())
                .collect::<Vec<_>>();
            let selected = self
                .find_bar
                .search
                .selected()
                .map(|matched| matched.byte_range.clone());
            (matches, selected)
        } else {
            (Vec::new(), None)
        };
        let completion_edit_triggered = document_kind.is_typst_or_tex()
            && ui.input(|input| completion_requested_after_events(&input.events));
        let overleaf_reveal = self.take_overleaf_reveal(ui);
        if let Some(at) = overleaf_reveal {
            self.folding_mut().reveal(at);
        }
        if let Some(selection) = self.pending_editor_selection.clone() {
            let selection = selection.range();
            self.folding_mut().reveal(selection.start);
            self.folding_mut().reveal(selection.end);
            // Install explicit destinations before TextEdit handles input and
            // scrolls. Its old caret may lie inside a still-collapsed region;
            // revealing that stale caret after layout changes the coordinates
            // underneath the pending jump.
            let id = source_editor_id(ui.ctx());
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(selection.start),
                CCursor::new(selection.end),
            )));
            state.store(ui.ctx(), id);
        }
        let editor_id = source_editor_id(ui.ctx());
        if !read_only
            && self.settings.ascii_punctuation
            && ui.memory(|memory| memory.has_focus(editor_id))
        {
            ui.input_mut(|input| {
                crate::auto_pairs::ascii_punctuation(&mut input.events);
            });
        }
        let overleaf_cursors = self.overleaf_presence_for_active();
        let particle_settings = self.settings.editor_effects;
        let typing_intent = editor_particles::capture(
            ui,
            editor_id,
            editor_particles::input_enabled(particle_settings) && !read_only,
        );
        let snapshot_before_edit = self.editor_snapshot(ui.ctx());
        let fold_press_id = source_editor_id(ui.ctx()).with("fold-press-cursor");
        if ui.input(|i| i.pointer.primary_pressed()) {
            ui.ctx()
                .data_mut(|d| d.insert_temp(fold_press_id, snapshot_before_edit.cursor));
        }
        let available_size = ui.available_size();
        let viewport_snapshot_id = source_editor_id(ui.ctx()).with("resize-anchor");
        let (previous_viewport, compact_viewport) = ui.ctx().data(|data| {
            let previous = data.get_temp::<editor_scroll::Snapshot>(viewport_snapshot_id);
            let compact = previous
                .is_none()
                .then(|| data.get_temp::<editor_scroll::CompactSnapshot>(viewport_snapshot_id))
                .flatten();
            (previous, compact)
        });
        let resize_anchor = if self.pending_editor_selection.is_some() {
            None
        } else if let Some(previous) = previous_viewport {
            previous.resize_anchor(
                document_key,
                available_size,
                snapshot_before_edit.cursor.primary,
            )
        } else {
            compact_viewport
                .and_then(|previous| previous.resize_anchor(document_key, available_size))
        };
        self.highlighter
            .set_rainbow_brackets(self.settings.rainbow_brackets);
        self.generic_highlighter
            .set_rainbow_brackets(self.settings.rainbow_brackets);
        let indent_spaces = self.settings.indent_spaces;
        let surround_enabled = self.settings.auto_pair_delimiters;
        let auto_pair_enabled = surround_enabled && document_kind.is_typst_or_tex();
        let auto_pair_syntax = &mut self.auto_pair_syntax;
        let highlight_local_uses = self.settings.highlight_local_uses
            && matches!(document_kind, DocumentKind::Typst | DocumentKind::Tex);
        let accent = theme::palette(ui.ctx()).accent;
        self.highlighter.set_decorations(
            highlight_local_uses,
            &self.settings.highlight_rules,
            accent,
        );
        self.generic_highlighter.set_decorations(
            highlight_local_uses,
            &self.settings.highlight_rules,
            accent,
        );
        let guide_levels = &mut self.guide_levels;
        let indentation_guides = self.settings.indentation_guides;
        let indentation_guide_character = &self.settings.indentation_guide_character;
        let highlighter = &mut self.highlighter;
        let source_rows = &mut self.source_rows;
        let active_tab = self
            .tabs
            .active_id()
            .expect("editor requires an active tab");
        let pair_owner = crate::auto_pairs::provisional::Owner {
            document: document_key,
            tab: active_tab,
            editor: editor_id.with("source"),
        };
        let auto_pair_input = &mut self.auto_pair_input;
        auto_pair_input.reconcile(
            pair_owner,
            self.tabs.current_record().document.source(),
            snapshot_before_edit
                .cursor
                .is_empty()
                .then_some(snapshot_before_edit.cursor.primary.index.0),
            auto_pair_enabled
                && document_kind == DocumentKind::Tex
                && !read_only
                && ui.memory(|memory| memory.has_focus(editor_id)),
        );
        let record = self.tabs.current_record_mut();
        let document = &mut record.document;
        let folding = &mut record.folding;
        let generic_highlighter = &mut self.generic_highlighter;
        let pending_selection = self.pending_editor_selection.take();
        let history_input = if read_only
            || pending_selection.is_some()
            || !ui.memory(|memory| memory.has_focus(editor_id))
        {
            EditorHistoryInput::Boundary
        } else {
            ui.input(|input| {
                history_input(
                    &input.events,
                    input.focused && !input.pointer.any_pressed(),
                    snapshot_before_edit.cursor,
                    input.time,
                )
            })
        };
        let backspace_run = if !read_only
            && pending_selection.is_none()
            && snapshot_before_edit.cursor.is_empty()
            && ui.memory(|memory| memory.has_focus(editor_id))
        {
            let caret = snapshot_before_edit.cursor.primary;
            let byte = self.editor_data.char_to_byte(caret.index.0);
            ui.input(|input| {
                (!input.pointer.any_down())
                    .then(|| {
                        crate::auto_pairs::BackspaceRun::from_events(&input.events, caret, byte)
                    })
                    .flatten()
            })
        } else {
            None
        };
        let mut changed = false;
        let mut folds_changed = false;
        let mut preview_jump_char = None;
        let mut git_chunk_clicked = None;
        let mut git_overview_markers = Vec::new();
        let mut clicked_web_link = None;
        let mut clicked_label_count = None;
        let tooltip_request = self.tooltip_request;
        let mut hovered_semantic_token = None;
        let mut hovered_tex_reference = None;
        let mut hovered_asset_literal = false;
        let mut popup_request = None;
        let mut completion_cursor: Option<usize> = None;
        let mut table_cursor = None;
        let mut completion_anchor: Option<Rect> = None;
        let mut editor_has_focus = false;
        let mut overleaf_cursor = None;
        let editor_base_slot = ui.painter().add(egui::Shape::Noop);
        let editor_margin = egui::Margin {
            left: gutter_width,
            right: theme::SPACE.small as i8,
            top: theme::SPACE.tight as i8,
            bottom: theme::SPACE.tight as i8,
        };

        let scroll_area = egui::ScrollArea::new([!line_wrap, true])
            .id_salt(("source-editor-scroll", active_tab))
            .auto_shrink([false, false])
            .animated(
                resize_anchor.is_none()
                    && self.pending_hunk_popup.is_none()
                    && overleaf_reveal.is_none(),
            );
        // egui collapses the caret to the press point for any pointer button,
        // including right-click. The stored state is still the previous
        // frame's until the editor below runs, so stash a press inside the
        // selection for the click frame to restore.
        let pre_frame_selection =
            egui::text_edit::TextEditState::load(ui.ctx(), source_editor_id(ui.ctx()))
                .and_then(|state| state.cursor.char_range())
                .filter(|range| {
                    let sorted = range.as_sorted_char_range();
                    sorted.start != sorted.end
                });
        let scroll_area = if let Some(offset) = snapshot_scroll_offset {
            scroll_area.vertical_scroll_offset(offset)
        } else {
            scroll_area
        };
        let show_source = |ui: &mut egui::Ui, viewport: Rect| {
            let effect_paint = editor_particles::prepare_shake(ui, editor_id, particle_settings);
            let visible_viewport =
                Rect::from_min_size(ui.max_rect().min + viewport.min.to_vec2(), viewport.size())
                    .intersect(ui.clip_rect());
            let editor_width = if line_wrap {
                ui.available_width()
                    .max(METRICS.editor.wrapped_minimum_width)
            } else {
                unwrapped_editor_width
            };
            let current_line_slot = ui.painter().add(egui::Shape::Noop);
            let background_slots = line_diagnostics
                .iter()
                .map(|_| ui.painter().add(egui::Shape::Noop))
                .collect::<Vec<_>>();
            let delimiter_fill_slot = ui.painter().add(egui::Shape::Noop);
            let mut frame_hints = None;
            let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
                let mut job = if document_kind.is_typst() {
                    highlighter.highlight(buffer.as_str(), dark_mode, generic_highlighter)
                } else {
                    generic_highlighter.highlight(
                        buffer.as_str(),
                        highlight_path.as_deref(),
                        dark_mode,
                    )
                };
                apply_search_highlights(
                    &mut job,
                    &search_highlight_matches,
                    selected_search_match.as_ref(),
                    search_match_color(ui.ctx(), false),
                    search_match_color(ui.ctx(), true),
                );
                job.wrap.max_width = if line_wrap {
                    folding.text_wrap_width(wrap_width)
                } else {
                    f32::INFINITY
                };
                let galley = if let Some(hints) = &inline_hints {
                    let (layout, galley) = hints.layout(ui, job);
                    frame_hints = Some((layout, galley.job.clone()));
                    galley
                } else {
                    ui.fonts_mut(|fonts| fonts.layout_job(job))
                };
                folding.layout(galley)
            };
            let document_before_edit = document.key();
            if self
                .snippet_session
                .as_ref()
                .is_some_and(|session| session.key != document_before_edit)
            {
                self.snippet_session = None;
            }
            let render_source = |source: &mut String| {
                let mut output = {
                    let mut readonly;
                    let mut pairing;
                    let buffer: &mut dyn egui::TextBuffer = if read_only {
                        readonly = source.as_str();
                        &mut readonly
                    } else {
                        pairing = ui.input(|input| {
                            crate::auto_pairs::PairingBuffer::new(
                                source,
                                auto_pair_syntax,
                                auto_pair_input,
                                pair_owner,
                                auto_pair_enabled,
                                &input.events,
                            )
                            .with_surround(surround_enabled, &input.events)
                            .with_indentation(indent_spaces)
                            .with_document_kind(document_kind)
                            .with_backspace_run(backspace_run)
                        });
                        if let Some(run) = backspace_run {
                            ui.input_mut(|input| run.retain_first(&mut input.events));
                        }
                        &mut pairing
                    };
                    let editor = egui::TextEdit::multiline(buffer)
                        .id(source_editor_id(ui.ctx()))
                        .code_editor()
                        .event_filter(egui::EventFilter {
                            tab: true,
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: self.settings.vim_mode && !read_only,
                        })
                        .desired_width(editor_width)
                        .min_size(Vec2::new(editor_width, 0.0))
                        // The surface is painted across the complete viewport
                        // below. Keep TextEdit's own frame empty so its intrinsic
                        // document height cannot leave an internal border behind.
                        .frame(egui::Frame::new().inner_margin(editor_margin))
                        .layouter(&mut layouter);
                    // An immutable TextBuffer prevents writes, but egui still
                    // collapses its selection after an attempted edit. Exclude
                    // mutating events owned by the focused source editor;
                    // navigation, pointer selection and copying stay available.
                    if read_only_source_input(ui.ctx(), source_editor_id(ui.ctx()), read_only) {
                        editor_read_only::reject(
                            ui.ctx(),
                            source_editor_id(ui.ctx()),
                            document_key,
                        );
                    }
                    editor.show(ui)
                };
                // egui drops a retained selection when another widget takes
                // its IME ownership. Choosers and other external controls must
                // keep the source range without taking keyboard focus back.
                if !output.response.has_focus()
                    && !output.response.changed()
                    && output.response.interact_pointer_pos().is_none()
                    && !ui.input(|input| {
                        input
                            .events
                            .iter()
                            .any(|event| matches!(event, egui::Event::Ime(_)))
                    })
                    && let Some(selection) = pre_frame_selection
                {
                    output.state.cursor.set_char_range(Some(selection));
                    output.state.clone().store(ui.ctx(), output.response.id);
                }
                if output.response.changed()
                    && let Some(session) = self.snippet_session.as_mut()
                {
                    let caret = output
                        .state
                        .cursor
                        .char_range()
                        .map_or(0, |range| range.primary.index.0);
                    if let Some(caret) = session.update(source, caret) {
                        output
                            .state
                            .cursor
                            .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
                        output.state.clone().store(ui.ctx(), output.response.id);
                        ui.ctx().request_repaint();
                    } else {
                        self.snippet_session = None;
                    }
                }
                let caret = output
                    .state
                    .cursor
                    .char_range()
                    .filter(|range| range.is_empty() && output.response.has_focus())
                    .map(|range| range.primary.index.0);
                (output, caret)
            };
            let mut output = document.edit_from_editor(
                snapshot_before_edit.cursor,
                history_input,
                render_source,
            );
            auto_pair_input.finish(
                pair_owner,
                document.key(),
                document.source(),
                output
                    .state
                    .cursor
                    .char_range()
                    .filter(|range| range.is_empty())
                    .map(|range| range.primary.index.0),
                auto_pair_enabled
                    && document_kind == DocumentKind::Tex
                    && !read_only
                    && output.response.has_focus(),
                ui.ctx().cumulative_frame_nr(),
            );
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("editor.source", &output.response);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            if ui.memory(|memory| memory.owns_ime_events(output.response.id))
                && let Some(cursor) = ui
                    .ctx()
                    .output(|output| output.ime.as_ref().map(|ime| ime.cursor_rect))
            {
                // A preedit may have a selected range or a collapsed caret.
                // Observe the actual IME cursor independently of that selection.
                let mut target = output.response.clone();
                target.interact_rect = Rect::from_center_size(cursor.center(), Vec2::splat(1.0));
                crate::desktop_test::observe("editor.ime_cursor", &target);
            }
            // A closer can move the caret without modifying the document.
            // Do not invalidate completions or schedule work for that movement.
            changed = document.key() != document_before_edit;
            let frame_hints = frame_hints
                .as_ref()
                .filter(|(_, job)| {
                    Arc::ptr_eq(job, &output.galley.job)
                        && (!changed || job.text == *document.source())
                })
                .map(|(hints, _)| hints);
            if let Some(session) = self.snippet_session.as_mut() {
                session.key = document.key();
            }
            table_cursor = output
                .state
                .cursor
                .char_range()
                .map(|range| range.primary.index.0);
            if changed {
                self.editor_data.prepare_source(&document.snapshot());
                if document_kind.is_typst() {
                    self.editor_data.use_rendered_syntax(highlighter.parsed());
                }
            }
            if !changed && let Some(mut range) = output.state.cursor.char_range() {
                let vertical = ui.input(|input| {
                    if input.modifiers.alt || input.modifiers.command || input.modifiers.ctrl {
                        return None;
                    }
                    match (
                        input.key_pressed(egui::Key::ArrowUp),
                        input.key_pressed(egui::Key::ArrowDown),
                    ) {
                        (true, false) => Some(false),
                        (false, true) => Some(true),
                        _ => None,
                    }
                });
                if let Some(down) = vertical
                    && let Some(cursor) =
                        crate::folding::skip_hidden_row(&output.galley, range.primary, down)
                {
                    range.primary = cursor;
                    if !ui.input(|input| input.modifiers.shift) {
                        range.secondary = cursor;
                    }
                    output.state.cursor.set_char_range(Some(range));
                    output.state.clone().store(ui.ctx(), output.response.id);
                    ui.scroll_to_rect(
                        output
                            .galley
                            .pos_from_cursor(cursor)
                            .translate(output.galley_pos.to_vec2()),
                        None,
                    );
                    ui.ctx().request_repaint();
                }
            }
            let mut current_char = output
                .state
                .cursor
                .char_range()
                .map(|range| range.primary.index.0);
            let row_index = source_rows.rows(&output.galley);
            let line_rows = row_index.logical;
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            for (line, rows) in line_rows.iter().take(4).enumerate() {
                if let Some(row) = output.galley.rows.get(rows.start) {
                    let mut target = output.response.clone();
                    target.interact_rect = Rect::from_center_size(
                        Pos2::new(
                            output.galley_pos.x - 2.0,
                            output.galley_pos.y + row.rect().center().y,
                        ),
                        Vec2::splat(1.0),
                    );
                    if ui.clip_rect().contains(target.interact_rect.center()) {
                        crate::desktop_test::observe(&format!("editor.line_start.{line}"), &target);
                    }
                }
            }
            if indentation_guides {
                crate::editor_decoration::paint_guides(
                    ui,
                    &output,
                    indentation_guide_character,
                    indent_spaces,
                    guide_levels,
                    document_kind,
                );
            }
            if current_char.is_some_and(|cursor| folding.reveal(cursor)) {
                folds_changed = true;
                ui.ctx().request_repaint();
            }

            if let Some(selection) = pending_selection {
                let range = selection.range();
                let len = document.source().chars().count();
                let range = range.start.min(len)..range.end.min(len);
                let cursor_range =
                    CCursorRange::two(CCursor::new(range.start), CCursor::new(range.end));
                output.state.cursor.set_char_range(Some(cursor_range));
                current_char = Some(range.end);
                output.state.clone().store(ui.ctx(), output.response.id);
                if selection.takes_focus() {
                    #[cfg(any(target_os = "macos", target_os = "windows"))]
                    if let Some(webview) = self.webview.as_ref()
                        && let Err(error) = webview.focus_parent()
                    {
                        self.notice = Some(Notice {
                            message: format!("Could not focus the source editor: {error}"),
                            kind: NoticeKind::Error,
                        });
                    }
                    // A Tinymist source jump originates in the native preview
                    // child. Move native keyboard ownership back to the root
                    // before focusing TextEdit, otherwise macOS continues to
                    // deliver Option+Arrow word navigation to the WebView.
                    crate::window_host::focus(
                        ui.ctx(),
                        ui.ctx().viewport_id(),
                        crate::window_host::FocusCause::UserAction,
                    );
                    output.response.request_focus();
                }
                let cursor_rect = row_index
                    .cursor
                    .rect(&output.galley, CCursor::new(range.start))
                    .translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(cursor_rect, Some(Align::Center));
            }

            if let Some(reveal) = vim_reveal {
                let rect = row_index
                    .cursor
                    .rect(&output.galley, CCursor::new(reveal.at))
                    .translate(output.galley_pos.to_vec2());
                if reveal.align.is_some() || !visible_viewport.contains_rect(rect) {
                    ui.scroll_to_rect(rect, reveal.align);
                }
            }
            if let Some(at) = overleaf_reveal {
                let rect = row_index
                    .cursor
                    .rect(&output.galley, CCursor::new(at))
                    .translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
            editor_has_focus = output.response.has_focus();
            if let Some(range) = output.state.cursor.char_range()
                && range.primary.index == range.secondary.index
            {
                let cursor = range.primary.index.0;
                completion_cursor = Some(cursor);
                completion_anchor = Some(
                    row_index
                        .cursor
                        .rect(&output.galley, CCursor::new(cursor))
                        .translate(output.galley_pos.to_vec2()),
                );
            }
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            if let Some(anchor) = completion_anchor {
                // Collapsed caret position for native input journeys: clicking
                // here addresses the character the caret sits beside.
                let mut target = output.response.clone();
                target.interact_rect = Rect::from_center_size(anchor.center(), Vec2::splat(1.0));
                crate::desktop_test::observe("editor.caret", &target);
            }

            paint_editor_line_backgrounds(
                ui,
                &output,
                visible_viewport,
                current_char.map(|at| self.editor_data.line_index_at_char(at)),
                &line_rows,
                current_line_slot,
            );
            let mut source_marks = Vec::new();
            if document_kind.is_typst_or_tex()
                && editor_has_focus
                && let Some(range) = output.state.cursor.char_range()
                && range.is_empty()
                && let Some(pair) = self.editor_data.matching_delimiters(range.primary.index.0)
            {
                let accent = theme::palette(ui.ctx()).accent;
                let fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 48);
                for endpoint in pair {
                    for rect in delimiter_rects(&output.galley, &row_index.cursor, endpoint) {
                        let rect = rect.translate(output.galley_pos.to_vec2());
                        source_marks.push(egui::Shape::rect_filled(rect, 2, fill));
                    }
                }
            }
            let selected = output.state.cursor.char_range().map(|range| {
                let sorted = range.as_sorted_char_range();
                sorted.start.0..sorted.end.0
            });
            let source = document.source().as_str();
            let selection = selected.and_then(|range| {
                if range.is_empty() || range.len() > 256 {
                    return None;
                }
                let query = &source[self.editor_data.char_range_to_byte(range.clone())];
                (!query.trim().is_empty()).then_some((range, query))
            });
            let has_errors = self.editor_data.has_unmatched_delimiters();
            if has_errors || selection.is_some() {
                let clip = visible_viewport.intersect(output.response.rect);
                let offset = output.galley_pos.to_vec2();
                let clip = clip.translate(-offset);
                let accent = theme::palette(ui.ctx()).accent;
                let error = ui.visuals().error_fg_color;
                for row in visible_row_indices(
                    &output.galley.rows,
                    |row| row.rect(),
                    clip.top(),
                    clip.bottom(),
                ) {
                    let shaped = &output.galley.rows[row];
                    let start = row_index.cursor.row_start(row);
                    let first = shaped
                        .glyphs
                        .partition_point(|glyph| shaped.pos.x + glyph.pos.x < clip.left())
                        .saturating_sub(1);
                    let end = shaped
                        .glyphs
                        .partition_point(|glyph| shaped.pos.x + glyph.pos.x <= clip.right());
                    let visible = start + first..start + end;
                    if visible.is_empty() {
                        continue;
                    }
                    if let Some((selected, query)) = &selection {
                        let matches = selection_occurrences(
                            source,
                            &self.editor_data,
                            visible.clone(),
                            selected,
                            query,
                        );
                        for range in matches {
                            for rect in delimiter_rects(&output.galley, &row_index.cursor, range) {
                                source_marks.push(egui::Shape::rect_filled(
                                    rect.translate(offset),
                                    2,
                                    accent.gamma_multiply(0.20),
                                ));
                            }
                        }
                    }
                    if has_errors {
                        for range in self.editor_data.unmatched_delimiters(visible) {
                            if !self
                                .diagnostic_regions
                                .suppresses_char(diagnostic_tab, range.start)
                            {
                                for rect in
                                    delimiter_rects(&output.galley, &row_index.cursor, range)
                                {
                                    let rect = rect.translate(offset);
                                    source_marks.push(egui::Shape::rect_filled(
                                        rect,
                                        2,
                                        error.gamma_multiply(0.24),
                                    ));
                                    source_marks.push(egui::Shape::line_segment(
                                        [rect.left_bottom(), rect.right_bottom()],
                                        Stroke::new(1.5, error),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            if !source_marks.is_empty() {
                ui.painter()
                    .with_clip_rect(output.response.rect.intersect(ui.clip_rect()))
                    .set(delimiter_fill_slot, egui::Shape::Vec(source_marks));
            }
            // A keystroke may have changed offsets after the presence snapshot
            // was prepared. Wait for the next source-validated snapshot.
            if !changed {
                overleaf_presence::paint(ui, &output, visible_viewport, &overleaf_cursors);
            }
            if let Some(hints) = frame_hints {
                clicked_label_count = hints.paint(
                    ui,
                    &output,
                    &row_index.cursor,
                    visible_viewport,
                    document.key(),
                );
            }
            for &index in self.writing.markers(document.key()) {
                if self
                    .diagnostic_regions
                    .suppresses_char(diagnostic_tab, index)
                {
                    continue;
                }
                let rect = editor_char_range_rect(&output, &(index..index + 1));
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_stroke(
                        rect.expand(1.0),
                        1.0,
                        Stroke::new(1.0, ui.visuals().warn_fg_color),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            if let Some(tooltip) = paint_line_diagnostics(
                ui,
                &output,
                visible_viewport,
                &line_diagnostics,
                &line_rows,
                background_slots,
                diagnostic_source,
            ) && !native_tooltip_handoff_blocks(ui.ctx(), tooltip.origin)
            {
                // Keep the last diagnostic payload while the pointer is
                // crossing the root-local bridge or sitting in the
                // native child. The root is deliberately no longer
                // hovering the diagnostic row in that frame, but the
                // popup still needs the payload in order to repaint and
                // accept scroll input.
                self.diagnostic_tooltip = Some(tooltip);
            }
            if line_numbers {
                paint_line_numbers(ui, &output, &line_rows, theme::editor_font());
                let gutter_clicked =
                    paint_fold_controls(ui, &output, &row_index.cursor, folding, git_gutter);
                let marker_clicked = paint_fold_markers(
                    ui,
                    &output,
                    &row_index.cursor,
                    folding,
                    &fold_marker,
                    fold_marker_width,
                );
                if let Some(region) = gutter_clicked.or(marker_clicked) {
                    output.response.request_focus();
                    folding.toggle(region.line);
                    // Gutter clicks must not inherit TextEdit's hit-testing
                    // cursor. Only move an endpoint if it would become hidden.
                    let cursor = region.visible_cursor(
                        ui.ctx()
                            .data(|d| d.get_temp(fold_press_id))
                            .unwrap_or(snapshot_before_edit.cursor),
                        folding.is_collapsed(region.line),
                        document.source().chars().count(),
                    );
                    output.state.cursor.set_char_range(Some(cursor));
                    output.state.clone().store(ui.ctx(), output.response.id);
                    self.editor_attention = Some(EditorAttention::arm(cursor.primary.index.0));
                    folds_changed = true;
                    // A discarded pass would replay this click and toggle
                    // back. Apply the new geometry on the next input frame.
                    ui.ctx().request_repaint();
                }
            }
            if git_gutter {
                let row_rect = |line| {
                    let rows: &Range<usize> = line_rows.get(line)?;
                    let first = output.galley.rows.get(rows.start)?.rect();
                    let last = output.galley.rows.get(rows.end.checked_sub(1)?)?.rect();
                    Some(first.union(last).translate(output.galley_pos.to_vec2()))
                };
                let content_top = ui.max_rect().top();
                git_overview_markers = crate::git::editor::overview::markers(
                    &self.git_editor.hunks,
                    line_rows.len(),
                    |line| {
                        row_rect(line).map(|rect| {
                            egui::Rangef::new(rect.top() - content_top, rect.bottom() - content_top)
                        })
                    },
                );
                let marker_action = crate::git::editor::view::show_markers(
                    ui,
                    &self.git_editor.hunks,
                    line_rows.len(),
                    row_rect,
                    output.response.rect.left(),
                );
                // The markers may be stale in the frame that accepted an
                // edit, so keep painting them for continuity but do not open
                // a chunk from that frame's old line mapping.
                if !changed {
                    git_chunk_clicked = marker_action;
                }
            }

            let requested_caret = match tooltip_request {
                Some(TooltipRequest::Caret { key, cursor }) if key == document.key() => {
                    Some(cursor)
                }
                _ => None,
            };
            if let Some(cursor) = requested_caret {
                self.diagnostic_tooltip = None;
                let line = scalar_position_at(document.source(), ScalarOffset::new(cursor))
                    .0
                    .get() as usize
                    + 1;
                if let Some(diagnostic) = line_diagnostics
                    .iter()
                    .find(|diagnostic| diagnostic.line == line)
                {
                    let rect = row_index
                        .cursor
                        .rect(&output.galley, CCursor::new(cursor))
                        .translate(output.galley_pos.to_vec2());
                    self.diagnostic_tooltip = Some(DiagnosticTooltipOverlay {
                        source: diagnostic_source,
                        line: diagnostic.line,
                        origin: rect,
                        anchor: rect.left_bottom(),
                        detail: diagnostic.detail.clone(),
                        severity: diagnostic.severity,
                    });
                }
            }
            let hover_position = requested_caret
                .map(|cursor| {
                    let rect = row_index
                        .cursor
                        .rect(&output.galley, CCursor::new(cursor))
                        .translate(output.galley_pos.to_vec2());
                    (cursor, rect.center())
                })
                .or_else(|| {
                    output
                        .response
                        .hovered()
                        .then(|| ui.ctx().pointer_hover_pos())
                        .flatten()
                        .map(|pointer| {
                            (
                                output
                                    .galley
                                    .cursor_from_pos(pointer - output.galley_pos)
                                    .index
                                    .0,
                                pointer,
                            )
                        })
                });
            if document_kind.is_typst_or_tex()
                && let Some((char_index, pointer)) = hover_position
            {
                let asset_target = asset_source_path.as_deref().and_then(|source_path| {
                    let workspace_root = asset_workspace_root.as_deref()?;
                    self.editor_data.literal_asset_target_at(
                        char_index,
                        source_path,
                        workspace_root,
                    )
                });
                if let Some(target) = asset_target
                    && target.literal_range.contains(&char_index)
                {
                    let literal_rect = editor_char_range_rect(&output, &target.literal_range);
                    let origin = literal_rect.expand(theme::SPACE.tight);
                    if origin.contains(pointer) && !native_tooltip_handoff_blocks(ui.ctx(), origin)
                    {
                        let response = ui.interact(
                            origin,
                            output.response.id.with((
                                "asset-hover",
                                target.literal_range.start,
                                target.literal_range.end,
                            )),
                            Sense::hover(),
                        );
                        let kind = match target.asset_kind {
                            PreviewAssetKind::Image => DocumentKind::Image,
                            PreviewAssetKind::Pdf => DocumentKind::Pdf,
                        };
                        if requested_caret.is_some() {
                            let id = asset_hover_candidate_id(ui.ctx());
                            ui.ctx().data_mut(|data| {
                                data.insert_temp(
                                    id,
                                    AssetHoverCandidate {
                                        origin,
                                        anchor: origin.left_bottom(),
                                        placement: TooltipPlacement::Below,
                                        path: target.resolved_path,
                                        kind,
                                        opacity: 1.0,
                                    },
                                )
                            });
                        } else {
                            offer_asset_hover(
                                &response,
                                origin,
                                target.resolved_path,
                                kind,
                                TooltipPlacement::Below,
                            );
                        }
                        hovered_asset_literal = true;
                    }
                } else {
                    let reference = (document_kind == DocumentKind::Tex)
                        .then(|| self.editor_data.tex_reference_at(char_index))
                        .flatten();
                    let range = reference
                        .as_ref()
                        .map(|reference| reference.range.clone())
                        .or_else(|| {
                            if document_kind == DocumentKind::Tex {
                                tex_hover_range(document.source(), char_index)
                            } else {
                                self.editor_data.hover_token_range(char_index)
                            }
                        });
                    if let Some(range) = range {
                        let mut start = row_index
                            .cursor
                            .rect(&output.galley, CCursor::new(range.start))
                            .translate(output.galley_pos.to_vec2());
                        let mut end = row_index
                            .cursor
                            .rect(&output.galley, CCursor::new(range.end))
                            .translate(output.galley_pos.to_vec2());
                        if reference.is_some() && start.top() != end.top() {
                            let location = |character| {
                                row_index
                                    .cursor
                                    .rect(&output.galley, CCursor::new(character))
                                    .translate(output.galley_pos.to_vec2())
                            };
                            start = location(char_index);
                            end = location((char_index + 1).min(range.end));
                        }
                        let token_rect = Rect::from_min_max(
                            start.left_top(),
                            Pos2::new(end.left().max(start.left() + 1.0), start.bottom()),
                        );
                        if requested_caret.is_some()
                            || token_rect.expand(theme::SPACE.tight).contains(pointer)
                        {
                            if let Some(reference) = reference {
                                let include_number = frame_hints.is_none_or(|hints| {
                                    !hints.number_visible_at(
                                        reference.range.end,
                                        &output,
                                        &row_index.cursor,
                                        visible_viewport,
                                    )
                                });
                                hovered_tex_reference =
                                    Some((reference, include_number, token_rect));
                            }
                            hovered_semantic_token = Some((range, token_rect));
                        }
                    }
                }
            }

            if document_kind.is_typst_or_tex()
                && output.response.hovered()
                && ui.input(|input| input.modifiers.command)
                && let Some(pointer) = ui.ctx().pointer_hover_pos()
            {
                let char_index = output
                    .galley
                    .cursor_from_pos(pointer - output.galley_pos)
                    .index
                    .0;
                if editor_web_link_at(&mut self.editor_data, char_index).is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }

            if let Some((anchor, char_index)) = secondary_click_location(
                ui,
                &mut output,
                pre_frame_selection,
                &mut self.secondary_press_guard,
            ) {
                popup_request = Some(
                    editor_context_popup(
                        &mut self.editor_data,
                        document.source(),
                        document_kind,
                        anchor,
                        char_index,
                        document.key(),
                    )
                    .with_liquid_selection(
                        document.snapshot(),
                        document_kind,
                        output.state.cursor.char_range(),
                    ),
                );
            }

            let clicked_link = if document_kind.is_typst_or_tex() {
                output.response.interact_pointer_pos().and_then(|pointer| {
                    let char_index = output
                        .galley
                        .cursor_from_pos(pointer - output.galley_pos)
                        .index
                        .0;
                    editor_web_link_click_target(
                        &mut self.editor_data,
                        char_index,
                        output.response.clicked(),
                        ui.input(|input| input.modifiers.command),
                    )
                })
            } else {
                None
            };
            clicked_web_link = clicked_link.clone();

            let jump_gesture = source_preview_jump_gesture(
                source_preview_trigger,
                output.response.clicked(),
                output.response.double_clicked(),
                ui.input(|input| input.modifiers.command),
                clicked_link.is_some(),
            );
            if preview_jump_enabled
                && jump_gesture
                && let Some(pointer) = output.response.interact_pointer_pos()
            {
                preview_jump_char = Some(
                    output
                        .galley
                        .cursor_from_pos(pointer - output.galley_pos)
                        .index
                        .0,
                );
            }

            let visuals = *ui.style().interact(&output.response);
            let border = theme::panel_interaction_stroke(
                ui.visuals(),
                ui.ctx()
                    .pointer_hover_pos()
                    .is_some_and(|point| visible_viewport.contains(point)),
                output.response.has_focus(),
            )
            .unwrap_or(visuals.bg_stroke);
            let sticky_context = sticky_context_enabled.then(|| StickyContextEditorSnapshot {
                galley: Arc::clone(&output.galley),
                galley_pos: output.galley_pos,
                line_rows,
                scroll_lines: row_index.sticky,
            });
            let viewport_snapshot = editor_scroll::Snapshot {
                document: document.key(),
                available_size,
                viewport: ui.clip_rect(),
                galley: Arc::clone(&output.galley),
                galley_pos: output.galley_pos,
            };
            if !changed
                && !folds_changed
                && let Some(anchor) = &resize_anchor
            {
                let delta = anchor.scroll_delta(&output.galley, output.galley_pos, ui.clip_rect());
                ui.scroll_with_delta_animation(
                    egui::vec2(0.0, delta),
                    egui::style::ScrollAnimation::none(),
                );
                if delta.abs() > 0.5 {
                    ui.ctx()
                        .request_discard("realign source before presenting resized text");
                }
            }
            let effect_paint = effect_paint.map(|marker| marker.finish(ui));
            reveal::paint_editor(
                ui,
                visible_viewport,
                &output.galley,
                output.galley_pos,
                &mut self.editor_attention,
                self.settings.source_reveal_animation,
            );
            editor_particles::paint(
                ui,
                editor_particles::Surface {
                    edit: &output,
                    cursor_index: &row_index.cursor,
                    document: document.key(),
                    viewport: visible_viewport,
                    view: editor_particles::View::Source,
                    paint_range: effect_paint,
                    shake_viewport: visible_viewport,
                },
                particle_settings,
                typing_intent,
                changed,
            );
            // Fold/gutter interactions may preserve or retarget TextEdit's
            // hit-tested caret. Publish the final cursor, never that transient one.
            if output.response.has_focus() {
                overleaf_cursor = output.state.cursor.char_range();
            }
            (
                output.response.rect,
                visuals.corner_radius,
                border,
                sticky_context,
                viewport_snapshot,
                viewport.min.to_vec2(),
            )
        };
        let scroll_output = scroll_area.show_viewport(ui, |ui, viewport| {
            if !line_wrap {
                return show_source(ui, viewport);
            }
            // A vertical-only ScrollArea grows to fit overwide content, and a
            // resizable Panel then remembers that width. Report only the
            // viewport's width while retaining the full height for scrolling.
            let bounds = ui.available_rect_before_wrap();
            let right = bounds.right().min(bounds.left() + viewport.width());
            let bounds = bounds.with_max_x(right);
            let mut source = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
            source.set_clip_rect(ui.clip_rect().intersect(Rect::from_x_y_ranges(
                bounds.x_range(),
                ui.clip_rect().y_range(),
            )));
            let result = show_source(&mut source, viewport);
            ui.advance_cursor_after_rect(Rect::from_x_y_ranges(
                bounds.x_range(),
                source.min_rect().y_range(),
            ));
            result
        });

        if let Some(cursor) = overleaf_cursor {
            self.publish_overleaf_cursor(
                ui.ctx(),
                cursor.secondary.index.0,
                cursor.primary.index.0,
            );
        }
        if ui.input(|i| i.pointer.any_released()) {
            ui.ctx()
                .data_mut(|d| d.remove::<CCursorRange>(fold_press_id));
        }
        let (
            editor_rect,
            corner_radius,
            border,
            sticky_context,
            mut viewport_snapshot,
            painted_offset,
        ) = scroll_output.inner;
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe_scroll(
            "editor",
            ui.ctx(),
            scroll_output.inner_rect,
            scroll_output.content_size.y,
            scroll_output.state.offset.y,
            false,
        );
        // ScrollArea commits input/programmatic scrolling after its content
        // closure. Store geometry at that offset so consecutive resize frames
        // cannot accumulate drift from the previous frame's painted position.
        viewport_snapshot.galley_pos -= scroll_output.state.offset - painted_offset;
        viewport_snapshot.viewport = scroll_output.inner_rect;
        ui.ctx().data_mut(|data| {
            if compact_viewport.is_some() {
                data.remove::<editor_scroll::CompactSnapshot>(viewport_snapshot_id);
            }
            data.insert_temp(viewport_snapshot_id, viewport_snapshot);
        });
        // Covers scrollbar drags and keyboard/programmatic scrolling too,
        // which need not deliver a wheel event to the parent viewport.
        if source_scroll_changed(ui.ctx(), scroll_output.state.offset) || folds_changed {
            self.dismiss_hover_on_scroll(ui.ctx());
            hovered_semantic_token = None;
            hovered_tex_reference = None;
        }
        let surface_rect = editor_surface_rect(editor_rect, scroll_output.inner_rect);
        let surface_rect = if line_wrap {
            Rect::from_x_y_ranges(scroll_output.inner_rect.x_range(), surface_rect.y_range())
        } else {
            surface_rect
        };
        ui.painter().set(
            editor_base_slot,
            egui::Shape::rect_filled(
                surface_rect,
                corner_radius,
                crate::window_background::surface(ui, ui.visuals().text_edit_bg_color()),
            ),
        );
        ui.painter()
            .rect_stroke(surface_rect, corner_radius, border, StrokeKind::Inside);

        if hovered_asset_literal {
            self.diagnostic_tooltip = None;
            self.clear_editor_hover();
        } else if self.diagnostic_tooltip.is_none() {
            let shown_reference =
                hovered_tex_reference.is_some_and(|(reference, include_number, rect)| {
                    self.update_tex_reference_hover(ui, &reference, include_number, rect)
                });
            if !shown_reference {
                self.update_editor_hover(ui, hovered_semantic_token);
            }
        } else {
            self.clear_editor_hover();
        }

        let filler_top = editor_rect.bottom().clamp(
            scroll_output.inner_rect.top(),
            scroll_output.inner_rect.bottom(),
        );
        if filler_top < scroll_output.inner_rect.bottom() {
            let filler_rect = Rect::from_min_max(
                Pos2::new(scroll_output.inner_rect.left(), filler_top),
                scroll_output.inner_rect.right_bottom(),
            );
            let filler = ui.interact(
                filler_rect,
                source_editor_id(ui.ctx()).with("viewport-filler"),
                Sense::click(),
            );
            if filler.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
            if filler.clicked() {
                let editor_id = source_editor_id(ui.ctx());
                let mut state =
                    egui::text_edit::TextEditState::load(ui.ctx(), editor_id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(
                        self.document().source().chars().count(),
                    ))));
                state.store(ui.ctx(), editor_id);
                ui.ctx()
                    .memory_mut(|memory| memory.request_focus(editor_id));
            }
        }

        editor_read_only::paint(
            ui,
            source_editor_id(ui.ctx()),
            self.document().key(),
            read_only,
            scroll_output.inner_rect.intersect(ui.clip_rect()),
        );
        if let Some(popup) = popup_request {
            self.open_app_popup(popup);
        }
        if let Some(key) = clicked_label_count {
            self.explorer.reveal_label_references(&key);
            self.report_action(NoticeKind::Info, format!("Showing references to {key}"));
            ui.ctx().request_repaint();
        }

        if let Some(crate::git::editor::view::Action::OpenChunk(index)) = git_chunk_clicked
            && let Some(path) = self.document().path().clone()
        {
            self.git_editor.open_chunk(index, &path);
            if let Some(chunk) = self.git_editor.chunk.clone() {
                let anchor = ui
                    .ctx()
                    .pointer_latest_pos()
                    .unwrap_or_else(|| ui.max_rect().left_top());
                self.open_app_popup(AppPopup::GitChunk { anchor, chunk });
            }
            ui.ctx().request_repaint();
        }

        let previous_completion = if changed {
            self.editor_completion.take()
        } else {
            None
        };
        if changed {
            self.find_bar.search.clear();
            self.mark_edited();
            self.sync_tex(ui.ctx());
            self.refresh_diagnostic_tooltip(ui.ctx());
            if editor_has_focus
                && ui.input(|input| {
                    input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Paste(text) if !text.is_empty()))
                })
            {
                self.report_action(NoticeKind::Success, "Pasted text");
            }
        }
        if document_kind.is_typst_or_tex()
            && let Some(cursor) = table_cursor
        {
            self.editor_data
                .prepare_table_at_cursor(cursor, document_kind);
        }
        if let (Some(cursor), Some(anchor)) = (completion_cursor, completion_anchor) {
            let key = self.document().key();
            self.last_editor_caret = Some(EditorCaretState {
                key,
                char_index: cursor,
                rect: anchor,
            });
            if changed
                && completion_edit_triggered
                && let Some(mut previous) = previous_completion
                && (previous.provenance.is_local() || self.document().config().is_none())
                && let Some(items) = crate::completion::rebase(
                    &previous.all_items,
                    &previous.source,
                    previous.cursor,
                    self.document().source(),
                    cursor,
                )
            {
                previous.all_items = items;
                previous.items = crate::completion::filtered_for_source(
                    &previous.all_items,
                    self.document().source(),
                    cursor,
                );
                previous.source = self.document().source().clone();
                previous.cursor = cursor;
                previous.source_cursor = cursor;
                previous.version = revision_as_i32(self.document().revision());
                previous.key = self.document().key();
                previous.selected = 0;
                self.editor_completion = Some(previous);
            }
            let completion_still_current = self.editor_completion.as_ref().is_none_or(|state| {
                state.cursor == cursor
                    && state.version == revision_as_i32(self.document().revision())
                    && state.key == self.document().key()
                    && state
                        .provenance
                        .is_current(self.editor_lsp_identity().0, self.editor_lsp_identity().1)
            });
            if completion_still_current {
                if let Some(state) = &mut self.editor_completion {
                    state.anchor = anchor;
                }
            } else {
                self.editor_completion = None;
            }
            if changed && completion_edit_triggered && editor_has_focus {
                self.request_editor_completion(cursor, anchor, false);
            }
        } else if editor_has_focus {
            self.last_editor_caret = None;
            self.editor_completion = None;
        }
        self.finish_hunk_navigation(ui.ctx(), scroll_output.inner_rect);
        self.show_editor_completion_popup(ui.ctx(), scroll_output.inner_rect);
        if let Some(char_index) = preview_jump_char {
            self.jump_source_to_preview(char_index);
        }
        if let Some(target) = clicked_web_link {
            self.follow_preview_link(&target);
        }

        let sticky_context_rows = sticky_context.as_ref().and_then(|sticky_context| {
            let geometry = sticky_context_overlay_geometry(scroll_output.inner_rect, None)?;
            let query = self.editor_data.sticky_context_query();
            sticky_context_rows_for_snapshot(
                &query,
                sticky_context,
                geometry.anchor.y,
                geometry.max_height,
            )
        });
        if let (Some(sticky_context), Some(rows)) = (sticky_context, sticky_context_rows)
            && let Some(target) = show_sticky_context_overlay(
                ui.ctx(),
                scroll_output.inner_rect,
                None,
                &rows,
                &sticky_context,
                line_numbers,
                border,
            )
        {
            self.pending_editor_selection = Some(EditorSelection::Focus(target..target));
            self.editor_completion = None;
            let editor_id = source_editor_id(ui.ctx());
            ui.ctx()
                .memory_mut(|memory| memory.request_focus(editor_id));
            ui.ctx().request_repaint();
        }

        if git_gutter {
            crate::git::editor::overview::paint(
                ui,
                scroll_output.inner_rect,
                crate::git::editor::overview::Geometry {
                    content_height: scroll_output.content_size.y,
                    offset: scroll_output.state.offset.y,
                    content_origin: 0.0,
                    leading_occlusion: if sticky_context_enabled {
                        sticky_context_overlay_geometry(scroll_output.inner_rect, None)
                            .map_or(0.0, |geometry| {
                                geometry.max_height + STICKY_CONTEXT_BOTTOM_COVER
                            })
                    } else {
                        0.0
                    },
                },
                &git_overview_markers,
            );
        }
        self.show_find_overlay(ui, scroll_output.inner_rect);
    }

    pub(super) fn show_find_overlay(&mut self, ui: &mut egui::Ui, editor: Rect) {
        let context = ui.ctx().clone();
        let owner_id = context.viewport_id();
        if !self.find_bar.visible {
            ChildViewHost::close(&context, find_bar::VIEWPORT_SALT);
            return;
        }
        let owner_focused = context.input(|input| input.viewport().focused) != Some(false)
            || self.palette_holds_find(&context);
        let present =
            self.snapshot_scene.is_some() || self.find_bar.present(owner_focused, Instant::now());
        if self.find_bar.is_blurring() && present {
            context.request_repaint_after(Duration::from_millis(150));
        }
        let owner = context.content_rect();
        let bounds = find_bar::overlay_bounds(
            owner,
            editor,
            self.find_bar
                .native_height
                .unwrap_or(if self.find_bar.replace_visible {
                    68.0
                } else {
                    40.0
                }),
        );
        // Embedded integrations have no native child views to cover. Preserve
        // an ordinary foreground Area for their accessibility and input routing.
        if context.embed_viewports() {
            if !present {
                return;
            }
            egui::Area::new(viewport_scoped_id(&context, find_bar::VIEWPORT_SALT))
                .order(egui::Order::Foreground)
                .fixed_pos(bounds.min)
                .constrain_to(owner)
                .show(&context, |ui| {
                    theme::popup_card_frame(ui.style()).show(ui, |ui| {
                        ui.set_max_width(bounds.width());
                        self.show_find_bar(ui);
                    });
                });
            return;
        }
        let Some(window) = context.input(|input| input.viewport().inner_rect) else {
            return;
        };
        let appearance = context.theme();
        let style = context.style_of(appearance);
        let frame = theme::popup_card_frame(&style)
            .outer_margin(egui::Margin::same(2))
            .inner_margin(egui::Margin::same(6));
        let focus = self.find_bar.focus_requested();
        let child = scoped_child_viewport_id(&context, find_bar::VIEWPORT_SALT);
        let spec = ChildViewSpec::modeless_popup(
            find_bar::VIEWPORT_SALT,
            "tiptoptyp Find/Replace",
            bounds.translate(window.min.to_vec2()),
            focus,
            "find-replace",
        )
        .with_visible(present)
        .with_dormant_hosting(true);
        if focus {
            crate::window_host::focus(&context, child, crate::window_host::FocusCause::UserAction);
        }
        let mut actions = find_bar::FindBarActions::default();
        let source = self.tabs.current_record().document.source();
        let key = self.document().key();
        let editable = !self.source_edit_blocked();
        let shortcuts = self.settings.effective_shortcuts();
        let allow_requested_paste = self
            .pending_widget_paste
            .is_some_and(|pending| pending.admits(child, context.cumulative_frame_nr()));
        let mut paste_requested = false;
        let mut requested_paste_admitted = false;
        ChildViewHost::show(
            &context,
            &self.captures,
            spec,
            appearance,
            &style,
            |ui, input| {
                let child_focused = present && input.focused == Some(true);
                if self.find_bar.child_focused != child_focused {
                    self.find_bar.child_focused = child_focused;
                    context.request_repaint_of(owner_id);
                }
                if !present {
                    return;
                }
                let shortcut = ui.ctx().input_mut(|input| {
                    find_bar::recover_shortcut_events(input, &shortcuts);
                    consume_shortcut_action(input, &shortcuts, |action| {
                        matches!(
                            action,
                            ShortcutAction::Find
                                | ShortcutAction::FindReplace
                                | ShortcutAction::FindNext
                                | ShortcutAction::FindPrevious
                                | ShortcutAction::ReplaceOne
                                | ShortcutAction::ReplaceAll
                                | ShortcutAction::ToggleFindCase
                                | ShortcutAction::ToggleFindRegex
                                | ShortcutAction::CloseTab
                                | ShortcutAction::CloseWindow
                        )
                    })
                });
                let close_shortcut = match shortcut {
                    Some(ShortcutAction::ToggleFindCase | ShortcutAction::ToggleFindRegex) => {
                        if shortcut == Some(ShortcutAction::ToggleFindCase) {
                            self.find_bar.case_sensitive = !self.find_bar.case_sensitive;
                        } else {
                            self.find_bar.regex = !self.find_bar.regex;
                        }
                        self.find_bar.search.clear();
                        false
                    }
                    Some(ShortcutAction::FindNext | ShortcutAction::FindPrevious) => {
                        actions.next = shortcut == Some(ShortcutAction::FindNext);
                        actions.previous = shortcut == Some(ShortcutAction::FindPrevious);
                        false
                    }
                    Some(ShortcutAction::ReplaceOne | ShortcutAction::ReplaceAll) => {
                        if self.find_bar.replace_visible {
                            actions.replace_one = shortcut == Some(ShortcutAction::ReplaceOne);
                            actions.replace_all = shortcut == Some(ShortcutAction::ReplaceAll);
                        } else {
                            self.find_bar.replace_visible = true;
                            self.find_bar.native_height = None;
                        }
                        false
                    }
                    Some(ShortcutAction::FindReplace) if !self.find_bar.replace_visible => {
                        self.find_bar.replace_visible = true;
                        self.find_bar.native_height = None;
                        false
                    }
                    Some(_) => true,
                    None => false,
                };
                if input.cancel_pressed || input.close_requested || close_shortcut {
                    self.find_bar.close();
                    actions.closed = true;
                    return;
                }
                let physical =
                    prepare_child_widget_edit_events(ui.ctx(), &shortcuts, allow_requested_paste);
                paste_requested |= physical.paste_requested;
                requested_paste_admitted |= physical.requested_paste_admitted;
                let _queued = crate::child_view::begin_queued_edit_events(
                    ui.ctx(),
                    &mut self.find_bar.edit_events,
                );
                let response = frame.show(ui, |ui| {
                    ui.set_width((bounds.width() - frame.total_margin().sum().x).max(1.0));
                    ui.set_max_height(owner.height());
                    actions.merge(find_bar::show(
                        ui,
                        &mut self.find_bar,
                        source,
                        key,
                        editable,
                    ));
                });
                let height = response
                    .response
                    .rect
                    .height()
                    .ceil()
                    .min(owner.height() - 2.0 * theme::SPACE.content)
                    .max(1.0);
                if self.find_bar.native_height != Some(height) {
                    self.find_bar.native_height = Some(height);
                    context.request_repaint_of(owner_id);
                }
            },
        );
        if requested_paste_admitted {
            self.pending_widget_paste = None;
        }
        if paste_requested && !actions.closed {
            self.request_widget_paste(&context, child);
        }
        // Document edits and cursor history belong to the owner, not the child.
        self.apply_find_actions(
            &context,
            actions.previous,
            actions.next,
            actions.replace_one,
            actions.replace_all,
        );
        if actions.closed {
            ChildViewHost::close(&context, find_bar::VIEWPORT_SALT);
            crate::window_host::focus(
                &context,
                context.viewport_id(),
                crate::window_host::FocusCause::UserAction,
            );
            let editor_id = source_editor_id(&context);
            context.memory_mut(|memory| memory.request_focus(editor_id));
        }
    }

    pub(super) fn show_editor_completion_popup(&mut self, context: &egui::Context, viewport: Rect) {
        use super::completion_popup::{self, CompletionAction, CompletionPopupInput};
        let Some(completion) = self.editor_completion.as_ref() else {
            return;
        };
        if completion.items.is_empty() || !viewport.is_positive() {
            return;
        }
        let selected = completion.selected.min(completion.items.len() - 1);
        let output = completion_popup::show(
            context,
            viewport,
            CompletionPopupInput {
                items: &completion.items,
                source: &completion.source,
                source_cursor: completion.source_cursor,
                selected,
                anchor: completion.anchor,
                fonts: &self.font_catalog,
            },
        );
        if output.font_names_pending && self.snapshot_scene == Some(UiSnapshotScene::FontCompletion)
        {
            self.captures.defer_target("main");
        }
        match output.action {
            Some(CompletionAction::Accept(index)) => self.apply_editor_completion(index, context),
            Some(CompletionAction::Dismiss) => self.editor_completion = None,
            None => {}
        }
    }
}

fn search_match_color(context: &egui::Context, selected: bool) -> Color32 {
    let accent = theme::palette(context).accent;
    let alpha = if selected { 96 } else { 48 };
    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha)
}

fn history_input(
    events: &[egui::Event],
    owns_typing: bool,
    cursor: CCursorRange,
    monotonic_seconds: f64,
) -> EditorHistoryInput {
    if !owns_typing {
        return EditorHistoryInput::Boundary;
    }
    let mut typing = false;
    let mut navigated = false;
    let mut composition = None;
    for event in events {
        match event {
            egui::Event::Paste(_) | egui::Event::Cut => return EditorHistoryInput::Boundary,
            egui::Event::Text(text) => typing |= !text.is_empty(),
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                composition = Some(if text.is_empty() {
                    EditorStroke::CompositionEnd
                } else {
                    EditorStroke::CompositionUpdate
                });
            }
            egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { .. }) => {
                composition = Some(EditorStroke::CompositionUpdate);
            }
            egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                composition = Some(EditorStroke::CompositionEnd);
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                use egui::Key;
                match key {
                    Key::ArrowLeft
                    | Key::ArrowRight
                    | Key::ArrowUp
                    | Key::ArrowDown
                    | Key::Home
                    | Key::End
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Escape => navigated = true,
                    Key::Backspace | Key::Delete => typing = true,
                    Key::Enter | Key::Tab if !modifiers.command && !modifiers.ctrl => typing = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let kind = if let Some(kind) = composition {
        kind
    } else if navigated {
        return EditorHistoryInput::Boundary;
    } else if typing {
        EditorStroke::Typing
    } else {
        return EditorHistoryInput::Idle;
    };
    let Ok(at) = Duration::try_from_secs_f64(monotonic_seconds) else {
        return EditorHistoryInput::Boundary;
    };
    EditorHistoryInput::Stroke {
        at,
        before: cursor.is_empty().then_some(cursor.primary.index.0),
        kind,
    }
}

fn source_mutating_event(event: &egui::Event) -> bool {
    match event {
        egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut => true,
        egui::Event::Ime(
            egui::ImeEvent::Preedit { .. }
            | egui::ImeEvent::Commit(_)
            | egui::ImeEvent::DeleteSurrounding { .. },
        ) => true,
        egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            matches!(
                key,
                egui::Key::Backspace | egui::Key::Delete | egui::Key::Enter | egui::Key::Tab
            ) || modifiers.ctrl
                && matches!(
                    key,
                    egui::Key::H | egui::Key::K | egui::Key::U | egui::Key::W
                )
                || (modifiers.command || modifiers.mac_cmd || modifiers.ctrl)
                    && matches!(key, egui::Key::Z | egui::Key::Y)
        }
        _ => false,
    }
}

fn read_only_source_input(context: &egui::Context, editor: egui::Id, read_only: bool) -> bool {
    let transition = editor.with("read-only-input");
    if !read_only {
        context.data_mut(|data| data.remove_temp::<bool>(transition));
        return false;
    }
    let entered = context.data_mut(|data| {
        if data.get_temp::<bool>(transition) == Some(true) {
            false
        } else {
            data.insert_temp(transition, true);
            true
        }
    });
    if entered {
        // Retire an IME composition when editing becomes locked. The purpose
        // field is private to egui; rebuild its transient widget state while
        // preserving the complete selection. Otherwise a late
        // empty commit after unlocking could delete the old preedit selection.
        if context.input(|input| input.focused) {
            context.memory_mut(|memory| {
                if memory.owns_ime_events(editor) {
                    memory.interrupt_ime();
                }
            });
        }
        if let Some(previous) = egui::text_edit::TextEditState::load(context, editor) {
            let mut state = egui::text_edit::TextEditState::default();
            state.cursor = previous.cursor;
            reset_source_widget_undo(&mut state);
            state.store(context, editor);
        }
    }
    if context.memory(|memory| memory.has_focus(editor)) {
        // Consume only this editor's rejected edits. Do not restore an input
        // snapshot: that would resurrect navigation consumed by TextEdit.
        return context.input_mut(|input| {
            let mut rejected = false;
            input.events.retain(|event| {
                if !source_mutating_event(event) {
                    return true;
                }
                // Empty IME updates can cancel composition during a focus
                // handoff. Consume them without reporting an attempted edit.
                rejected |= match event {
                    egui::Event::Ime(
                        egui::ImeEvent::Preedit { text, .. } | egui::ImeEvent::Commit(text),
                    ) => !text.is_empty(),
                    egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
                        before_chars,
                        after_chars,
                    }) => *before_chars > 0 || *after_chars > 0,
                    _ => true,
                };
                false
            });
            rejected
        });
    }
    false
}

/// Selection a right-click preserves: the pre-press range survives only when
/// the press lands inside it, matching native text behavior. A press outside
/// (or with no selection) keeps egui's moved caret instead.
pub(super) fn secondary_press_selection(
    pre_press: Option<CCursorRange>,
    press: Option<usize>,
) -> Option<CCursorRange> {
    let selection = pre_press?;
    let press = press?;
    let sorted = selection.as_sorted_char_range();
    (sorted.start.0 <= press && press <= sorted.end.0).then_some(selection)
}

/// Restore selected text before opening either presentation of the source
/// editor's menu. egui moves the caret on a secondary press, before the release
/// frame opens the menu; both frames must retain an inside-selection press.
pub(super) fn secondary_click_location(
    ui: &egui::Ui,
    output: &mut egui::text_edit::TextEditOutput,
    pre_press: Option<CCursorRange>,
    guard: &mut Option<CCursorRange>,
) -> Option<(Pos2, Option<usize>)> {
    if output.response.changed() {
        *guard = None;
    }
    let pressed = output.response.hovered()
        && ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary));
    let clicked = output.response.secondary_clicked();
    if !pressed && !clicked {
        return None;
    }
    let character = output.response.interact_pointer_pos().map(|pointer| {
        output
            .galley
            .cursor_from_pos(pointer - output.galley_pos)
            .index
            .0
    });
    if pressed {
        *guard = secondary_press_selection(pre_press, character);
        if let Some(selection) = *guard {
            output.state.cursor.set_char_range(Some(selection));
            output.state.clone().store(ui.ctx(), output.response.id);
        }
    }
    if !clicked {
        return None;
    }
    // Taking the guard also retires it after the click, rather than letting a
    // later menu invocation reuse a selection from a different pointer press.
    if let Some(selection) = secondary_press_selection(guard.take(), character) {
        output.state.cursor.set_char_range(Some(selection));
        output.state.clone().store(ui.ctx(), output.response.id);
    }
    let anchor = ui
        .ctx()
        .pointer_latest_pos()
        .unwrap_or_else(|| output.response.rect.center());
    Some((anchor, character))
}

pub(super) fn editor_context_popup(
    data: &mut EditorDerivedData,
    source: &str,
    kind: DocumentKind,
    anchor: Pos2,
    character: Option<usize>,
    key: DocumentKey,
) -> AppPopup {
    data.set_document_kind(kind);
    // Typst-looking text in another language's comments or verbatim regions
    // is still source text, not a Typst font, link, or table declaration.
    let typst_character = character.filter(|_| kind.is_typst());
    let target = typst_character.and_then(|character| data.font_argument_at(character));
    if let Some(target) = target {
        return AppPopup::FontSelector { anchor, target };
    }
    AppPopup::Editor {
        anchor,
        source: character
            .filter(|_| kind.is_typst_or_tex())
            .map(|char_index| preview_jump::SourceLocation { key, char_index }),
        link: character
            .filter(|_| kind.is_typst_or_tex())
            .and_then(|character| editor_web_link_at(data, character)),
        table: character
            .and_then(|character| TableTarget::at(source, character, kind))
            .map(|target| BoundTableTarget {
                key,
                target: Box::new(target),
            }),
        math: character
            .and_then(|character| crate::math_conversion::Target::at(source, character, kind))
            .map(|target| Box::new(target.bind_document(key))),
        liquid_selection: None,
        refactor: None,
    }
}

/// Use glyph advances rather than a cursor rectangle spanning a soft wrap.
/// Raw delimiters may contain multiple backticks and can cross visual rows.
pub(super) fn delimiter_rects(
    galley: &egui::Galley,
    index: &editor_layout::CursorIndex,
    characters: Range<usize>,
) -> Vec<Rect> {
    let mut rectangles: Vec<Rect> = Vec::new();
    for character in characters {
        let mut cursor = CCursor::new(character);
        cursor.prefer_next_row = true;
        let position = index.layout(galley, cursor);
        let Some(row) = galley.rows.get(position.row) else {
            continue;
        };
        if row.size.y == 0.0 || position.column.0 >= row.glyphs.len() {
            continue;
        }
        let start = row.pos.x + row.x_offset(position.column);
        let end = row.pos.x + row.x_offset(egui::text::CharIndex(position.column.0 + 1));
        let rect = Rect::from_min_max(
            Pos2::new(start, row.min_y()),
            Pos2::new(end.max(start + 1.0), row.max_y()),
        );
        if let Some(previous) = rectangles.last_mut()
            && previous.top() == rect.top()
        {
            *previous = previous.union(rect);
        } else {
            rectangles.push(rect);
        }
    }
    rectangles
}

fn selection_occurrences(
    source: &str,
    data: &crate::editor_data::EditorDerivedData,
    visible: Range<usize>,
    selected: &Range<usize>,
    query: &str,
) -> Vec<Range<usize>> {
    let overlap = selected.len() - 1;
    let scan =
        data.char_range_to_byte(visible.start.saturating_sub(overlap)..visible.end + overlap);
    source[scan.clone()]
        .match_indices(query)
        .filter_map(|(offset, _)| {
            let start = data.byte_to_char(scan.start + offset);
            let end = start + selected.len();
            let clipped = start.max(visible.start)..end.min(visible.end);
            (!clipped.is_empty() && start != selected.start).then_some(clipped)
        })
        .collect()
}

pub(super) fn apply_search_highlights(
    job: &mut LayoutJob,
    matches: &[Range<usize>],
    selected: Option<&Range<usize>>,
    match_color: Color32,
    selected_color: Color32,
) {
    if matches.is_empty() || job.sections.is_empty() {
        return;
    }

    let sections = std::mem::take(&mut job.sections);
    let mut highlighted = Vec::with_capacity(sections.len() + matches.len());
    let mut first_match = 0;
    for section in sections {
        let section_start = section.byte_range.start.0;
        let section_end = section.byte_range.end.0;
        while first_match < matches.len() && matches[first_match].end <= section_start {
            first_match += 1;
        }
        let mut cursor = section_start;
        for matched in matches[first_match..]
            .iter()
            .take_while(|matched| matched.start < section_end)
        {
            let match_start = matched.start.max(section_start).max(cursor);
            let match_end = matched.end.min(section_end);
            if match_start >= match_end {
                continue;
            }
            if cursor < match_start {
                highlighted.push(LayoutSection {
                    leading_space: if cursor == section_start {
                        section.leading_space
                    } else {
                        0.0
                    },
                    byte_range: ByteIndex(cursor)..ByteIndex(match_start),
                    format: section.format.clone(),
                });
            }
            let mut format = section.format.clone();
            format.background = if selected.is_some_and(|current| current == matched) {
                selected_color
            } else {
                match_color
            };
            highlighted.push(LayoutSection {
                leading_space: if cursor == section_start && cursor == match_start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: ByteIndex(match_start)..ByteIndex(match_end),
                format,
            });
            cursor = match_end;
        }
        if cursor < section_end {
            highlighted.push(LayoutSection {
                leading_space: if cursor == section_start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: ByteIndex(cursor)..ByteIndex(section_end),
                format: section.format,
            });
        }
    }
    job.sections = highlighted;
}

/// TeX command/word range in scalar coordinates, without asking Typst's parser.
fn tex_hover_range(source: &str, cursor: usize) -> Option<std::ops::Range<usize>> {
    let (byte, character) = source.char_indices().nth(cursor)?;
    if !(character.is_alphanumeric() || character == '\\') {
        return None;
    }
    let before = source[..byte]
        .chars()
        .rev()
        .take(256)
        .take_while(|c| c.is_alphanumeric())
        .count();
    let mut start = cursor - before;
    if source[..byte].chars().rev().nth(before) == Some('\\') {
        start -= 1;
    }
    let after = source[byte + character.len_utf8()..]
        .chars()
        .take(256)
        .take_while(|c| c.is_alphanumeric())
        .count();
    Some(start..cursor + 1 + after)
}
