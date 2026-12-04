use super::*;
use crate::git::{
    editor::ChunkDiff,
    repository::{
        Repository,
        hunks::{self, Action},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HunkNavigation {
    Editor,
    Popup,
}

pub(super) struct PendingHunkPopup {
    key: DocumentKey,
    chunk: ChunkDiff,
    settled: bool,
}

impl EditorApp {
    pub(super) fn request_git_file_diff(&mut self, context: &egui::Context, path: PathBuf) {
        self.pending_git_file_diff = None;
        self.pending_git_file_origin = Some(self.document().key());
        self.git.request_file_diff(context, path);
    }

    pub(super) fn tick_git_file_diff(&mut self, context: &egui::Context) {
        // A worker completion must not compete with a newer input owner.
        let relinquished_focus = self.settings_visible
            || self.settings_open_request.is_some()
            || context.input(|input| input.viewport().focused == Some(false))
            || self.terminal_focused(context, context.viewport_id())
            || self.pdfium_preview.has_focus(context)
            || self.pdfium_asset.has_focus(context)
            || self.focused_preview_target(context).is_some();
        if self.document_flow_busy() || self.process_close_pending() || relinquished_focus {
            self.git.take_file_diff();
            self.pending_git_file_diff = None;
            self.pending_git_file_origin = None;
            return;
        }
        if let Some(path) = self.git.take_file_diff() {
            self.pending_git_file_diff = None;
            // The user may edit or select another tab while Git is reading.
            // A completed row action must not steal that newer document away.
            if self.pending_git_file_origin.take() != Some(self.document().key()) {
                return;
            }
            if self.open_git_file_diff_path(path, context) && self.document().kind().is_editable() {
                self.pending_git_file_diff = Some(self.document().key());
                self.git_editor.request_refresh();
                context.request_repaint();
            }
        }
        let Some(key) = self.pending_git_file_diff else {
            return;
        };
        if key != self.document().key() {
            self.pending_git_file_diff = None;
            return;
        }
        let Some(path) = self.document().path().clone() else {
            return;
        };
        let Some(hunks) = self.git_editor.current_hunks(key, &path) else {
            return;
        };
        self.pending_git_file_diff = None;
        let Some(hunk) = hunks.first().cloned() else {
            return;
        };
        let chunk = ChunkDiff {
            path: path.clone(),
            hunk,
        };
        match self.prepare_document_diff(&chunk) {
            Ok(()) => {
                self.git.file_diff_opened(&path);
                if self.view_mode == ViewMode::Preview {
                    self.view_mode = ViewMode::Split;
                }
                self.focus_source_editor(context);
            }
            Err(error) => self.show_file_error(error),
        }
        context.request_repaint();
    }

    pub(super) fn handle_hunk_shortcuts(
        &mut self,
        context: &egui::Context,
        viewport: egui::ViewportId,
        shortcuts: &ShortcutBindings,
    ) {
        if self.document_flow_busy() {
            return;
        }
        let action = Action::ALL.into_iter().find(|action| {
            shortcuts.egui(action.shortcut()).is_some_and(|shortcut| {
                context.input_mut_for(viewport, |input| input.consume_shortcut(&shortcut))
            })
        });
        let Some(action) = action else {
            return;
        };
        if matches!(action, Action::Next | Action::Previous) && self.document_diff.is_some() {
            self.navigate_document_diff(context, action == Action::Previous);
            return;
        }
        if matches!(action, Action::Next | Action::Previous) {
            self.navigate_hunk(context, action == Action::Previous, HunkNavigation::Editor);
        } else if let Some(chunk) = self
            .git_editor
            .chunk
            .clone()
            .filter(|_| self.document_diff.is_none())
        {
            self.perform_hunk_action(context, action, self.document().key(), chunk);
        } else if let Some(chunk) = self.git_hunk_at_caret(context) {
            self.perform_hunk_action(context, action, self.document().key(), chunk);
        }
    }

    pub(super) fn git_hunk_at_caret(&self, context: &egui::Context) -> Option<ChunkDiff> {
        // A cursor command cannot pick an arbitrary hunk elsewhere in the file.
        let path = self.document().path().as_ref()?;
        let hunks = self.git_editor.current_hunks(self.document().key(), path)?;
        let cursor = egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .and_then(|state| state.cursor.char_range())
            .map(|cursor| cursor.primary.index.0)
            .unwrap_or(usize::MAX);
        let line = self
            .document()
            .source()
            .chars()
            .take(cursor)
            .filter(|c| *c == '\n')
            .count();
        let hunk = hunks.iter().find(|hunk| {
            hunk.changes.iter().any(|change| {
                change.lines.contains(&line)
                    || (change.lines.is_empty() && change.lines.start == line)
            })
        })?;
        Some(ChunkDiff {
            path: path.clone(),
            hunk: hunk.clone(),
        })
    }

    pub(super) fn navigate_hunk(
        &mut self,
        context: &egui::Context,
        previous: bool,
        origin: HunkNavigation,
    ) {
        self.pending_hunk_popup = None;
        if origin == HunkNavigation::Editor {
            if matches!(self.app_popup, Some(AppPopup::GitChunk { .. })) {
                self.close_app_popup();
            }
            self.git_editor.chunk = None;
        }
        let Some(path) = self.document().path().clone() else {
            return;
        };
        let cursor = self.editor_snapshot(context).cursor.primary.index.0;
        let line = self
            .document()
            .source()
            .chars()
            .take(cursor)
            .filter(|c| *c == '\n')
            .count();
        if let Some(line) = self.git_editor.navigate(&path, line, previous) {
            self.apply_editor_location(None, Some((line + 1, 1)));
            if origin == HunkNavigation::Popup {
                self.pending_hunk_popup =
                    self.git_editor.chunk.clone().map(|chunk| PendingHunkPopup {
                        key: self.document().key(),
                        chunk,
                        settled: false,
                    });
            } else {
                self.git_editor.chunk = None;
            }
            self.report_action(
                NoticeKind::Info,
                format!("Moved to Git change on line {}", line + 1),
            );
            context.request_repaint();
        } else {
            self.report_action(NoticeKind::Info, "No other Git changes in this file");
        }
    }

    /// Open after the requested selection and scroll have reached the editor.
    /// Opening immediately would anchor at the old caret and compete with the
    /// editor's pending focus request, closing the new native popup on blur.
    pub(super) fn finish_hunk_navigation(&mut self, context: &egui::Context, viewport: Rect) {
        let Some(mut pending) = self.pending_hunk_popup.take() else {
            return;
        };
        if pending.key != self.document().key()
            || !self
                .git_editor
                .selection_is_current(pending.key, &pending.chunk)
        {
            return;
        }
        if !pending.settled || self.pending_editor_selection.is_some() {
            pending.settled = true;
            self.pending_hunk_popup = Some(pending);
            context.request_repaint();
            return;
        }
        if let Some(caret) = self
            .last_editor_caret
            .filter(|caret| caret.key == pending.key)
        {
            let anchor = viewport.clamp(caret.rect.left_bottom());
            self.open_app_popup(AppPopup::GitChunk {
                anchor,
                chunk: pending.chunk,
            });
        }
    }

    pub(super) fn perform_hunk_action(
        &mut self,
        context: &egui::Context,
        action: Action,
        key: DocumentKey,
        chunk: ChunkDiff,
    ) {
        if action == Action::Revert && self.reject_read_only_edit(context) {
            return;
        }
        if self.document_flow_busy() || self.git_hunk_job.is_running() {
            return;
        }
        if key != self.document().key() || !self.git_editor.selection_is_current(key, &chunk) {
            self.show_file_error("This hunk is stale; reopen it before making changes".into());
            return;
        }
        if matches!(action, Action::Next | Action::Previous) {
            self.git_editor.chunk = Some(chunk);
            self.navigate_hunk(context, action == Action::Previous, HunkNavigation::Popup);
            return;
        }
        let source = match self.canonical_document_source() {
            Ok(source) => source,
            Err(error) => {
                self.show_file_error(error);
                return;
            }
        };
        if action == Action::Revert {
            let replacement = hunks::revert(&source, &chunk.hunk).and_then(|text| {
                self.document()
                    .project_canonical_change(
                        key,
                        tiptoptyp_core::text::AppliedTextEdits {
                            text,
                            mapped_offsets: [ScalarOffset::new(0); 2],
                        },
                    )
                    .map_err(|error| error.to_string())
            });
            match replacement {
                Ok(replacement) => {
                    let cursor = self.editor_snapshot(context).cursor;
                    self.document_mut()
                        .edit(cursor, |source| *source = replacement.text);
                    self.find_bar.search.clear();
                    self.mark_edited();
                    self.close_app_popup();
                    self.git_editor.chunk = None;
                    self.report_action(NoticeKind::Success, "Reverted Git hunk in the editor");
                }
                Err(error) => self.show_file_error(error),
            }
        } else {
            let root = self.workspace_root.clone();
            if let Err(error) =
                self.git_hunk_job
                    .start_and_repaint("git-hunk", context, move || {
                        Repository::new(&root).change_index(
                            &chunk.path,
                            &source,
                            &chunk.hunk,
                            action,
                        )
                    })
            {
                self.show_file_error(error);
            }
        }
    }

    pub(super) fn poll_hunk_action(&mut self) {
        match self.git_hunk_job.poll() {
            LatestJobPoll::Ready(message) => {
                self.git.request_refresh();
                self.git_editor.request_refresh();
                self.report_action(NoticeKind::Success, message);
            }
            LatestJobPoll::Failed(error) => self.show_file_error(error),
            LatestJobPoll::Idle | LatestJobPoll::Pending => {}
        }
    }
}

#[cfg(test)]
#[path = "git_file_diff_tests.rs"]
mod file_diff_tests;
